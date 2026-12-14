//! Manually invited TLS 1.3 transport for encrypted archives.
//! MPA3 permits bounded reconnection within one approved archive session.
#[cfg(any(not(windows), test))]
use crate::repository::sync_dir;
use crate::{
    adapter::valid_component,
    crypto,
    repository::{check_ancestors, checked_meta, existing_dir},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName},
};
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

const NAME: &str = "migrasoft-peer.local";
const MAX_INVITE: usize = 8192;
const MAX_BYTES: u64 = 256 * 1024 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(300);
const IDLE: Duration = Duration::from_secs(30);
const SESSION: Duration = Duration::from_secs(4 * 3600);
const RECONNECT_WINDOW: Duration = Duration::from_secs(30);
const RETRY_DELAY: Duration = Duration::from_secs(1);
const MAX_ATTEMPTS: usize = 5;
const BLOCK: usize = 128 * 1024;
fn bad(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn timed() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "Peer session expired")
}
fn local(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_loopback()
}
fn allowed(addr: SocketAddrV4) -> bool {
    local(*addr.ip()) && addr.port() != 0
}
fn random<const N: usize>() -> io::Result<[u8; N]> {
    crypto::random().map_err(|_| bad("Random generation failed"))
}

// MPA1 and MPA2 use the existing Ring TLS 1.3 suite on both endpoints.
#[allow(deprecated)]
fn peer_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Invite {
    v: u8,
    address: SocketAddrV4,
    sender: Ipv4Addr,
    cert: String,
    token: String,
}
impl Invite {
    fn encode(&self) -> io::Result<Zeroizing<String>> {
        let raw = Zeroizing::new(serde_json::to_vec(self).map_err(|_| bad("Invitation encoding"))?);
        Ok(Zeroizing::new(URL_SAFE_NO_PAD.encode(&*raw)))
    }
    fn decode(code: &str) -> io::Result<Self> {
        if code.len() > MAX_INVITE {
            return Err(bad("Invitation too large"));
        }
        let raw = Zeroizing::new(
            URL_SAFE_NO_PAD
                .decode(code)
                .map_err(|_| bad("Invalid invitation"))?,
        );
        let v: Self = serde_json::from_slice(&raw).map_err(|_| bad("Invalid invitation"))?;
        if !matches!(v.v, 1..=3)
            || !allowed(v.address)
            || !local(v.sender)
            || v.cert.len() > 4096
            || v.token.len() != 64
        {
            return Err(bad("Invalid invitation fields"));
        }
        Ok(v)
    }
}
impl Drop for Invite {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.token.zeroize();
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct TransferReport {
    pub bytes: u64,
    pub sha256: String,
}

/// Socket wrapper enforces a monotonic total deadline as well as an idle timeout.
struct DeadlineSocket {
    socket: TcpStream,
    deadline: Instant,
}
impl DeadlineSocket {
    fn timeout(&self) -> io::Result<Duration> {
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(timed)?;
        if left.is_zero() {
            return Err(timed());
        }
        Ok(left.min(IDLE))
    }
}
impl Read for DeadlineSocket {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.socket.set_read_timeout(Some(self.timeout()?))?;
        self.socket.read(b)
    }
}
impl Write for DeadlineSocket {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.socket.set_write_timeout(Some(self.timeout()?))?;
        self.socket.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

/// The destination and maximum accepted bytes are selected locally before generating the invitation.
pub struct PendingReceive {
    address: SocketAddrV4,
    expected: Ipv4Addr,
    target: PathBuf,
    max: u64,
    token: Zeroizing<[u8; 32]>,
    config: Arc<ServerConfig>,
    expires: Instant,
    version: u8,
}
fn target_path(path: &Path) -> io::Result<PathBuf> {
    let parent = existing_dir(
        path.parent()
            .ok_or_else(|| bad("Destination parent required"))?,
    )?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| valid_component(n) && n.to_ascii_lowercase().ends_with(".migra"))
        .ok_or_else(|| bad("New .migra file required"))?;
    let target = parent.join(name);
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(target),
        Err(e) => Err(e),
        Ok(_) => Err(bad("Destination already exists")),
    }
}
impl PendingReceive {
    pub fn prepare(
        address: SocketAddrV4,
        expected: Ipv4Addr,
        target: &Path,
        max: u64,
    ) -> io::Result<(Self, Zeroizing<String>)> {
        Self::prepare_version(address, expected, target, max, 2)
    }
    pub fn prepare_reconnecting(
        address: SocketAddrV4,
        expected: Ipv4Addr,
        target: &Path,
        max: u64,
    ) -> io::Result<(Self, Zeroizing<String>)> {
        Self::prepare_version(address, expected, target, max, 3)
    }
    fn prepare_version(
        address: SocketAddrV4,
        expected: Ipv4Addr,
        target: &Path,
        max: u64,
        version: u8,
    ) -> io::Result<(Self, Zeroizing<String>)> {
        if !allowed(address) || !local(expected) || max == 0 || max > MAX_BYTES {
            return Err(bad(
                "Private/link-local IPv4, explicit port and 1–256 GiB limit required",
            ));
        }
        crate::network::validate_route(*address.ip(), expected)?;
        let target = target_path(target)?;
        let rcgen::CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(vec![NAME.to_string()])
                .map_err(|_| bad("Certificate generation failed"))?;
        let cert = cert.der().clone();
        let key = PrivatePkcs8KeyDer::from(signing_key.serialize_der());
        let provider = peer_provider();
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| bad("TLS configuration"))?
            .with_no_client_auth()
            .with_single_cert(vec![cert.clone()], key.into())
            .map_err(|_| bad("TLS certificate configuration"))?;
        let token = Zeroizing::new(random::<32>()?);
        let code = Invite {
            v: version,
            address,
            sender: expected,
            cert: URL_SAFE_NO_PAD.encode(cert.as_ref()),
            token: hex::encode(&token[..]),
        }
        .encode()?;
        Ok((
            Self {
                address,
                expected,
                target,
                max,
                token,
                config: Arc::new(config),
                expires: Instant::now() + WAIT,
                version,
            },
            code,
        ))
    }
    /// Consumes this invitation and its bounded retry window.
    pub fn receive(self) -> io::Result<TransferReport> {
        if Instant::now() >= self.expires {
            return Err(timed());
        }
        target_path(&self.target)?;
        crate::network::validate_route(*self.address.ip(), self.expected)?;
        let listener = TcpListener::bind(self.address)?;
        self.receive_on_listener(listener)
    }

    fn receive_on_listener(self, listener: TcpListener) -> io::Result<TransferReport> {
        listener.set_nonblocking(true)?;
        let mut accept_until = self.expires;
        let mut deadline = None;
        let mut pinned = None;
        let mut committed = None;
        let attempts = if self.version == 3 { MAX_ATTEMPTS } else { 1 };
        for number in 0..attempts {
            let socket = match accept_peer(&listener, self.expected, accept_until) {
                Ok(socket) => socket,
                Err(error) => return committed.ok_or(error),
            };
            socket.set_nonblocking(false)?;
            if socket.local_addr()?.ip() != std::net::IpAddr::V4(*self.address.ip()) {
                return Err(bad("Unexpected receiver local address"));
            }
            crate::network::validate_route(*self.address.ip(), self.expected)?;
            let cutoff = *deadline.get_or_insert_with(|| Instant::now() + SESSION);
            let conn = ServerConnection::new(self.config.clone())
                .map_err(|_| bad("TLS initialization"))?;
            let mut tls = TransferStream::new(StreamOwned::new(
                conn,
                DeadlineSocket {
                    socket,
                    deadline: cutoff,
                },
            ));
            let result = (|| {
                let offer = read_offer(&mut tls, &self.token, self.version)?;
                if offer.len < 4 || offer.len > self.max {
                    return Err(bad("Archive exceeds approved size or is empty"));
                }
                if self.version == 3 && pinned.get_or_insert(offer) != &offer {
                    return Err(bad("Reconnect changed the approved archive"));
                }
                if committed.is_some() {
                    tls.write_all(b"HAVE")?;
                    tls.flush()?;
                } else {
                    committed = Some(receive_body(&mut tls, &self.target, offer)?);
                    // The archive remains committed even when a receipt is lost.
                    tls.write_all(b"DONE")?;
                    tls.flush()?;
                }
                if self.version == 3 && &read_exact::<4>(&mut tls)? != b"GOT3" {
                    return Err(bad("Unexpected final receipt acknowledgement"));
                }
                Ok(())
            })();
            match result {
                Ok(()) => return committed.ok_or_else(|| bad("Missing archive receipt")),
                Err(_) if number + 1 < attempts && tls.interrupted && Instant::now() < cutoff => {
                    accept_until = cutoff.min(Instant::now() + RECONNECT_WINDOW);
                }
                Err(error) => return committed.ok_or(error),
            }
        }
        committed.ok_or_else(timed)
    }
}

