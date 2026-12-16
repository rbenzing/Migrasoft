//! The backup as a sequence of sealed blocks.
//!
//! Layout of a part file (and of a byte stream, which is a single part):
//!
//! ```text
//! header   92 bytes, the same in every part except the part number
//! block*   4-byte big-endian length, then that many sealed bytes
//! ```
//!
//! The top bit of a block's length marks the last block of the backup. Each
//! block is at most 1 MiB of data, compressed with Zstandard when that makes
//! it smaller, then sealed with AES-256-GCM.
//!
//! Encryption follows the STREAM construction (Hoang, Reyhanitabar, Rogaway
//! and Vizár, 2015): one key per backup, and a nonce made of the block number
//! and the last-block flag. Blocks therefore cannot be reordered, dropped,
//! repeated or cut off at the end without the reader noticing.
//!
//! With a password, the key comes from Argon2id. Without one, a random key is
//! stored in the header: the backup is still checked for damage, but anyone
//! who has it can read it.

use super::{Error, Result};
use crate::crypto;
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Nonce, Payload},
};
use hkdf::Hkdf;
use sha2::Sha256;
use std::{
    fs::File,
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"MSBK";
const VERSION: u16 = 1;
const FLAG_PASSWORD: u8 = 1;
/// The key was agreed between two PCs and is stored nowhere.
const FLAG_KEY: u8 = 2;
/// Bytes of the header that are the same in every part.
const IDENTITY_LEN: usize = 88;
pub(super) const HEADER_LEN: usize = IDENTITY_LEN + 4;
/// Bytes of the header that the keys are bound to: everything before the key check.
const BOUND_LEN: usize = 72;

/// Data per block before compression.
pub(super) const BLOCK: usize = 1024 * 1024;
const TAG: usize = 16;
/// One codec byte, the data and the authentication tag.
const MAX_SEALED: usize = 1 + BLOCK + TAG;
const LAST: u32 = 1 << 31;

const CODEC_RAW: u8 = 0;
const CODEC_ZSTD: u8 = 1;
const ZSTD_LEVEL: i32 = 3;

/// Default size of a part file. FAT32 drives cannot hold a file of 4 GiB or more.
pub const PART_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Bytes handed to a drive, or asked of it, at a time. A USB stick that has
/// used up its fast cache took a backup at 19 MB/s in pieces of this size, each
/// starting at a multiple of it, and at 4 MB/s in pieces of a block's odd size.
const PIECE: usize = 8 * 1024 * 1024;

/// Where in memory a piece read from a drive must start, when the file is read
/// past Windows' cache: a multiple of the drive's sector size.
const ALIGN: usize = 4096;

/// How a new backup is protected.
pub enum Protection<'a> {
    /// Encrypted: only this password opens it.
    Password(&'a [u8]),
    /// Encrypted with a key the sending and receiving PC agreed on for one
    /// transfer. The key is not stored in the stream.
    Key(&'a [u8; 32]),
    /// Readable by anyone who has the backup.
    None,
}

/// What a reader opens a backup with.
pub(super) enum Unlock<'a> {
    /// A backup on a drive: its password, if it has one.
    Password(Option<&'a [u8]>),
    /// A transfer: the key agreed for it.
    Key(&'a [u8; 32]),
}

/// Where the blocks of a backup go.
pub trait Sink {
    /// Called once, before any block, with the header for part 0.
    fn begin(&mut self, header: &[u8; HEADER_LEN]) -> io::Result<()>;
    /// One whole block: its length prefix and sealed bytes.
    fn block(&mut self, framed: &[u8]) -> io::Result<()>;
    /// Called once, after the last block. Data must be durable when it returns.
    fn finish(&mut self) -> io::Result<()>;
}

/// Where the blocks of a backup come from.
pub trait Source {
    /// The header of part 0.
    fn header(&mut self) -> Result<[u8; HEADER_LEN]>;
    /// Reads exactly `into.len()` bytes. `start` is true at the start of a block,
    /// the only place where a part may end.
    fn read(&mut self, into: &mut [u8], start: bool) -> Result<()>;
}

fn part_name(index: u32) -> String {
    format!("backup-{:04}.msb", index + 1)
}

/// True for the name of a part file, as written by [`FolderSink`].
pub fn is_part_name(name: &str) -> bool {
    name.strip_prefix("backup-")
        .and_then(|rest| rest.strip_suffix(".msb"))
        .is_some_and(|digits| digits.len() >= 4 && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether the backup in `folder` asks for a password, without opening it.
pub fn folder_needs_password(folder: &Path) -> Result<bool> {
    // Only the header: this is asked of every backup on every drive.
    let mut header = [0; HEADER_LEN];
    match File::open(folder.join(part_name(0))) {
        Ok(mut file) => read_or_incomplete(&mut file, &mut header)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Error::Incomplete),
        Err(e) => return Err(e.into()),
    }
    if &header[..4] != MAGIC {
        return Err(Error::Damaged("not a Migrasoft backup"));
    }
    if u16::from_be_bytes([header[4], header[5]]) != VERSION {
        return Err(Error::Unsupported);
    }
    Ok(header[6] & FLAG_PASSWORD != 0)
}

/// Hands bytes on to `out` in pieces of exactly `size`, but for the last.
struct Pieces<W: Write> {
    out: W,
    pending: Vec<u8>,
    size: usize,
}

impl<W: Write> Pieces<W> {
    fn new(out: W, size: usize) -> Self {
        Self {
            out,
            pending: Vec::with_capacity(size),
            size,
        }
    }

    fn write_all(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let take = (self.size - self.pending.len()).min(bytes.len());
            self.pending.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            if self.pending.len() == self.size {
                self.out.write_all(&self.pending)?;
                self.pending.clear();
            }
        }
        Ok(())
    }

    /// Hands on what is left and returns `out`.
    fn finish(mut self) -> io::Result<W> {
        self.out.write_all(&self.pending)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// Reads `inner` in pieces of `size` bytes, into memory that starts at a
/// multiple of [`ALIGN`], as a file read past Windows' cache requires.
struct PieceReader<R: Read> {
    inner: R,
    memory: Vec<u8>,
    /// Where the aligned piece starts in `memory`.
    at: usize,
    size: usize,
    start: usize,
    end: usize,
}

impl<R: Read> PieceReader<R> {
    fn new(inner: R, size: usize) -> Self {
        let memory = vec![0u8; size + ALIGN];
        let at = memory.as_ptr().align_offset(ALIGN);
        Self {
            inner,
            memory,
            at,
            size,
            start: 0,
            end: 0,
        }
    }
}

impl<R: Read> BufRead for PieceReader<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.start == self.end {
            let piece = &mut self.memory[self.at..self.at + self.size];
            let read = loop {
                match self.inner.read(piece) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    other => break other?,
                }
            };
            (self.start, self.end) = (0, read);
        }
        Ok(&self.memory[self.at + self.start..self.at + self.end])
    }

    fn consume(&mut self, amount: usize) {
        self.start = (self.start + amount).min(self.end);
    }
}

impl<R: Read> Read for PieceReader<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let take = available.len().min(into.len());
        into[..take].copy_from_slice(&available[..take]);
        self.consume(take);
        Ok(take)
    }
}

