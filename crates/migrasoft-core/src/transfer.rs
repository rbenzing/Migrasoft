//! Sending a backup straight to another PC.
//!
//! The new PC listens and shows a short code. The old PC connects and the user
//! types the code there. The two then run SPAKE2, a password-authenticated key
//! exchange: both end up with the same key only if both used the same code,
//! and someone watching or relaying the connection learns nothing that lets
//! them try codes afterwards. Each side then proves to the other that it has
//! the key, and the backup is sent encrypted under it.
//!
//! A wrong code costs the guesser one of three tries, after which the new PC
//! stops listening and a new code is needed. With eight digits that leaves a
//! guesser three chances in a hundred million.
//!
//! The connection carries, in order:
//!
//! ```text
//! old PC -> new PC   "MSXF", version, SPAKE2 message
//! new PC -> old PC   SPAKE2 message
//! old PC -> new PC   proof of the key
//! new PC -> old PC   1 and proof of the key, or 0 for a wrong code
//! old PC -> new PC   the backup, as a stream sealed with the key
//! new PC -> old PC   a receipt made from the key, once the whole backup has been read
//! ```
//!
//! The receipt cannot be made by someone relaying the connection, so the old
//! PC says "everything was sent" only when the new PC really read it all.
//!
//! Only addresses that private networks and direct cable links use are
//! accepted. That keeps the public internet out; it is the code, not the
//! address, that decides who may receive.