fn accept_peer(
    listener: &TcpListener,
    expected: Ipv4Addr,
    deadline: Instant,
) -> io::Result<TcpStream> {
    loop {
        if Instant::now() >= deadline {
            return Err(timed());
        }
        match listener.accept() {
            Ok((socket, SocketAddr::V4(address))) if *address.ip() == expected => {
                return Ok(socket);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50))
            }
            Err(error) => return Err(error),
        }
    }
}

fn retryable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::NotConnected
            | io::ErrorKind::TimedOut
            | io::ErrorKind::WouldBlock
            | io::ErrorKind::UnexpectedEof
    )
}

// Keep disk and protocol failures outside the network retry policy.
struct TransferStream<T> {
    inner: T,
    interrupted: bool,
}
impl<T> TransferStream<T> {
    fn new(inner: T) -> Self {
        Self {
            inner,
            interrupted: false,
        }
    }
    fn observe(&mut self, result: io::Result<usize>, nonempty: bool) -> io::Result<usize> {
        self.interrupted |= match &result {
            Ok(0) => nonempty,
            Err(error) => retryable(error),
            _ => false,
        };
        result
    }
}
impl<T: Read> Read for TransferStream<T> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let result = self.inner.read(buffer);
        self.observe(result, !buffer.is_empty())
    }
}
impl<T: Write> Write for TransferStream<T> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let result = self.inner.write(buffer);
        self.observe(result, !buffer.is_empty())
    }
    fn flush(&mut self) -> io::Result<()> {
        let result = self.inner.flush();
        if let Err(error) = &result {
            self.interrupted |= retryable(error);
        }
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ArchiveOffer {
    len: u64,
    digest: [u8; 32],
}

fn read_offer(stream: &mut impl Read, token: &[u8; 32], version: u8) -> io::Result<ArchiveOffer> {
    let magic = if version == 3 { b"MPA3" } else { b"MPA2" };
    if &read_exact::<4>(stream)? != magic {
        return Err(bad(
            "Peer protocol version; use a current invitation and sender",
        ));
    }
    let presented = Zeroizing::new(read_exact::<32>(stream)?);
    if !bool::from(presented[..].ct_eq(&token[..])) {
        return Err(bad("Invitation authentication failed"));
    }
    Ok(ArchiveOffer {
        len: u64::from_be_bytes(read_exact(stream)?),
        digest: read_exact(stream)?,
    })
}

fn read_exact<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}
#[cfg(test)]
fn receive_payload(
    stream: &mut (impl Read + Write),
    token: &[u8; 32],
    target: &Path,
    max: u64,
) -> io::Result<TransferReport> {
    if &read_exact::<4>(stream)? != b"MPA1" {
        return Err(bad("Peer protocol version"));
    }
    let presented = Zeroizing::new(read_exact::<32>(stream)?);
    if !bool::from(presented[..].ct_eq(&token[..])) {
        return Err(bad("Invitation authentication failed"));
    }
    let len = u64::from_be_bytes(read_exact(stream)?);
    let digest = read_exact::<32>(stream)?;
    if len < 4 || len > max {
        return Err(bad("Archive exceeds approved size or is empty"));
    }
    let target = target_path(target)?;
    let parent = target.parent().ok_or_else(|| bad("Destination parent"))?;
    if fs2::available_space(parent)? < len {
        return Err(bad("Insufficient destination free space"));
    }
    let partial = parent.join(format!(
        ".migrasoft-receive-{}.partial",
        hex::encode(random::<16>()?)
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&partial)?;
    let result = (|| {
        stream.write_all(b"GO01")?;
        stream.flush()?;
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        let mut left = len;
        let mut buf = vec![0; BLOCK];
        while left > 0 {
            let n = left.min(BLOCK as u64) as usize;
            stream.read_exact(&mut buf[..n])?;
            if left == len && &buf[..4] != b"MA01" && &buf[..4] != b"MA02" {
                return Err(bad("Not a Migrasoft archive"));
            }
            hash.update(&buf[..n]);
            file.write_all(&buf[..n])?;
            left -= n as u64;
        }
        if &read_exact::<4>(stream)? != b"END1" || hash.finalize()[..] != digest[..] {
            return Err(bad("Archive transport digest mismatch"));
        }
        file.sync_all()?;
        drop(file);
        // Hard-link publication is atomic/no-replace on supported local filesystems.
        // Never fall back to a rename that could replace a destination.
        fs::hard_link(&partial, &target)?;
        sync_dir(parent)?;
        Ok(TransferReport {
            bytes: len,
            sha256: hex::encode(digest),
        })
    })();
    let _ = fs::remove_file(&partial);
    result
}
/// Hash the exact prefix, including any partial block. Never trust an offset alone.
fn hash_prefix(f: &mut File, len: u64) -> io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    f.seek(SeekFrom::Start(0))?;
    let mut h = Sha256::new();
    let mut left = len;
    let mut b = vec![0; BLOCK];
    while left > 0 {
        let n = left.min(BLOCK as u64) as usize;
        f.read_exact(&mut b[..n])?;
        h.update(&b[..n]);
        left -= n as u64;
    }
    Ok(h.finalize().into())
}
// Deterministic local sidecars are keyed by the receiver-selected target and
// announced archive digest. No sender-supplied string becomes a filesystem path.
fn resume_paths(target: &Path, digest: &[u8; 32]) -> io::Result<(PathBuf, PathBuf)> {
    let parent = target.parent().ok_or_else(|| bad("Destination parent"))?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| bad("Destination name"))?;
    #[cfg(windows)]
    let name = name.to_uppercase();
    #[cfg(not(windows))]
    let name = name.to_owned();
    let id = blake3::hash(name.as_bytes()).to_hex();
    Ok((
        parent.join(format!(".migrasoft-transfer-{id}.lock")),
        parent.join(format!(
            ".migrasoft-transfer-{id}-{}.partial",
            hex::encode(digest)
        )),
    ))
}
fn ordinary_sidecar(path: &Path) -> io::Result<()> {
    if !checked_meta(path)?.is_file() {
        return Err(bad("Invalid transfer sidecar"));
    }
    Ok(())
}
fn open_resume_file(path: &Path, lock: bool) -> io::Result<(File, bool)> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(if lock { 3 } else { 0 })
            .custom_flags(0x00200000);
    }
    #[cfg(not(windows))]
    let _ = lock;
    let (file, created) = match opts.create_new(true).open(path) {
        Ok(f) => (f, true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            ordinary_sidecar(path)?;
            let mut existing = OpenOptions::new();
            existing.read(true).write(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                existing
                    .share_mode(if lock { 3 } else { 0 })
                    .custom_flags(0x00200000);
            }
            (existing.open(path)?, false)
        }
        Err(e) => return Err(e),
    };
    if !file.metadata()?.is_file() {
        return Err(bad("Invalid transfer file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if file.metadata()?.nlink() != 1 {
            return Err(bad("Linked transfer sidecar refused"));
        }
    }
    #[cfg(windows)]
    {
        let (i, streams) = migrasoft_winfs::inspect(&file)?;
        if i.links != 1 || migrasoft_winfs::has_extra_streams(&streams) {
            return Err(bad("Linked or streamed transfer sidecar refused"));
        }
    }
    Ok((file, created))
}
#[cfg(test)]
fn receive_resumable(
    stream: &mut (impl Read + Write),
    token: &[u8; 32],
    target: &Path,
    max: u64,
) -> io::Result<TransferReport> {
    let offer = read_offer(stream, token, 2)?;
    if offer.len < 4 || offer.len > max {
        return Err(bad("Archive exceeds approved size or is empty"));
    }
    receive_body(stream, target, offer)
}
fn receive_body(
    stream: &mut (impl Read + Write),
    target: &Path,
    offer: ArchiveOffer,
) -> io::Result<TransferReport> {
    let ArchiveOffer { len, digest } = offer;
    let target = target_path(target)?;
    let parent = target.parent().ok_or_else(|| bad("Destination parent"))?;
    let (lock_path, partial) = resume_paths(&target, &digest)?;
    let (mut lock, created) = open_resume_file(&lock_path, true)?;
    fs2::FileExt::try_lock_exclusive(&lock)?;
    const MARKER: &[u8] = b"Migrasoft transfer coordination v2\n";
    if created {
        lock.write_all(MARKER)?;
        lock.sync_all()?;
    } else {
        if lock.metadata()?.len() != MARKER.len() as u64 {
            return Err(bad("Incomplete transfer lock; inspect manually"));
        }
        let mut marker = vec![0; MARKER.len()];
        lock.read_exact(&mut marker)?;
        if marker != MARKER {
            return Err(bad("Unknown transfer lock"));
        }
    }
    target_path(&target)?;
    let (mut file, _) = open_resume_file(&partial, false)?;
    let offset = file.metadata()?.len();
    if offset > len {
        return Err(bad("Partial exceeds archive size"));
    }
    if fs2::available_space(parent)? < len - offset {
        return Err(bad("Insufficient destination free space"));
    }
    let prefix = hash_prefix(&mut file, offset)?;
    stream.write_all(b"GO02")?;
    stream.write_all(&offset.to_be_bytes())?;
    stream.write_all(&prefix)?;
    stream.flush()?;
    if &read_exact::<4>(stream)? != b"ACK2" {
        return Err(bad("Sender did not verify partial prefix"));
    }
    // Each complete block becomes a possible resume prefix. A short/failed write
    // is never trusted: the next sender must verify the exact on-disk prefix.
    let mut left = len - offset;
    let mut buf = vec![0; BLOCK];
    while left > 0 {
        let n = left.min(BLOCK as u64) as usize;
        stream.read_exact(&mut buf[..n])?;
        if offset == 0 && left == len && &buf[..4] != b"MA01" && &buf[..4] != b"MA02" {
            return Err(bad("Not a Migrasoft archive"));
        }
        file.write_all(&buf[..n])?;
        left -= n as u64;
    }
    if &read_exact::<4>(stream)? != b"END2" {
        return Err(bad("Missing transfer completion"));
    }
    file.sync_all()?;
    file.seek(SeekFrom::Start(0))?;
    if hash_file(&mut file, len)? != digest {
        return Err(bad(
            "Archive transport digest mismatch; partial retained for inspection",
        ));
    }
    drop(file);
    target_path(&target)?;
    #[cfg(windows)]
    migrasoft_winfs::publish_flushed_file(&partial, &target)?;
    #[cfg(not(windows))]
    {
        fs::hard_link(&partial, &target)?;
        sync_dir(parent)?;
        // Publication succeeded. Failed cleanup cannot erase the final archive.
        let _ = fs::remove_file(&partial);
    }
    Ok(TransferReport {
        bytes: len,
        sha256: hex::encode(digest),
    })
}
fn hash_file(f: &mut File, len: u64) -> io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut left = len;
    let mut b = vec![0; BLOCK];
    while left > 0 {
        let n = left.min(BLOCK as u64) as usize;
        f.read_exact(&mut b[..n])?;
        if left == len && &b[..4] != b"MA01" && &b[..4] != b"MA02" {
            return Err(bad("Not a Migrasoft archive"));
        }
        h.update(&b[..n]);
        left -= n as u64;
    }
    if f.read(&mut [0])? != 0 {
        return Err(bad("Archive changed"));
    }
    Ok(h.finalize().into())
}
/// Sender selects an existing archive and the exact local source address. No DNS or public endpoints.
pub fn send(code: &str, source: Ipv4Addr, archive: &Path) -> io::Result<TransferReport> {
    let invite = Invite::decode(code)?;
    if !local(source) || source != invite.sender {
        return Err(bad("Source IP differs from invitation"));
    }
    if !archive.is_absolute() {
        return Err(bad("Absolute archive path required"));
    }
    check_ancestors(archive)?;
    if !checked_meta(archive)?.is_file() {
        return Err(bad("Regular archive required"));
    }
    #[cfg(windows)]
    let mut f = migrasoft_winfs::open_content(archive)?;
    #[cfg(not(windows))]
    let mut f = File::open(archive)?;
    let len = f.metadata()?.len();
    if !(4..=MAX_BYTES).contains(&len) {
        return Err(bad("Archive size outside limits"));
    }
    let digest = hash_file(&mut f, len)?;
    f.seek(SeekFrom::Start(0))?;
    let cert = CertificateDer::from(
        URL_SAFE_NO_PAD
            .decode(&invite.cert)
            .map_err(|_| bad("Invitation certificate"))?,
    );
    let mut roots = RootCertStore::empty();
    roots
        .add(cert)
        .map_err(|_| bad("Invitation trust certificate"))?;
    let provider = peer_provider();
    let config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| bad("TLS configuration"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let mut token = Zeroizing::new([0; 32]);
    hex::decode_to_slice(&invite.token, &mut token[..]).map_err(|_| bad("Invitation token"))?;
    let config = Arc::new(config);
    let deadline = Instant::now() + SESSION;
    let attempts = if invite.v == 3 { MAX_ATTEMPTS } else { 1 };
    for number in 0..attempts {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(timed)?;
        if left.is_zero() {
            return Err(timed());
        }
        crate::network::validate_route(source, *invite.address.ip())?;
        let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
        socket.bind(&SocketAddr::V4(SocketAddrV4::new(source, 0)).into())?;
        if let Err(error) =
            socket.connect_timeout(&SocketAddr::V4(invite.address).into(), left.min(IDLE))
        {
            if number + 1 == attempts || !retryable(&error) {
                return Err(error);
            }
            thread::sleep(RETRY_DELAY);
            continue;
        }
        let socket: TcpStream = socket.into();
        socket.set_nonblocking(false)?;
        if socket.local_addr()?.ip() != std::net::IpAddr::V4(source) {
            return Err(bad("Unexpected local interface address"));
        }
        crate::network::validate_route(source, *invite.address.ip())?;
        let conn = ClientConnection::new(
            config.clone(),
            ServerName::try_from(NAME).map_err(|_| bad("TLS name"))?,
        )
        .map_err(|_| bad("TLS initialization"))?;
        let mut tls =
            TransferStream::new(StreamOwned::new(conn, DeadlineSocket { socket, deadline }));
        let result = send_body(
            &mut tls,
            &mut f,
            invite.v,
            &token,
            ArchiveOffer { len, digest },
        );
        match result {
            Err(_) if number + 1 < attempts && tls.interrupted && Instant::now() < deadline => {
                thread::sleep(RETRY_DELAY)
            }
            other => return other,
        }
    }
    Err(timed())
}

fn send_body(
    stream: &mut (impl Read + Write),
    file: &mut File,
    version: u8,
    token: &[u8; 32],
    offer: ArchiveOffer,
) -> io::Result<TransferReport> {
    let ArchiveOffer { len, digest } = offer;
    let magic = match version {
        1 => b"MPA1",
        2 => b"MPA2",
        _ => b"MPA3",
    };
    stream.write_all(magic)?;
    stream.write_all(token)?;
    stream.write_all(&len.to_be_bytes())?;
    stream.write_all(&digest)?;
    stream.flush()?;
    let offset = if version != 1 {
        let reply = read_exact::<4>(stream)?;
        if version == 3 && &reply == b"HAVE" {
            acknowledge_receipt(stream);
            return Ok(TransferReport {
                bytes: len,
                sha256: hex::encode(digest),
            });
        }
        if &reply != b"GO02" {
            return Err(bad("Receiver refused resume"));
        }
        let offset = u64::from_be_bytes(read_exact(stream)?);
        if offset > len {
            return Err(bad("Invalid resume offset"));
        }
        let prefix = read_exact::<32>(stream)?;
        if hash_prefix(file, offset)? != prefix {
            return Err(bad(
                "Receiver partial does not match source; inspect retained partial or choose a new destination",
            ));
        }
        stream.write_all(b"ACK2")?;
        stream.flush()?;
        offset
    } else {
        if &read_exact::<4>(stream)? != b"GO01" {
            return Err(bad("Receiver refused transfer"));
        }
        0
    };
    file.seek(SeekFrom::Start(offset))?;
    let mut left = len - offset;
    let mut buffer = vec![0; BLOCK];
    while left > 0 {
        let n = left.min(BLOCK as u64) as usize;
        file.read_exact(&mut buffer[..n])?;
        stream.write_all(&buffer[..n])?;
        left -= n as u64;
    }
    if file.read(&mut [0])? != 0 {
        return Err(bad("Archive changed"));
    }
    stream.write_all(if version == 1 { b"END1" } else { b"END2" })?;
    stream.flush()?;
    if read_exact::<4>(stream).ok().as_ref() != Some(b"DONE") {
        return Err(bad("No final receipt; check receiver before retrying"));
    }
    if version == 3 {
        acknowledge_receipt(stream);
    }
    Ok(TransferReport {
        bytes: len,
        sha256: hex::encode(digest),
    })
}

fn acknowledge_receipt(stream: &mut impl Write) {
    let _ = stream.write_all(b"GOT3").and_then(|_| stream.flush());
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    #[test]
    fn arbitrary_and_mutated_offers_never_panic_and_never_skip_the_token() {
        let token = [7u8; 32];
        let mut rng = migrasoft_winfs::fuzz::Rng::new(0x0ffe);
        let mut accepted = 0;
        for version in [2u8, 3] {
            let mut valid = (if version == 3 { b"MPA3" } else { b"MPA2" }).to_vec();
            valid.extend(token);
            valid.extend(1234u64.to_be_bytes());
            valid.extend([9u8; 32]);
            for i in 0..40_000 {
                let input = if i % 5 == 0 {
                    let n = rng.below(100);
                    rng.bytes(n)
                } else {
                    rng.mutate(&valid)
                };
                if let Ok(offer) = read_offer(&mut io::Cursor::new(&input), &token, version) {
                    accepted += 1;
                    assert_eq!(&input[..4], &valid[..4]);
                    assert_eq!(
                        &input[4..36],
                        &token[..],
                        "accepted an offer with the wrong token"
                    );
                    assert_eq!(
                        offer.len,
                        u64::from_be_bytes(input[36..44].try_into().unwrap())
                    );
                    assert_eq!(&offer.digest[..], &input[44..76]);
                }
            }
        }
        assert!(accepted > 100, "accepted {accepted} offers");
    }
    struct Duplex {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Duplex {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.input.read(b)
        }
    }
    impl Write for Duplex {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.output.write(b)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn message(token: [u8; 32], data: &[u8]) -> Duplex {
        let mut b = b"MPA1".to_vec();
        b.extend(token);
        b.extend((data.len() as u64).to_be_bytes());
        b.extend(Sha256::digest(data));
        b.extend(data);
        b.extend(b"END1");
        Duplex {
            input: io::Cursor::new(b),
            output: vec![],
        }
    }
    #[test]
    fn payload_success() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("test.migra");
        let mut s = message([1; 32], b"MA01fixture");
        let r = receive_payload(&mut s, &[1; 32], &p, 100).unwrap();
        assert_eq!(r.bytes, 11);
        assert_eq!(fs::read(p).unwrap(), b"MA01fixture");
        assert_eq!(s.output, b"GO01");
    }
    #[test]
    fn ma02_payload_success() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("new.migra");
        let mut s = message([1; 32], b"MA02fixture");
        let r = receive_payload(&mut s, &[1; 32], &p, 100).unwrap();
        assert_eq!(r.bytes, 11);
        assert_eq!(fs::read(p).unwrap(), b"MA02fixture");
    }
    #[test]
    fn rejection_no_publication() {
        for variant in 0..4 {
            let d = tempfile::tempdir().unwrap();
            let p = d.path().join("test.migra");
            let mut s = message([1; 32], b"MA01fixture");
            match variant {
                0 => s.input.get_mut()[4] ^= 1,
                1 => s.input.get_mut()[44] ^= 1,
                2 => {
                    s.input.get_mut().pop();
                }
                _ => {}
            };
            assert!(
                receive_payload(&mut s, &[1; 32], &p, if variant == 3 { 4 } else { 100 }).is_err()
            );
            assert!(!p.exists());
            assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
        }
    }
    #[test]
    fn existing_target_preserved() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("test.migra");
        fs::write(&p, b"existing").unwrap();
        assert!(receive_payload(&mut message([1; 32], b"MA01fixture"), &[1; 32], &p, 100).is_err());
        assert_eq!(fs::read(p).unwrap(), b"existing");
    }
    #[test]
    fn invalid_invites() {
        assert!(Invite::decode("garbage").is_err());
        assert!(Invite::decode(&"a".repeat(MAX_INVITE + 1)).is_err());
        assert!(!local(Ipv4Addr::new(8, 8, 8, 8)));
    }
    fn resumable_message(
        token: [u8; 32],
        data: &[u8],
        start: usize,
        end: usize,
        finish: bool,
    ) -> Duplex {
        let mut b = b"MPA2".to_vec();
        b.extend(token);
        b.extend((data.len() as u64).to_be_bytes());
        b.extend(Sha256::digest(data));
        b.extend(b"ACK2");
        b.extend(&data[start..end]);
        if finish {
            b.extend(b"END2");
        }
        Duplex {
            input: io::Cursor::new(b),
            output: vec![],
        }
    }
    #[test]
    fn resume_after_disconnect() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("test.migra");
        let mut data = vec![7; BLOCK + 9];
        data[..4].copy_from_slice(b"MA02");
        let mut s = resumable_message([1; 32], &data, 0, BLOCK, false);
        assert!(receive_resumable(&mut s, &[1; 32], &p, data.len() as u64).is_err());
        assert!(!p.exists());
        let mut s = resumable_message([2; 32], &data, BLOCK, data.len(), true);
        let r = receive_resumable(&mut s, &[2; 32], &p, data.len() as u64).unwrap();
        assert_eq!(r.bytes, data.len() as u64);
        assert_eq!(&s.output[..4], b"GO02");
        assert_eq!(&s.output[4..12], &(BLOCK as u64).to_be_bytes());
        assert_eq!(&s.output[12..44], &Sha256::digest(&data[..BLOCK])[..]);
        assert_eq!(fs::read(p).unwrap(), data);
    }
    #[test]
    fn bad_resume_authentication_does_not_write() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("test.migra");
        let mut s = resumable_message([1; 32], b"MA02fixture", 0, 11, true);
        assert!(receive_resumable(&mut s, &[2; 32], &p, 100).is_err());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
    }
    #[test]
    fn corrupt_resume_never_publishes() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("test.migra");
        let mut s = resumable_message([1; 32], b"MA02fixture", 0, 11, true);
        s.input.get_mut()[80] ^= 1;
        assert!(receive_resumable(&mut s, &[1; 32], &p, 100).is_err());
        assert!(!p.exists());
    }
    #[test]
    fn resume_prefix_hash_exact() {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(b"MA02fixture").unwrap();
        assert_eq!(
            hash_prefix(&mut f, 4).unwrap()[..],
            Sha256::digest(b"MA02")[..]
        );
        assert!(hash_prefix(&mut f, 100).is_err());
    }
    #[test]
    fn tls_loopback() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("source.migra");
        let dst = d.path().join("target.migra");
        fs::write(&src, b"MA01loopback").unwrap();
        let ip = Ipv4Addr::LOCALHOST;
        let listener = TcpListener::bind((ip, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let (p, code) =
            PendingReceive::prepare(SocketAddrV4::new(ip, port), ip, &dst, 1024).unwrap();
        let h = thread::spawn(move || p.receive());
        thread::sleep(Duration::from_millis(250));
        let sent = send(&code, ip, &src).unwrap();
        assert_eq!(sent, h.join().unwrap().unwrap());
        assert_eq!(fs::read(dst).unwrap(), b"MA01loopback");
    }

    fn loopback_listener() -> (TcpListener, SocketAddrV4) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let SocketAddr::V4(address) = listener.local_addr().unwrap() else {
            panic!("expected IPv4")
        };
        (listener, address)
    }

    fn test_client(code: &str) -> StreamOwned<ClientConnection, DeadlineSocket> {
        let invite = Invite::decode(code).unwrap();
        let cert = CertificateDer::from(URL_SAFE_NO_PAD.decode(&invite.cert).unwrap());
        let mut roots = RootCertStore::empty();
        roots.add(cert).unwrap();
        let config = ClientConfig::builder_with_provider(peer_provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connection =
            ClientConnection::new(Arc::new(config), ServerName::try_from(NAME).unwrap()).unwrap();
        let socket = TcpStream::connect(invite.address).unwrap();
        StreamOwned::new(
            connection,
            DeadlineSocket {
                socket,
                deadline: Instant::now() + Duration::from_secs(10),
            },
        )
    }

    fn start_test_transfer(
        code: &str,
        data: &[u8],
    ) -> StreamOwned<ClientConnection, DeadlineSocket> {
        let invitation = Invite::decode(code).unwrap();
        let mut client = test_client(code);
        client.write_all(b"MPA3").unwrap();
        client
            .write_all(&hex::decode(&invitation.token).unwrap())
            .unwrap();
        client
            .write_all(&(data.len() as u64).to_be_bytes())
            .unwrap();
        client.write_all(&Sha256::digest(data)).unwrap();
        client.flush().unwrap();
        assert_eq!(
            &read_exact::<44>(&mut client).unwrap()[..12],
            b"GO02\0\0\0\0\0\0\0\0"
        );
        client.write_all(b"ACK2").unwrap();
        client
    }

    fn send_first_block_then_disconnect(code: &str, data: &[u8]) {
        let mut client = start_test_transfer(code, data);
        client.write_all(&data[..BLOCK]).unwrap();
        client.flush().unwrap();
    }

    #[test]
    fn reconnect_reuses_one_invitation_and_verified_prefix() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("destination.migra");
        let source = directory.path().join("source.migra");
        let mut data = vec![5; BLOCK + 19];
        data[..4].copy_from_slice(b"MA02");
        fs::write(&source, &data).unwrap();
        let (listener, address) = loopback_listener();
        let (pending, code) = PendingReceive::prepare_reconnecting(
            address,
            Ipv4Addr::LOCALHOST,
            &target,
            data.len() as u64,
        )
        .unwrap();
        let worker = thread::spawn(move || pending.receive_on_listener(listener));
        send_first_block_then_disconnect(&code, &data);
        assert!(!target.exists());
        let report = send(&code, Ipv4Addr::LOCALHOST, &source).unwrap();
        assert_eq!(worker.join().unwrap().unwrap(), report);
        assert_eq!(fs::read(target).unwrap(), data);
    }

    #[test]
    fn reconnect_rejects_a_different_archive() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("destination.migra");
        let mut data = vec![5; BLOCK + 19];
        data[..4].copy_from_slice(b"MA02");
        let (listener, address) = loopback_listener();
        let (pending, code) = PendingReceive::prepare_reconnecting(
            address,
            Ipv4Addr::LOCALHOST,
            &target,
            data.len() as u64,
        )
        .unwrap();
        let worker = thread::spawn(move || pending.receive_on_listener(listener));
        send_first_block_then_disconnect(&code, &data);
        data[BLOCK] ^= 1;
        let invitation = Invite::decode(&code).unwrap();
        let mut client = test_client(&code);
        client.write_all(b"MPA3").unwrap();
        client
            .write_all(&hex::decode(&invitation.token).unwrap())
            .unwrap();
        client
            .write_all(&(data.len() as u64).to_be_bytes())
            .unwrap();
        client.write_all(&Sha256::digest(&data)).unwrap();
        client.flush().unwrap();
        assert_eq!(
            worker.join().unwrap().unwrap_err().to_string(),
            "Reconnect changed the approved archive"
        );
        assert!(!target.exists());
    }

    #[test]
    fn reconnect_recovers_a_lost_receipt_without_republishing() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("destination.migra");
        let source = directory.path().join("source.migra");
        let data = b"MA02complete";
        fs::write(&source, data).unwrap();
        let (listener, address) = loopback_listener();
        let (pending, code) =
            PendingReceive::prepare_reconnecting(address, Ipv4Addr::LOCALHOST, &target, 1024)
                .unwrap();
        let worker = thread::spawn(move || pending.receive_on_listener(listener));
        let mut client = start_test_transfer(&code, data);
        client.write_all(data).unwrap();
        client.write_all(b"END2").unwrap();
        client.flush().unwrap();
        assert_eq!(&read_exact::<4>(&mut client).unwrap(), b"DONE");
        // The first connection is lost before receipt acknowledgement.
        drop(client);
        assert_eq!(fs::read(&target).unwrap(), data);
        let sent = send(&code, Ipv4Addr::LOCALHOST, &source).unwrap();
        assert_eq!(worker.join().unwrap().unwrap(), sent);
        assert_eq!(fs::read(target).unwrap(), data);
    }

    #[test]
    fn sender_retries_a_connection_interrupted_by_the_receiver() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("destination.migra");
        let source = directory.path().join("source.migra");
        let data = b"MA02sender-retry";
        fs::write(&source, data).unwrap();
        let (listener, address) = loopback_listener();
        let (pending, code) =
            PendingReceive::prepare_reconnecting(address, Ipv4Addr::LOCALHOST, &target, 1024)
                .unwrap();
        let worker = thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let connection = ServerConnection::new(pending.config.clone()).unwrap();
            let mut stream = StreamOwned::new(
                connection,
                DeadlineSocket {
                    socket,
                    deadline: Instant::now() + Duration::from_secs(10),
                },
            );
            let first = read_offer(&mut stream, &pending.token, 3).unwrap();
            assert_eq!(first.len, data.len() as u64);
            // Simulate the first TLS connection breaking before the resume response.
            drop(stream);
            pending.receive_on_listener(listener)
        });
        let sent = send(&code, Ipv4Addr::LOCALHOST, &source).unwrap();
        assert_eq!(worker.join().unwrap().unwrap(), sent);
        assert_eq!(fs::read(target).unwrap(), data);
    }
}