/// Opens a part to read it from the drive itself, not from what Windows still
/// holds of it in memory: the check after a backup must see what the drive
/// gives back. A file system that cannot be read that way is read as usual.
fn open_from_drive(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
        const ERROR_INVALID_PARAMETER: i32 = 87;
        match File::options()
            .read(true)
            .custom_flags(FILE_FLAG_NO_BUFFERING)
            .open(path)
        {
            Err(e) if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER) => File::open(path),
            opened => opened,
        }
    }
    #[cfg(not(windows))]
    File::open(path)
}

fn with_part(header: &[u8; HEADER_LEN], index: u32) -> [u8; HEADER_LEN] {
    let mut h = *header;
    h[IDENTITY_LEN..].copy_from_slice(&index.to_be_bytes());
    h
}

/// Writes a backup into a folder as numbered part files.
pub struct FolderSink {
    folder: PathBuf,
    limit: u64,
    header: [u8; HEADER_LEN],
    part: u32,
    written: u64,
    file: Option<Pieces<File>>,
}

impl FolderSink {
    /// `folder` must exist and be empty of backup parts. `part_bytes` is the most
    /// one part file may hold; it is raised if needed so that a part holds one block.
    pub fn new(folder: &Path, part_bytes: u64) -> Self {
        Self {
            folder: folder.to_owned(),
            limit: part_bytes.max((HEADER_LEN + 4 + MAX_SEALED) as u64),
            header: [0; HEADER_LEN],
            part: 0,
            written: 0,
            file: None,
        }
    }