use crate::{
    backup::{self, BackupReader, StreamSink, StreamSource},
    crypto,
};
use hkdf::Hkdf;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::{
    fmt,
    io::{self, BufReader, BufWriter, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// The port the new PC listens on, for the connection and for being found.
pub const PORT: u16 = 47474;
const MAGIC: &[u8; 4] = b"MSXF";
const VERSION: u8 = 2;
const SPAKE_MESSAGE_LEN: usize = 33;
const PROOF_LEN: usize = 32;
const CODE_DIGITS: usize = 8;
const MAX_WRONG_CODES: u32 = 3;
const SENDER: &[u8] = b"migrasoft old PC";
const RECEIVER: &[u8] = b"migrasoft new PC";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Tries at reaching the new PC before giving up. Wi-Fi drops the first
/// packets to a PC it has not seen for a while, and a laptop's adapter may be
/// waking up.
const CONNECT_TRIES: u32 = 3;
/// How long the old PC gives the new one to answer while the two agree on a key.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the new PC gives one connection to show that it knows the code.
/// Nothing else is answered meanwhile, so it is short: both ends are programs.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the new PC waits for more of the backup, once it has started to
/// arrive, before giving up on the old PC.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(50);
/// Most questions answered, or PCs listed, in one look at the network.
const MAX_ANSWERS: usize = 32;

const PROBE: &[u8] = b"MSXF?";
const REPLY: &[u8] = b"MSXF!";
const MAX_NAME: usize = 64;

/// Why a transfer could not be set up or finished.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The code typed on the old PC is not the one the new PC shows.
    WrongCode,
    /// Three wrong codes were tried. The new PC has stopped listening.
    TooManyWrongCodes,
    /// The other end is not Migrasoft waiting for this transfer.
    NotTrusted,
    /// The user stopped waiting.
    Cancelled,
    Backup(backup::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::WrongCode => f.write_str("The code is not the one shown on the new PC."),
            Self::TooManyWrongCodes => f.write_str(
                "Three wrong codes were tried, so the new PC stopped listening. Start again there for a new code.",
            ),
            Self::NotTrusted => {
                f.write_str("The other PC did not prove that it knows the code. Nothing was sent.")
            }
            Self::Cancelled => f.write_str("Cancelled."),
            Self::Backup(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<backup::Error> for Error {
    fn from(e: backup::Error) -> Self {
        Self::Backup(e)
    }
}

/// A new code for the new PC to show: eight digits.
pub fn new_code() -> io::Result<String> {
    let random: [u8; 8] =
        crypto::random().map_err(|_| io::Error::other("no random numbers available"))?;
    // 2^64 is not a multiple of 10^8, but the bias is below one part in 10^11.
    let number = u64::from_be_bytes(random) % 10u64.pow(CODE_DIGITS as u32);
    Ok(format!("{number:0width$}", width = CODE_DIGITS))
}

/// The code as typed, without the spaces or dashes people add; `None` if it is
/// not eight digits.
pub fn tidy_code(typed: &str) -> Option<String> {
    let digits: String = typed.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    (digits.len() == CODE_DIGITS && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

/// True for an address on a private network, a direct cable link, one of the
/// networks this PC is on, or this PC.
fn nearby(ip: Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_link_local()
        || ip.is_loopback()
        || crate::network::on_a_network_of_this_pc(ip)
}

/// Connects with `attempt`, trying again while the new PC does not answer, and
/// says in the person's terms why it could not be reached. `keep_going` returns
/// false to stop between tries.
fn reach<T>(
    ip: Ipv4Addr,
    keep_going: &dyn Fn() -> bool,
    mut attempt: impl FnMut() -> io::Result<T>,
) -> Result<T> {
    let mut tries = 0;
    loop {
        tries += 1;
        let failed = match attempt() {
            Ok(connected) => return Ok(connected),
            Err(e) => e,
        };
        if failed.kind() == io::ErrorKind::ConnectionRefused {
            return Err(Error::Io(io::Error::new(
                failed.kind(),
                format!(
                    "Nothing is waiting at {ip}. On the new PC, choose Restore, then \
                     \"Receive from another PC\", and type the address it shows."
                ),
            )));
        }
        if !keep_going() {
            return Err(Error::Cancelled);
        }
        if tries >= CONNECT_TRIES {
            return Err(Error::Io(io::Error::new(
                failed.kind(),
                format!(
                    "The new PC at {ip} did not answer ({failed}). Check that it still shows its \
                     code and that both PCs are on the same network. Some Wi-Fi networks, such as \
                     guest and office networks, keep the devices on them from reaching each other: \
                     then connect the PCs with a cable, or use a drive."
                ),
            )));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The keys both sides derive from what SPAKE2 gives them.
struct Keys {
    stream: Zeroizing<[u8; 32]>,
    sender_proof: [u8; PROOF_LEN],
    receiver_proof: [u8; PROOF_LEN],
    /// What the new PC sends when it has read the whole backup.
    receipt: [u8; PROOF_LEN],
}

/// Derives the keys, bound to both SPAKE2 messages so that a proof from one
/// connection means nothing on another.
fn keys(shared: &[u8], from_sender: &[u8], from_receiver: &[u8]) -> io::Result<Keys> {
    let mut transcript = from_sender.to_vec();
    transcript.extend_from_slice(from_receiver);
    let hkdf = Hkdf::<Sha256>::new(Some(&transcript), shared);
    let expand = |label: &[u8], out: &mut [u8]| {
        hkdf.expand(label, out)
            .map_err(|_| io::Error::other("key derivation failed"))
    };
    let mut keys = Keys {
        stream: Zeroizing::new([0; 32]),
        sender_proof: [0; PROOF_LEN],
        receiver_proof: [0; PROOF_LEN],
        receipt: [0; PROOF_LEN],
    };
    expand(b"migrasoft/transfer/v1/stream", &mut keys.stream[..])?;
    expand(b"migrasoft/transfer/v1/old PC", &mut keys.sender_proof)?;
    expand(b"migrasoft/transfer/v1/new PC", &mut keys.receiver_proof)?;
    expand(b"migrasoft/transfer/v1/received", &mut keys.receipt)?;
    Ok(keys)
}

/// Fills `buffer` from `stream`, or fails once `deadline` has passed however
/// slowly the bytes arrive.
fn read_by(stream: &mut TcpStream, buffer: &mut [u8], deadline: Instant) -> io::Result<()> {
    let mut filled = 0;
    while filled < buffer.len() {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::TimedOut, "the other PC did not answer")
            })?;
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut buffer[filled..]) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(read) => filled += read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Ends a transfer from another thread: whatever is waiting on the connection
/// fails at once. This is how a transfer is cancelled while one PC waits for
/// the other.
#[derive(Debug)]
pub struct Stopper(TcpStream);

impl Stopper {
    pub fn stop(&self) {
        // Anything started on the connection from now on fails. Already closed
        // is as good as stopped.
        let _ = self.0.shutdown(Shutdown::Both);
        // On Windows that does not wake a thread already waiting on it.
        #[cfg(windows)]
        migrasoft_winfs::network::cancel_pending(&self.0);
    }
}

/// A PC that is waiting to receive, as found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub address: SocketAddrV4,
}

/// The new PC, waiting for the old one.
pub struct Listener {
    tcp: TcpListener,
    udp: UdpSocket,
    name: String,
}

impl Listener {
    /// Starts listening on every network of this PC.
    pub fn open(name: &str) -> io::Result<Self> {
        let everywhere = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT);
        Self::bind(everywhere, everywhere, name)
    }

    /// Starts listening on the given addresses: `tcp` for the transfer and
    /// `udp` for being found.
    pub fn bind(tcp: SocketAddrV4, udp: SocketAddrV4, name: &str) -> io::Result<Self> {
        let tcp = TcpListener::bind(tcp)?;
        tcp.set_nonblocking(true)?;
        let udp = UdpSocket::bind(udp)?;
        udp.set_nonblocking(true)?;
        Ok(Self {
            tcp,
            udp,
            name: name.chars().take(MAX_NAME).collect(),
        })
    }

    /// The port the old PC connects to.
    pub fn port(&self) -> io::Result<u16> {
        Ok(self.tcp.local_addr()?.port())
    }

    /// The port that answers when the old PC looks for this one.
    pub fn discovery_port(&self) -> io::Result<u16> {
        Ok(self.udp.local_addr()?.port())
    }

    /// Tells any PC that is looking who and where this one is.
    fn answer_probes(&self) {
        let mut probe = [0u8; 16];
        // A few at a time, so that a flood of questions cannot keep the old PC waiting.
        for _ in 0..MAX_ANSWERS {
            let Ok((length, from)) = self.udp.recv_from(&mut probe) else {
                return;
            };
            if &probe[..length] != PROBE
                || !matches!(from.ip(), std::net::IpAddr::V4(ip) if nearby(ip))
            {
                continue;
            }
            let Ok(port) = self.port() else { continue };
            let mut reply = REPLY.to_vec();
            reply.extend_from_slice(&port.to_be_bytes());
            reply.extend_from_slice(self.name.as_bytes());
            let _ = self.udp.send_to(&reply, from);
        }
    }

    /// Waits for the old PC to connect with `code`. `keep_waiting` is asked
    /// several times a second and returns false to stop.
    pub fn accept(&self, code: &str, keep_waiting: &dyn Fn() -> bool) -> Result<Incoming> {
        let mut wrong = 0;
        loop {
            if !keep_waiting() {
                return Err(Error::Cancelled);
            }
            self.answer_probes();
            let stream = match self.tcp.accept() {
                Ok((stream, SocketAddr::V4(from))) if nearby(*from.ip()) => stream,
                // Not on a private network: not answered.
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(POLL);
                    continue;
                }
                // A connection that was dropped before it was answered: not ours to end on.
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::ConnectionReset
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            match receive_handshake(stream, code) {
                Ok(incoming) => return Ok(incoming),
                Err(Error::WrongCode) => {
                    wrong += 1;
                    if wrong >= MAX_WRONG_CODES {
                        return Err(Error::TooManyWrongCodes);
                    }
                }
                // Something else connected, or the connection dropped: keep waiting.
                Err(_) => {}
            }
        }
    }
}

fn receive_handshake(mut stream: TcpStream, code: &str) -> Result<Incoming> {
    stream.set_nonblocking(false)?;
    let deadline = Instant::now() + ANSWER_TIMEOUT;
    stream.set_write_timeout(Some(ANSWER_TIMEOUT))?;
    let mut hello = [0u8; MAGIC.len() + 1 + SPAKE_MESSAGE_LEN];
    read_by(&mut stream, &mut hello, deadline)?;
    if &hello[..MAGIC.len()] != MAGIC || hello[MAGIC.len()] != VERSION {
        return Err(Error::NotTrusted);
    }
    let from_sender = &hello[MAGIC.len() + 1..];
    let (exchange, from_receiver) = Spake2::<Ed25519Group>::start_b(
        &Password::new(code.as_bytes()),
        &Identity::new(SENDER),
        &Identity::new(RECEIVER),
    );
    stream.write_all(&from_receiver)?;
    let mut proof = [0u8; PROOF_LEN];
    read_by(&mut stream, &mut proof, deadline)?;
    // A malformed message cannot have come from someone who knows the code.
    let shared = exchange.finish(from_sender).map_err(|_| Error::WrongCode);
    let keys = shared.and_then(|shared| Ok(keys(&shared, from_sender, &from_receiver)?));
    match keys {
        Ok(keys) if bool::from(keys.sender_proof.ct_eq(&proof)) => {
            stream.write_all(&[1])?;
            stream.write_all(&keys.receiver_proof)?;
            // The old PC counts what it will send before it sends anything, which
            // can take minutes: wait for as long as the user does.
            stream.set_read_timeout(None)?;
            Ok(Incoming {
                stream,
                key: keys.stream,
                receipt: keys.receipt,
            })
        }
        _ => {
            let _ = stream.write_all(&[0]);
            Err(Error::WrongCode)
        }
    }
}

/// A connection from the old PC that knew the code.
pub struct Incoming {
    stream: TcpStream,
    key: Zeroizing<[u8; 32]>,
    receipt: [u8; PROOF_LEN],
}

impl Incoming {
    /// Something that ends this transfer from another thread.
    pub fn stopper(&self) -> io::Result<Stopper> {
        Ok(Stopper(self.stream.try_clone()?))
    }

    /// Opens the backup that is arriving. Waits, for as long as it takes, for
    /// the old PC to start sending; [`Stopper::stop`] ends the wait.
    pub fn reader(&self) -> backup::Result<BackupReader<StreamSource<BufReader<TcpStream>>>> {
        let stream = BufReader::new(self.stream.try_clone()?);
        let reader = BackupReader::open_transfer(StreamSource(stream), &self.key)?;
        // From here the backup is on its way, and a long silence means the old PC is gone.
        self.stream.set_read_timeout(Some(TRANSFER_TIMEOUT))?;
        Ok(reader)
    }

    /// Tells the old PC that the whole backup was read.
    pub fn acknowledge(mut self) -> io::Result<()> {
        self.stream.write_all(&self.receipt)?;
        self.stream.flush()
    }
}

/// Connects to the new PC at `address` and proves knowledge of `code`.
/// `keep_going` returns false to stop trying to reach it.
pub fn connect(
    address: SocketAddrV4,
    code: &str,
    keep_going: &dyn Fn() -> bool,
) -> Result<Outgoing> {
    if !nearby(*address.ip()) {
        return Err(Error::Io(io::Error::other(format!(
            "{} is not on a network this PC is on. Type the address the new PC shows, \
             with both PCs on the same network or cable.",
            address.ip()
        ))));
    }
    let mut stream = reach(*address.ip(), keep_going, || {
        TcpStream::connect_timeout(&SocketAddr::V4(address), CONNECT_TIMEOUT)
    })?;
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
    stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
    let (exchange, from_sender) = Spake2::<Ed25519Group>::start_a(
        &Password::new(code.as_bytes()),
        &Identity::new(SENDER),
        &Identity::new(RECEIVER),
    );
    let mut hello = MAGIC.to_vec();
    hello.push(VERSION);
    hello.extend_from_slice(&from_sender);
    stream.write_all(&hello)?;
    let mut from_receiver = [0u8; SPAKE_MESSAGE_LEN];
    read_by(&mut stream, &mut from_receiver, deadline)?;
    let shared = exchange
        .finish(&from_receiver)
        .map_err(|_| Error::NotTrusted)?;
    let keys = keys(&shared, &from_sender, &from_receiver)?;
    stream.write_all(&keys.sender_proof)?;
    let mut answer = [0u8; 1];
    read_by(&mut stream, &mut answer, deadline)?;
    if answer[0] != 1 {
        return Err(Error::WrongCode);
    }
    let mut proof = [0u8; PROOF_LEN];
    read_by(&mut stream, &mut proof, deadline)?;
    if !bool::from(keys.receiver_proof.ct_eq(&proof)) {
        return Err(Error::NotTrusted);
    }
    // The new PC may take as long as its user needs to choose what to put back.
    stream.set_write_timeout(None)?;
    stream.set_read_timeout(None)?;
    Ok(Outgoing {
        stream,
        key: keys.stream,
        receipt: keys.receipt,
    })
}

/// A connection to the new PC, which knew the code.
pub struct Outgoing {
    stream: TcpStream,
    key: Zeroizing<[u8; 32]>,
    receipt: [u8; PROOF_LEN],
}

impl Outgoing {
    /// Something that ends this transfer from another thread.
    pub fn stopper(&self) -> io::Result<Stopper> {
        Ok(Stopper(self.stream.try_clone()?))
    }

    /// The key to seal the backup with.
    pub fn key(&self) -> &[u8; 32] {
        &self.key
    }

    /// Where to write the backup.
    pub fn sink(&self) -> io::Result<StreamSink<BufWriter<TcpStream>>> {
        Ok(StreamSink(BufWriter::new(self.stream.try_clone()?)))
    }

    /// Waits for the new PC to say that it read the whole backup. Its user may
    /// still be choosing what to put back, so this waits for as long as that
    /// takes; [`Stopper::stop`] ends the wait.
    pub fn finish(mut self) -> Result<()> {
        self.stream.shutdown(Shutdown::Write)?;
        let mut receipt = [0u8; PROOF_LEN];
        match self.stream.read_exact(&mut receipt) {
            Ok(()) if bool::from(self.receipt.ct_eq(&receipt)) => Ok(()),
            _ => Err(Error::Io(io::Error::other(
                "the new PC did not confirm that it received everything",
            ))),
        }
    }
}

/// Asks at each of `targets`, from the local address given with it, who is
/// waiting to receive, and collects the answers for `wait`.
pub fn probe(targets: &[(Ipv4Addr, SocketAddrV4)], wait: Duration) -> Vec<Found> {
    let sockets: Vec<UdpSocket> = targets
        .iter()
        .filter_map(|(local, target)| {
            let socket = UdpSocket::bind(SocketAddrV4::new(*local, 0)).ok()?;
            socket.set_broadcast(true).ok()?;
            socket.set_nonblocking(true).ok()?;
            socket.send_to(PROBE, target).ok()?;
            Some(socket)
        })
        .collect();
    let mut found: Vec<Found> = Vec::new();
    let until = Instant::now() + wait;
    while Instant::now() < until {
        for socket in &sockets {
            let mut reply = [0u8; REPLY.len() + 2 + MAX_NAME * 4];
            // A few at a time, so that a flood of answers cannot outlast `wait`.
            for _ in 0..MAX_ANSWERS {
                let Ok((length, SocketAddr::V4(from))) = socket.recv_from(&mut reply) else {
                    break;
                };
                let Some(rest) = reply[..length].strip_prefix(REPLY) else {
                    continue;
                };
                let (Some(port), Some(name)) = (rest.get(..2), rest.get(2..)) else {
                    continue;
                };
                let address = SocketAddrV4::new(*from.ip(), u16::from_be_bytes([port[0], port[1]]));
                if nearby(*from.ip())
                    && found.len() < MAX_ANSWERS
                    && !found.iter().any(|f| f.address == address)
                {
                    found.push(Found {
                        name: String::from_utf8_lossy(name)
                            .chars()
                            .take(MAX_NAME)
                            .collect(),
                        address,
                    });
                }
            }
        }
        std::thread::sleep(POLL);
    }
    found
}

/// Looks on every network of this PC for PCs that are waiting to receive.
pub fn find(wait: Duration) -> Vec<Found> {
    let everyone = SocketAddrV4::new(Ipv4Addr::BROADCAST, PORT);
    // One question per network adapter, so a cable link is asked as well as the Wi-Fi.
    let mut targets = vec![(Ipv4Addr::UNSPECIFIED, everyone)];
    if let Ok(addresses) = crate::network::addresses() {
        targets.extend(
            addresses
                .into_iter()
                .filter(|ip| nearby(*ip) && !ip.is_loopback())
                .map(|ip| (ip, everyone)),
        );
    }
    let mut found = probe(&targets, wait);
    // A PC on two of this PC's networks answers on both: list it once.
    let mut names = std::collections::HashSet::new();
    found.retain(|pc| names.insert((pc.name.clone(), pc.address.port())));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        backup::{Existing, Protection, RootKind, restore},
        job::{Plan, Source},
    };
    use std::{
        fs,
        sync::atomic::{AtomicBool, Ordering},
        thread,
    };

    const LOOPBACK: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);

    fn listener() -> (Listener, SocketAddrV4) {
        let listener = Listener::bind(LOOPBACK, LOOPBACK, "NEW-PC").unwrap();
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, listener.port().unwrap());
        (listener, address)
    }

    fn forever() -> bool {
        true
    }

    #[test]
    fn a_backup_sent_with_the_right_code_arrives_and_is_confirmed() {
        let (old_pc, new_pc) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let documents = old_pc.path().join("Documents");
        fs::create_dir_all(documents.join("Work")).unwrap();
        fs::write(documents.join("letter.txt"), b"dear new PC").unwrap();
        fs::write(documents.join("Work/big.bin"), vec![3u8; 3_000_000]).unwrap();

        let (listener, address) = listener();
        let code = new_code().unwrap();
        let destination = new_pc.path().to_owned();
        let receiver = thread::spawn({
            let code = code.clone();
            move || {
                let incoming = listener.accept(&code, &forever).unwrap();
                let mut reader = incoming.reader().unwrap();
                assert_eq!(reader.begin().computer, "OLD-PC");
                let target = |_| Some(destination.clone());
                let report = restore(
                    &mut reader,
                    &target,
                    Existing::Keep,
                    &mut |_, _| {},
                    &mut |_| true,
                )
                .unwrap();
                incoming.acknowledge().unwrap();
                report
            }
        });

        let outgoing = connect(address, &code, &forever).unwrap();
        let plan = Plan {
            computer: "OLD-PC".into(),
            created: 1_800_000_000,
            sources: vec![Source {
                kind: RootKind::Folder,
                label: "Documents".into(),
                path: documents,
                app_data: Vec::new(),
                read_from: None,
            }],
            documents: Vec::new(),
            expected: Default::default(),
        };
        let sent = plan
            .run(
                outgoing.sink().unwrap(),
                &Protection::Key(outgoing.key()),
                &mut |_| true,
            )
            .unwrap();
        outgoing.finish().unwrap();

        let report = receiver.join().unwrap();
        assert_eq!((sent.files, report.files), (2, 2));
        assert_eq!(report.backup, sent);
        assert_eq!(
            fs::read(new_pc.path().join("letter.txt")).unwrap(),
            b"dear new PC"
        );
        assert_eq!(
            fs::read(new_pc.path().join("Work/big.bin")).unwrap(),
            vec![3u8; 3_000_000]
        );
    }

    #[test]
    fn a_wrong_code_is_refused_and_the_right_one_still_works_afterwards() {
        let (listener, address) = listener();
        let receiver = thread::spawn(move || listener.accept("12345678", &forever).map(|_| ()));
        assert!(matches!(
            connect(address, "00000000", &forever),
            Err(Error::WrongCode)
        ));
        assert!(matches!(
            connect(address, "12345679", &forever),
            Err(Error::WrongCode)
        ));
        let outgoing = connect(address, "12345678", &forever).unwrap();
        receiver.join().unwrap().unwrap();
        drop(outgoing);
    }

    #[test]
    fn three_wrong_codes_end_the_wait() {
        let (listener, address) = listener();
        let receiver = thread::spawn(move || listener.accept("12345678", &forever).map(|_| ()));
        for guess in ["00000001", "00000002", "00000003"] {
            assert!(matches!(
                connect(address, guess, &forever),
                Err(Error::WrongCode)
            ));
        }
        assert!(matches!(
            receiver.join().unwrap(),
            Err(Error::TooManyWrongCodes)
        ));
        // The listener is gone, so even the right code now finds nobody.
        assert!(matches!(
            connect(address, "12345678", &forever),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn something_else_connecting_is_ignored_and_does_not_use_up_a_try() {
        let (listener, address) = listener();
        let receiver = thread::spawn(move || listener.accept("12345678", &forever).map(|_| ()));
        for _ in 0..5 {
            let mut other = TcpStream::connect(address).unwrap();
            other
                .write_all(b"GET / HTTP/1.1\r\nHost: example\r\n\r\n and some more bytes")
                .unwrap();
        }
        drop(TcpStream::connect(address).unwrap());
        let outgoing = connect(address, "12345678", &forever).unwrap();
        receiver.join().unwrap().unwrap();
        drop(outgoing);
    }

    #[test]
    fn the_wait_can_be_stopped() {
        let (listener, _) = listener();
        let stop = AtomicBool::new(false);
        thread::scope(|scope| {
            let waiting =
                scope.spawn(|| listener.accept("12345678", &|| !stop.load(Ordering::Relaxed)));
            thread::sleep(Duration::from_millis(150));
            stop.store(true, Ordering::Relaxed);
            assert!(matches!(waiting.join().unwrap(), Err(Error::Cancelled)));
        });
    }

    /// A PC that answers without knowing the code must not be sent anything.
    #[test]
    fn a_pc_that_does_not_know_the_code_is_not_trusted() {
        let fake = TcpListener::bind(LOOPBACK).unwrap();
        let SocketAddr::V4(address) = fake.local_addr().unwrap() else {
            unreachable!()
        };
        let impostor = thread::spawn(move || {
            let (mut stream, _) = fake.accept().unwrap();
            let mut hello = [0u8; MAGIC.len() + 1 + SPAKE_MESSAGE_LEN];
            stream.read_exact(&mut hello).unwrap();
            // It runs the exchange with a guess, then claims success.
            let (_, message) = Spake2::<Ed25519Group>::start_b(
                &Password::new(b"00000000"),
                &Identity::new(SENDER),
                &Identity::new(RECEIVER),
            );
            stream.write_all(&message).unwrap();
            let mut proof = [0u8; PROOF_LEN];
            stream.read_exact(&mut proof).unwrap();
            stream.write_all(&[1]).unwrap();
            stream.write_all(&[0u8; PROOF_LEN]).unwrap();
        });
        assert!(matches!(
            connect(address, "12345678", &forever),
            Err(Error::NotTrusted)
        ));
        impostor.join().unwrap();
    }

    /// A relay between the two PCs can pass the handshake along without knowing
    /// the code, but it cannot make the receipt.
    #[test]
    fn only_a_receipt_made_from_the_key_counts_as_received() {
        for forged in [vec![1u8], vec![1u8; PROOF_LEN], Vec::new()] {
            let (listener, address) = listener();
            let receiver = thread::spawn(move || {
                let mut incoming = listener.accept("12345678", &forever).unwrap();
                incoming.stream.write_all(&forged).unwrap();
            });
            let outgoing = connect(address, "12345678", &forever).unwrap();
            receiver.join().unwrap();
            assert!(matches!(outgoing.finish(), Err(Error::Io(_))));
        }
    }

    /// The old PC counts what it will send before it sends anything, and the new
    /// PC's user may take as long as they like to choose. Either wait is ended
    /// from another thread when the user cancels.
    #[test]
    fn a_pc_waiting_for_the_backup_to_start_is_stopped_at_once() {
        let (listener, address) = listener();
        let receiver = thread::spawn(move || {
            let incoming = listener.accept("12345678", &forever).unwrap();
            let stopper = incoming.stopper().unwrap();
            // Nothing arrives: the old PC is "still counting".
            let waiting = thread::spawn(move || incoming.reader().map(|_| ()));
            thread::sleep(Duration::from_millis(300));
            assert!(!waiting.is_finished(), "it must wait, not time out");
            stopper.stop();
            assert!(waiting.join().unwrap().is_err());
        });
        let outgoing = connect(address, "12345678", &forever).unwrap();
        receiver.join().unwrap();
        drop(outgoing);
    }

    #[test]
    fn a_pc_waiting_for_the_receipt_is_stopped_at_once() {
        let (listener, address) = listener();
        let receiver = thread::spawn(move || listener.accept("12345678", &forever).unwrap());
        let outgoing = connect(address, "12345678", &forever).unwrap();
        // The new PC holds the connection and says nothing: its user is "still choosing".
        let held = receiver.join().unwrap();
        let stopper = outgoing.stopper().unwrap();
        let waiting = thread::spawn(move || outgoing.finish());
        thread::sleep(Duration::from_millis(300));
        assert!(!waiting.is_finished(), "it must wait, not time out");
        stopper.stop();
        assert!(waiting.join().unwrap().is_err());
        drop(held);
    }

    /// While the new PC's user chooses, nothing is read there, so the old PC
    /// fills the connection and waits in a write.
    #[test]
    fn a_pc_waiting_to_send_more_is_stopped_at_once() {
        let (listener, address) = listener();
        let receiver = thread::spawn(move || listener.accept("12345678", &forever).unwrap());
        let outgoing = connect(address, "12345678", &forever).unwrap();
        let held = receiver.join().unwrap();
        let stopper = outgoing.stopper().unwrap();
        let mut connection = outgoing.stream.try_clone().unwrap();
        // Block after block, as a backup is written: far more than a connection
        // holds when the other end reads nothing.
        let sending = thread::spawn(move || {
            let block = vec![0u8; 1024 * 1024];
            (0..512).try_for_each(|_| connection.write_all(&block))
        });
        thread::sleep(Duration::from_millis(500));
        assert!(!sending.is_finished(), "it must wait, not time out");
        stopper.stop();
        assert!(sending.join().unwrap().is_err());
        drop(held);
    }

    /// One connection that sends a byte now and then must not keep the new PC
    /// from answering the old one for longer than its allowance.
    #[test]
    fn a_connection_that_dawdles_is_dropped_and_the_old_pc_is_answered() {
        let (listener, address) = listener();
        let receiver = thread::spawn(move || listener.accept("12345678", &forever).map(|_| ()));
        let mut dawdler = TcpStream::connect(address).unwrap();
        let dripping = thread::spawn(move || {
            // A byte every second would restart a timeout that counted from the last byte.
            for byte in MAGIC.iter().cycle().take(40) {
                if dawdler.write_all(&[*byte]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
        });
        let started = Instant::now();
        // Queued behind the dawdler; answered once the dawdler's allowance is spent.
        let outgoing = connect(address, "12345678", &forever).unwrap();
        assert!(started.elapsed() < HANDSHAKE_TIMEOUT);
        receiver.join().unwrap().unwrap();
        drop(outgoing);
        dripping.join().unwrap();
    }

    #[test]
    fn a_waiting_pc_is_found_with_its_name_and_port() {
        let (listener, address) = listener();
        let discovery = SocketAddrV4::new(Ipv4Addr::LOCALHOST, listener.discovery_port().unwrap());
        let stop = AtomicBool::new(false);
        thread::scope(|scope| {
            let waiting =
                scope.spawn(|| listener.accept("12345678", &|| !stop.load(Ordering::Relaxed)));
            let found = probe(
                &[(Ipv4Addr::LOCALHOST, discovery)],
                Duration::from_millis(400),
            );
            stop.store(true, Ordering::Relaxed);
            assert!(matches!(waiting.join().unwrap(), Err(Error::Cancelled)));
            assert_eq!(
                found,
                [Found {
                    name: "NEW-PC".into(),
                    address
                }]
            );
        });
        // With nobody waiting, nobody is found.
        assert!(
            probe(
                &[(Ipv4Addr::LOCALHOST, discovery)],
                Duration::from_millis(150)
            )
            .is_empty()
        );
    }

    #[test]
    fn codes_are_eight_digits_and_typed_codes_are_tidied() {
        let codes: Vec<String> = (0..50).map(|_| new_code().unwrap()).collect();
        assert!(
            codes
                .iter()
                .all(|c| c.len() == 8 && c.bytes().all(|b| b.is_ascii_digit()))
        );
        assert!(codes.iter().any(|c| c != &codes[0]), "codes differ");
        assert_eq!(tidy_code("1234 5678").as_deref(), Some("12345678"));
        assert_eq!(tidy_code(" 1234-5678 ").as_deref(), Some("12345678"));
        for bad in ["", "1234567", "123456789", "1234 567a", "１２３４５６７８"] {
            assert_eq!(tidy_code(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_pc_that_does_not_answer_is_tried_again_then_reported_in_plain_words() {
        let ip = Ipv4Addr::new(192, 168, 1, 20);
        let silent = || io::Error::new(io::ErrorKind::TimedOut, "timed out");
        // Answers at the third try.
        let mut tries = 0;
        let reached = reach(ip, &forever, || {
            tries += 1;
            if tries < 3 { Err(silent()) } else { Ok(tries) }
        });
        assert_eq!(reached.unwrap(), 3);
        // Never answers: tried as often as allowed, then explained.
        let mut tries = 0;
        let Err(Error::Io(e)) = reach(ip, &forever, || -> io::Result<()> {
            tries += 1;
            Err(silent())
        }) else {
            panic!("a PC that never answers was reached");
        };
        assert_eq!(tries, CONNECT_TRIES);
        let said = e.to_string();
        assert!(said.contains("192.168.1.20 did not answer"), "{said}");
        assert!(said.contains("guest and office networks"), "{said}");
        // Stopped between tries: no more are made.
        let mut tries = 0;
        let stopped = reach(ip, &|| false, || -> io::Result<()> {
            tries += 1;
            Err(silent())
        });
        assert!(matches!(stopped, Err(Error::Cancelled)));
        assert_eq!(tries, 1);
    }

    #[test]
    fn an_address_where_nothing_waits_is_reported_at_once() {
        // A port that was just given up, so nothing listens on it.
        let address = {
            let (listener, address) = listener();
            drop(listener);
            address
        };
        let started = Instant::now();
        let Err(Error::Io(e)) = connect(address, "12345678", &forever) else {
            panic!("connected to a port where nothing listens");
        };
        assert!(
            e.to_string()
                .starts_with("Nothing is waiting at 127.0.0.1."),
            "{e}"
        );
        // Refused is an answer: it is not tried again. Windows takes about two
        // seconds to report it; three tries with pauses would take over eight.
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_pc_outside_the_private_network_is_never_connected_to() {
        let public = SocketAddrV4::new(Ipv4Addr::new(93, 184, 216, 34), PORT);
        assert!(matches!(
            connect(public, "12345678", &forever),
            Err(Error::Io(_))
        ));
        assert!(nearby(Ipv4Addr::new(192, 168, 1, 20)));
        assert!(nearby(Ipv4Addr::new(169, 254, 7, 7)), "a cable link");
        assert!(!nearby(Ipv4Addr::new(8, 8, 8, 8)));
        // Whatever range this PC's own networks use, an address on them counts.
        #[cfg(windows)]
        for ip in crate::network::addresses().unwrap() {
            assert!(nearby(ip), "{ip}, one of this PC's own addresses");
        }
    }
}