    fn open_part(&mut self) -> io::Result<()> {
        let path = self.folder.join(part_name(self.part));
        let file = File::options().write(true).create_new(true).open(path)?;
        let mut file = Pieces::new(file, PIECE);
        file.write_all(&with_part(&self.header, self.part))?;
        self.written = HEADER_LEN as u64;
        self.file = Some(file);
        Ok(())
    }

    fn close_part(&mut self) -> io::Result<()> {
        if let Some(file) = self.file.take() {
            file.finish()?.sync_all()?;
        }
        Ok(())
    }
}

impl Sink for FolderSink {
    fn begin(&mut self, header: &[u8; HEADER_LEN]) -> io::Result<()> {
        self.header = *header;
        self.part = 0;
        self.open_part()
    }

    fn block(&mut self, framed: &[u8]) -> io::Result<()> {
        if self.written > HEADER_LEN as u64 && self.written + framed.len() as u64 > self.limit {
            self.close_part()?;
            self.part += 1;
            self.open_part()?;
        }
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| io::Error::other("backup not started"))?;
        file.write_all(framed)?;
        self.written += framed.len() as u64;
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        self.close_part()
    }
}

/// Reads a backup from a folder of numbered part files.
pub struct FolderSource {
    folder: PathBuf,
    header: Option<[u8; HEADER_LEN]>,
    part: u32,
    file: Option<PieceReader<File>>,
}

impl FolderSource {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            header: None,
            part: 0,
            file: None,
        }
    }

    /// Opens part `index` and checks that it belongs to this backup.
    fn open_part(&mut self, index: u32) -> Result<[u8; HEADER_LEN]> {
        let path = self.folder.join(part_name(index));
        let file = match open_from_drive(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Error::Incomplete),
            Err(e) => return Err(e.into()),
        };
        let mut file = PieceReader::new(file, PIECE);
        let mut header = [0; HEADER_LEN];
        read_or_incomplete(&mut file, &mut header)?;
        if let Some(first) = &self.header
            && header != with_part(first, index)
        {
            return Err(Error::Damaged("a part belongs to another backup"));
        }
        self.part = index;
        self.file = Some(file);
        Ok(header)
    }
}

impl Source for FolderSource {
    fn header(&mut self) -> Result<[u8; HEADER_LEN]> {
        let header = self.open_part(0)?;
        self.header = Some(header);
        Ok(header)
    }

    fn read(&mut self, into: &mut [u8], start: bool) -> Result<()> {
        let file = self
            .file
            .as_mut()
            .ok_or(Error::Invalid("backup not opened"))?;
        if start && file.fill_buf()?.is_empty() {
            self.open_part(self.part + 1)?;
        }
        let file = self
            .file
            .as_mut()
            .ok_or(Error::Invalid("backup not opened"))?;
        read_or_incomplete(file, into)
    }
}

fn read_or_incomplete(from: &mut impl Read, into: &mut [u8]) -> Result<()> {
    from.read_exact(into).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::Incomplete
        } else {
            Error::Io(e)
        }
    })
}

/// Writes a backup to any byte stream, as one part.
pub struct StreamSink<W: Write>(pub W);

impl<W: Write> Sink for StreamSink<W> {
    fn begin(&mut self, header: &[u8; HEADER_LEN]) -> io::Result<()> {
        self.0.write_all(header)
    }

    fn block(&mut self, framed: &[u8]) -> io::Result<()> {
        self.0.write_all(framed)
    }

    fn finish(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Reads a backup from any byte stream.
pub struct StreamSource<R: Read>(pub R);

impl<R: Read> Source for StreamSource<R> {
    fn header(&mut self) -> Result<[u8; HEADER_LEN]> {
        let mut header = [0; HEADER_LEN];
        read_or_incomplete(&mut self.0, &mut header)?;
        Ok(header)
    }

    fn read(&mut self, into: &mut [u8], _start: bool) -> Result<()> {
        read_or_incomplete(&mut self.0, into)
    }
}

fn crypt<T>(r: std::result::Result<T, crypto::Error>) -> Result<T> {
    r.map_err(|_| Error::Io(io::Error::other("cryptographic operation failed")))
}

/// The backup's encryption key and its header check value, both bound to the header.
fn derive(master: &[u8; 32], header: &[u8; HEADER_LEN]) -> Result<(Aes256Gcm, [u8; 16])> {
    let id = &header[8..24];
    let expand = |label: &[u8], out: &mut [u8]| {
        let mut info = label.to_vec();
        info.extend_from_slice(&header[..BOUND_LEN]);
        Hkdf::<Sha256>::new(Some(id), master)
            .expand(&info, out)
            .map_err(|_| Error::Io(io::Error::other("key derivation failed")))
    };
    let mut key = Zeroizing::new([0u8; 32]);
    expand(b"migrasoft/backup/v1/stream", &mut key[..])?;
    let mut check = [0u8; 16];
    expand(b"migrasoft/backup/v1/check", &mut check)?;
    let cipher = Aes256Gcm::new_from_slice(&key[..])
        .map_err(|_| Error::Io(io::Error::other("key setup failed")))?;
    Ok((cipher, check))
}

fn nonce(counter: u64, last: bool) -> Nonce<Aes256Gcm> {
    let mut n = [0u8; 12];
    n[3..11].copy_from_slice(&counter.to_be_bytes());
    n[11] = u8::from(last);
    Nonce::<Aes256Gcm>::from(n)
}

/// Builds the header for a new backup and returns the cipher that seals it.
fn new_header(protection: &Protection) -> Result<([u8; HEADER_LEN], Aes256Gcm)> {
    let mut header = [0u8; HEADER_LEN];
    header[..4].copy_from_slice(MAGIC);
    header[4..6].copy_from_slice(&VERSION.to_be_bytes());
    header[8..24].copy_from_slice(&crypt(crypto::random::<16>())?);
    let salt = crypt(crypto::random::<16>())?;
    header[24..40].copy_from_slice(&salt);
    let master = match protection {
        Protection::Password(password) => {
            header[6] = FLAG_PASSWORD;
            crypto::derive_password(password, &salt)
                .map_err(|_| Error::Invalid("a password must be 1 to 4096 bytes"))?
        }
        Protection::Key(key) => {
            header[6] = FLAG_KEY;
            Zeroizing::new(**key)
        }
        Protection::None => {
            let key = Zeroizing::new(crypt(crypto::random::<32>())?);
            header[40..BOUND_LEN].copy_from_slice(&key[..]);
            key
        }
    };
    let (cipher, check) = derive(&master, &header)?;
    header[BOUND_LEN..IDENTITY_LEN].copy_from_slice(&check);
    Ok((header, cipher))
}

/// Checks a header and returns the cipher that opens the backup.
fn open_header(header: &[u8; HEADER_LEN], unlock: &Unlock) -> Result<Aes256Gcm> {
    if &header[..4] != MAGIC {
        return Err(Error::Damaged("not a Migrasoft backup"));
    }
    if u16::from_be_bytes([header[4], header[5]]) != VERSION {
        return Err(Error::Unsupported);
    }
    if header[IDENTITY_LEN..] != [0; 4] {
        return Err(Error::Damaged("the first part is not part 1"));
    }
    let flags = header[6];
    let master = match unlock {
        // A transfer is only ever read with the key both PCs agreed on. A stream
        // that is not keyed that way did not come from the PC that knew the code.
        Unlock::Key(key) => {
            if flags & FLAG_KEY == 0 {
                return Err(Error::Damaged("the transfer is not protected by its code"));
            }
            Zeroizing::new(**key)
        }
        Unlock::Password(_) if flags & FLAG_KEY != 0 => {
            return Err(Error::Invalid(
                "a transfer can only be read while it is being sent",
            ));
        }
        Unlock::Password(password) if flags & FLAG_PASSWORD != 0 => {
            let password = password.ok_or(Error::PasswordRequired)?;
            let salt: [u8; 16] = header[24..40]
                .try_into()
                .map_err(|_| Error::Damaged("header"))?;
            crypto::derive_password(password, &salt).map_err(|_| Error::WrongPassword)?
        }
        Unlock::Password(_) => {
            let key: [u8; 32] = header[40..BOUND_LEN]
                .try_into()
                .map_err(|_| Error::Damaged("header"))?;
            Zeroizing::new(key)
        }
    };
    let (cipher, check) = derive(&master, header)?;
    if !bool::from(check.ct_eq(&header[BOUND_LEN..IDENTITY_LEN])) {
        return Err(if flags & FLAG_KEY != 0 {
            Error::Damaged("the transfer does not match its code")
        } else if flags & FLAG_PASSWORD != 0 {
            Error::WrongPassword
        } else {
            Error::Damaged("header")
        });
    }
    Ok(cipher)
}

/// Seals bytes written to it into blocks and hands them to a [`Sink`].
pub(super) struct BlockWriter<S: Sink> {
    sink: S,
    cipher: Aes256Gcm,
    counter: u64,
    pending: Vec<u8>,
}

impl<S: Sink> BlockWriter<S> {
    pub(super) fn create(mut sink: S, protection: &Protection) -> Result<Self> {
        let (header, cipher) = new_header(protection)?;
        sink.begin(&header)?;
        Ok(Self {
            sink,
            cipher,
            counter: 0,
            pending: Vec::with_capacity(BLOCK),
        })
    }

    fn emit(&mut self, last: bool) -> Result<()> {
        let compressed = zstd::bulk::compress(&self.pending, ZSTD_LEVEL)?;
        let mut plain = Vec::with_capacity(1 + self.pending.len().min(compressed.len()));
        if compressed.len() < self.pending.len() {
            plain.push(CODEC_ZSTD);
            plain.extend_from_slice(&compressed);
        } else {
            plain.push(CODEC_RAW);
            plain.extend_from_slice(&self.pending);
        }
        let sealed = self
            .cipher
            .encrypt(
                &nonce(self.counter, last),
                Payload {
                    msg: &plain,
                    aad: &[],
                },
            )
            .map_err(|_| Error::Io(io::Error::other("encryption failed")))?;
        let mut framed = Vec::with_capacity(4 + sealed.len());
        let flag = if last { LAST } else { 0 };
        framed.extend_from_slice(&(sealed.len() as u32 | flag).to_be_bytes());
        framed.extend_from_slice(&sealed);
        self.sink.block(&framed)?;
        self.counter += 1;
        self.pending.clear();
        Ok(())
    }

    pub(super) fn write_all(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            let take = (BLOCK - self.pending.len()).min(data.len());
            self.pending.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.pending.len() == BLOCK {
                self.emit(false)?;
            }
        }
        Ok(())
    }

    /// Writes the last block and makes the backup durable.
    pub(super) fn finish(mut self) -> Result<()> {
        self.emit(true)?;
        self.sink.finish()?;
        Ok(())
    }
}

/// Opens blocks from a [`Source`] and yields the bytes that were written.
pub(super) struct BlockReader<S: Source> {
    source: S,
    cipher: Aes256Gcm,
    counter: u64,
    block: Vec<u8>,
    position: usize,
    ended: bool,
}

impl<S: Source> BlockReader<S> {
    pub(super) fn open(mut source: S, unlock: &Unlock) -> Result<Self> {
        let header = source.header()?;
        let cipher = open_header(&header, unlock)?;
        Ok(Self {
            source,
            cipher,
            counter: 0,
            block: Vec::new(),
            position: 0,
            ended: false,
        })
    }

    fn next_block(&mut self) -> Result<()> {
        if self.ended {
            return Err(Error::Damaged("data ends before the backup does"));
        }
        let mut prefix = [0u8; 4];
        self.source.read(&mut prefix, true)?;
        let prefix = u32::from_be_bytes(prefix);
        let last = prefix & LAST != 0;
        let length = (prefix & !LAST) as usize;
        if !(1 + TAG..=MAX_SEALED).contains(&length) {
            return Err(Error::Damaged("block length"));
        }
        let mut sealed = vec![0u8; length];
        self.source.read(&mut sealed, false)?;
        let plain = self
            .cipher
            .decrypt(
                &nonce(self.counter, last),
                Payload {
                    msg: &sealed,
                    aad: &[],
                },
            )
            .map_err(|_| Error::Damaged("a block does not match what was written"))?;
        self.block = match plain.split_first() {
            Some((&CODEC_RAW, data)) => data.to_vec(),
            Some((&CODEC_ZSTD, data)) => zstd::bulk::decompress(data, BLOCK)
                .map_err(|_| Error::Damaged("compressed block"))?,
            _ => return Err(Error::Damaged("block codec")),
        };
        if self.block.len() > BLOCK {
            return Err(Error::Damaged("block size"));
        }
        self.position = 0;
        self.counter += 1;
        self.ended = last;
        Ok(())
    }

    /// Reads exactly `into.len()` bytes.
    pub(super) fn read_exact(&mut self, mut into: &mut [u8]) -> Result<()> {
        while !into.is_empty() {
            if self.position == self.block.len() {
                self.next_block()?;
                continue;
            }
            let take = (self.block.len() - self.position).min(into.len());
            let (head, tail) = into.split_at_mut(take);
            head.copy_from_slice(&self.block[self.position..self.position + take]);
            self.position += take;
            into = tail;
        }
        Ok(())
    }

    /// True once every byte of the backup has been read. The last block may be
    /// empty, so this looks ahead when the current block is used up.
    pub(super) fn at_end(&mut self) -> Result<bool> {
        if self.position == self.block.len() && !self.ended {
            self.next_block()?;
        }
        Ok(self.ended && self.position == self.block.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(sink: impl Sink, protection: &Protection, data: &[u8]) {
        let mut w = BlockWriter::create(sink, protection).unwrap();
        w.write_all(data).unwrap();
        w.finish().unwrap();
    }

    fn read_all(source: impl Source, password: Option<&[u8]>, length: usize) -> Result<Vec<u8>> {
        let mut r = BlockReader::open(source, &Unlock::Password(password))?;
        let mut out = vec![0u8; length];
        r.read_exact(&mut out)?;
        Ok(out)
    }

    /// Bytes that do not compress, so block sizes are predictable.
    fn noise(length: usize) -> Vec<u8> {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect()
    }

    #[test]
    fn stream_round_trips_with_and_without_a_password() {
        let data = noise(3 * BLOCK + 17);
        for password in [None, Some(b"correct horse".as_slice())] {
            let mut bytes = Vec::new();
            let protection = password.map_or(Protection::None, Protection::Password);
            write(StreamSink(&mut bytes), &protection, &data);
            assert_eq!(
                read_all(StreamSource(&bytes[..]), password, data.len()).unwrap(),
                data
            );
        }
    }

    #[test]
    fn a_transfer_is_read_only_with_the_key_it_was_sent_under() {
        let (key, other) = ([7u8; 32], [8u8; 32]);
        let mut bytes = Vec::new();
        write(
            StreamSink(&mut bytes),
            &Protection::Key(&key),
            b"for the other PC",
        );
        assert!(
            !bytes.windows(32).any(|w| w == key),
            "the key is not in the stream"
        );
        assert!(!bytes.windows(9).any(|w| w == b"the other"));

        let open = |bytes: &[u8], unlock: Unlock| {
            let mut r = BlockReader::open(StreamSource(bytes), &unlock)?;
            let mut out = vec![0u8; 16];
            r.read_exact(&mut out)?;
            Ok::<_, Error>(out)
        };
        assert_eq!(
            open(&bytes, Unlock::Key(&key)).unwrap(),
            b"for the other PC"
        );
        assert!(matches!(
            open(&bytes, Unlock::Key(&other)),
            Err(Error::Damaged(_))
        ));
        // Not as a backup on a drive, with or without a password.
        assert!(matches!(
            open(&bytes, Unlock::Password(None)),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            open(&bytes, Unlock::Password(Some(b"pw"))),
            Err(Error::Invalid(_))
        ));

        // A receiver never accepts a stream that was not sent under its key.
        for protection in [Protection::None, Protection::Password(b"pw")] {
            let mut plain = Vec::new();
            write(StreamSink(&mut plain), &protection, b"for the other PC");
            assert!(matches!(
                open(&plain, Unlock::Key(&key)),
                Err(Error::Damaged(_))
            ));
        }
    }

    #[test]
    fn compressible_data_takes_less_room() {
        let mut bytes = Vec::new();
        write(
            StreamSink(&mut bytes),
            &Protection::None,
            &vec![7u8; 4 * BLOCK],
        );
        assert!(bytes.len() < BLOCK / 100);
    }

    #[test]
    fn a_wrong_or_missing_password_is_reported_as_such() {
        let mut bytes = Vec::new();
        write(
            StreamSink(&mut bytes),
            &Protection::Password(b"right"),
            b"secret",
        );
        assert!(matches!(
            read_all(StreamSource(&bytes[..]), Some(b"wrong"), 6),
            Err(Error::WrongPassword)
        ));
        assert!(matches!(
            read_all(StreamSource(&bytes[..]), None, 6),
            Err(Error::PasswordRequired)
        ));
    }

    #[test]
    fn a_password_backup_does_not_store_its_key_or_the_data() {
        let mut bytes = Vec::new();
        write(
            StreamSink(&mut bytes),
            &Protection::Password(b"right"),
            b"plain words here",
        );
        assert_eq!(bytes[40..BOUND_LEN], [0u8; 32]);
        assert!(!bytes.windows(11).any(|w| w == b"plain words"));
    }

    #[test]
    fn any_changed_byte_is_detected() {
        let data = noise(BLOCK + 100);
        let mut bytes = Vec::new();
        write(StreamSink(&mut bytes), &Protection::None, &data);
        // One byte in the header's key, one in the key check, one in each block.
        for index in [45, 80, HEADER_LEN + 10, bytes.len() - 5] {
            let mut damaged = bytes.clone();
            damaged[index] ^= 1;
            assert!(
                matches!(
                    read_all(StreamSource(&damaged[..]), None, data.len()),
                    Err(Error::Damaged(_))
                ),
                "byte {index}"
            );
        }
    }

    #[test]
    fn a_stream_cut_short_is_incomplete_and_nothing_can_be_read_past_the_end() {
        let data = noise(2 * BLOCK);
        let mut bytes = Vec::new();
        write(StreamSink(&mut bytes), &Protection::None, &data);
        let cut = &bytes[..bytes.len() - 40];
        assert!(matches!(
            read_all(StreamSource(cut), None, data.len()),
            Err(Error::Incomplete)
        ));
        let mut r = BlockReader::open(StreamSource(&bytes[..]), &Unlock::Password(None)).unwrap();
        let mut out = vec![0u8; data.len()];
        r.read_exact(&mut out).unwrap();
        assert!(r.at_end().unwrap());
        assert!(matches!(
            r.read_exact(&mut [0u8; 1]),
            Err(Error::Damaged(_))
        ));
    }

    #[test]
    fn blocks_cannot_be_swapped() {
        let data = noise(2 * BLOCK);
        let mut bytes = Vec::new();
        write(StreamSink(&mut bytes), &Protection::None, &data);
        let size = 4 + 1 + BLOCK + TAG;
        let (first, second) = (HEADER_LEN, HEADER_LEN + size);
        let mut swapped = bytes.clone();
        swapped[first..first + size].copy_from_slice(&bytes[second..second + size]);
        swapped[second..second + size].copy_from_slice(&bytes[first..first + size]);
        assert!(matches!(
            read_all(StreamSource(&swapped[..]), None, data.len()),
            Err(Error::Damaged(_))
        ));
    }

    #[test]
    fn a_folder_backup_splits_into_parts_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let data = noise(5 * BLOCK + 3);
        let limit = (HEADER_LEN + 2 * (4 + MAX_SEALED)) as u64;
        write(
            FolderSink::new(dir.path(), limit),
            &Protection::Password(b"pw"),
            &data,
        );
        let parts = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(parts, 3, "two full blocks per part, six blocks");
        for entry in fs::read_dir(dir.path()).unwrap() {
            assert!(entry.unwrap().metadata().unwrap().len() <= limit);
        }
        assert_eq!(
            read_all(FolderSource::new(dir.path()), Some(b"pw"), data.len()).unwrap(),
            data
        );
    }

    #[test]
    fn a_missing_part_is_incomplete_and_a_foreign_part_is_damage() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let data = noise(5 * BLOCK);
        let limit = (HEADER_LEN + 2 * (4 + MAX_SEALED)) as u64;
        write(FolderSink::new(a.path(), limit), &Protection::None, &data);
        write(FolderSink::new(b.path(), limit), &Protection::None, &data);
        fs::copy(b.path().join(part_name(1)), a.path().join(part_name(1))).unwrap();
        assert!(matches!(
            read_all(FolderSource::new(a.path()), None, data.len()),
            Err(Error::Damaged(_))
        ));
        fs::remove_file(a.path().join(part_name(1))).unwrap();
        assert!(matches!(
            read_all(FolderSource::new(a.path()), None, data.len()),
            Err(Error::Incomplete)
        ));
    }

    #[test]
    fn a_folder_sink_never_overwrites_an_existing_part() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(part_name(0)), b"mine").unwrap();
        let result =
            BlockWriter::create(FolderSink::new(dir.path(), PART_BYTES), &Protection::None);
        assert!(result.is_err());
        assert_eq!(fs::read(dir.path().join(part_name(0))).unwrap(), b"mine");
    }

    #[test]
    fn a_newer_format_and_a_foreign_file_are_told_apart() {
        let mut bytes = Vec::new();
        write(StreamSink(&mut bytes), &Protection::None, b"x");
        let mut newer = bytes.clone();
        newer[5] = 2;
        assert!(matches!(
            read_all(StreamSource(&newer[..]), None, 1),
            Err(Error::Unsupported)
        ));
        let mut foreign = bytes.clone();
        foreign[0] = b'X';
        assert!(matches!(
            read_all(StreamSource(&foreign[..]), None, 1),
            Err(Error::Damaged(_))
        ));
    }

    /// Records each write it is given.
    #[derive(Default)]
    struct Writes(Vec<Vec<u8>>);

    impl Write for Writes {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.push(bytes.to_vec());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_drive_is_written_in_whole_pieces_however_the_blocks_fall() {
        let data = noise(10_000);
        // Writes of a block's odd sizes, as the backup makes them.
        let mut pieces = Pieces::new(Writes::default(), 1024);
        for chunk in data.chunks(1024 + 21) {
            pieces.write_all(chunk).unwrap();
        }
        let writes = pieces.finish().unwrap().0;
        let (last, whole) = writes.split_last().unwrap();
        assert_eq!(whole.len(), 9);
        assert!(whole.iter().all(|w| w.len() == 1024));
        assert_eq!(last.len(), 10_000 - 9 * 1024);
        assert_eq!(writes.concat(), data);

        // Nothing written, nothing handed on.
        let none = Pieces::new(Writes::default(), 1024).finish().unwrap().0;
        assert_eq!(none.concat(), b"");
    }

    /// Records the size and place in memory of each read asked of it.
    struct Reads<'a> {
        data: &'a [u8],
        asked: Vec<(usize, usize)>,
    }

    impl Read for Reads<'_> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            self.asked
                .push((into.len(), into.as_ptr() as usize % ALIGN));
            let take = into.len().min(self.data.len());
            into[..take].copy_from_slice(&self.data[..take]);
            self.data = &self.data[take..];
            Ok(take)
        }
    }

    #[test]
    fn a_drive_is_read_in_whole_aligned_pieces_and_every_byte_arrives() {
        for length in [0, 1, 4095, 4096, 4096 * 2 + 7] {
            let data = noise(length);
            let mut reader = PieceReader::new(
                Reads {
                    data: &data,
                    asked: Vec::new(),
                },
                4096,
            );
            let mut back = Vec::new();
            // In the small reads the backup makes: a block's length, then the block.
            let mut small = [0u8; 5];
            loop {
                let read = reader.read(&mut small).unwrap();
                if read == 0 {
                    break;
                }
                back.extend_from_slice(&small[..read]);
            }
            assert_eq!(back, data, "{length} bytes");
            assert!(reader.fill_buf().unwrap().is_empty());
            assert!(
                reader.inner.asked.iter().all(|&asked| asked == (4096, 0)),
                "{length} bytes: {:?}",
                reader.inner.asked
            );
        }
    }

    #[test]
    fn a_part_is_read_from_the_drive_whole_however_long_it_is() {
        // Not a multiple of anything, so that the last read is a short one.
        let data = noise(2 * PIECE + 12_345);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("part");
        fs::write(&file, &data).unwrap();
        let mut back = Vec::new();
        PieceReader::new(open_from_drive(&file).unwrap(), PIECE)
            .read_to_end(&mut back)
            .unwrap();
        assert!(back == data, "{} bytes read of {}", back.len(), data.len());
        assert!(open_from_drive(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn whether_a_backup_needs_its_password_is_read_from_its_header_alone() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            folder_needs_password(dir.path()),
            Err(Error::Incomplete)
        ));
        write(
            FolderSink::new(dir.path(), PART_BYTES),
            &Protection::Password(b"pw"),
            b"x",
        );
        assert!(folder_needs_password(dir.path()).unwrap());
        // A first part cut short of its header is not a backup to offer.
        fs::write(dir.path().join(part_name(0)), b"MSBK").unwrap();
        assert!(matches!(
            folder_needs_password(dir.path()),
            Err(Error::Incomplete)
        ));
    }
}
