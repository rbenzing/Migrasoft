//! Directories, files and named documents as records inside the block stream.
//!
//! A backup is: one `Begin`, then any number of directories, files and
//! documents, then one `End`. Each record is a kind byte, a 4-byte big-endian
//! length and that many bytes. A file is its entry, its data in chunks and a
//! closing record that carries the size and BLAKE3 digest of what was stored.
//!
//! Files are stored as they are read, so the size is only known at the end,
//! and a file that stops being readable part-way is closed with an abort
//! record instead of failing the whole backup.

use super::{
    Error, Result,
    stream::{BlockReader, BlockWriter, Protection, Sink, Source, Unlock},
    tree::Size,
};
use crate::file_name::valid_component;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeSet,
    io::{self, Read, Write},
};

const BEGIN: u8 = 1;
const DIRECTORY: u8 = 2;
const FILE: u8 = 3;
const DATA: u8 = 4;
const FILE_END: u8 = 5;
const FILE_ABORT: u8 = 6;
const DOCUMENT: u8 = 7;
const END: u8 = 8;

const MAX_JSON: usize = 1024 * 1024;
/// A document is held in memory, so it is bounded. Files have no size limit.
pub const MAX_DOCUMENT: usize = 16 * 1024 * 1024;
const DATA_CHUNK: usize = 256 * 1024;
const FILE_END_LEN: usize = 8 + 32;
const MAX_ROOTS: usize = 256;
const MAX_DOCUMENTS: usize = 64;
/// Deepest path a backup holds. NTFS paths are at most 32,767 characters.
const MAX_DEPTH: usize = 512;
/// How many skipped items are listed by name. All of them are counted.
pub const MAX_SKIPPED_LISTED: usize = 2000;
/// How much text the list of skipped items may hold, so that the record at the
/// end of a backup always fits however long the paths are.
const MAX_SKIPPED_TEXT: usize = 512 * 1024;
/// The longest reason kept for one skipped item.
const MAX_REASON: usize = 300;

/// What a top-level folder in the backup is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RootKind {
    /// A Windows user profile.
    Profile,
    /// Any other folder the user chose.
    Folder,
}

/// A top-level folder in the backup, such as one user profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Root {
    /// Short name used inside the backup. A valid file name.
    pub id: String,
    pub kind: RootKind,
    /// What the user sees, such as the account name.
    pub label: String,
    /// Where the folder was on the PC it came from.
    pub origin: String,
}

/// What a backup says about itself before any data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Begin {
    /// Seconds since 1970-01-01 UTC.
    pub created: u64,
    /// Name of the PC the backup was made on.
    pub computer: String,
    pub roots: Vec<Root>,
    /// Names of the documents this backup will hold.
    pub documents: Vec<String>,
    /// How much the backup was expected to hold when it started, for showing
    /// progress. The real totals are at the end of the backup.
    pub expected: Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Directory,
    File,
}

/// One directory or file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Index into [`Begin::roots`].
    pub root: u32,
    /// Path below the root, one name per element.
    pub path: Vec<String>,
    pub kind: EntryKind,
    /// Nanoseconds since 1970-01-01 UTC.
    pub modified: Option<i64>,
    /// Nanoseconds since 1970-01-01 UTC.
    pub created: Option<i64>,
    pub read_only: bool,
    pub hidden: bool,
    /// Marked as a system file, as `desktop.ini` is.
    #[serde(default)]
    pub system: bool,
}

/// Something the backup could not carry, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skipped {
    pub root: u32,
    pub path: String,
    pub reason: String,
}

/// What a finished backup holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Totals {
    pub files: u64,
    pub directories: u64,
    pub bytes: u64,
    /// How many items were skipped, including those not listed.
    pub skipped: u64,
    /// The first [`MAX_SKIPPED_LISTED`] skipped items.
    pub skipped_listed: Vec<Skipped>,
}

/// What became of a file handed to [`BackupWriter::file`].
#[derive(Debug)]
pub enum Stored {
    /// The whole file is in the backup; this many bytes.
    Whole(u64),
    /// Reading the file failed, so it is not in the backup. The backup continues.
    Unreadable(io::Error),
}

/// True if every name is a valid file name and no two differ only by case.
fn unique_names<'a>(mut names: impl Iterator<Item = &'a String>) -> bool {
    let mut seen = BTreeSet::new();
    names.all(|n| valid_component(n) && seen.insert(n.to_lowercase()))
}

fn valid_begin(begin: &Begin) -> bool {
    begin.computer.len() <= 256
        && begin.roots.len() <= MAX_ROOTS
        && begin.documents.len() <= MAX_DOCUMENTS
        && unique_names(begin.roots.iter().map(|r| &r.id))
        && begin
            .roots
            .iter()
            .all(|r| r.label.len() <= 1024 && r.origin.len() <= 2048)
        && unique_names(begin.documents.iter())
}

fn valid_entry(begin: &Begin, entry: &Entry) -> bool {
    (entry.root as usize) < begin.roots.len()
        && !entry.path.is_empty()
        && entry.path.len() <= MAX_DEPTH
        && entry.path.iter().all(|c| valid_component(c))
}

fn to_json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(|e| Error::Io(io::Error::other(e)))?;
    if bytes.len() > MAX_JSON {
        return Err(Error::Invalid("a record is too large"));
    }
    Ok(bytes)
}

fn from_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|_| Error::Damaged("a record cannot be read"))
}

/// Writes one backup.
pub struct BackupWriter<S: Sink> {
    out: BlockWriter<S>,
    begin: Begin,
    totals: Totals,
    /// Bytes of text in `totals.skipped_listed`.
    skipped_text: usize,
    documents: BTreeSet<String>,
}

impl<S: Sink> BackupWriter<S> {
    pub fn create(sink: S, protection: &Protection, begin: Begin) -> Result<Self> {
        if !valid_begin(&begin) {
            return Err(Error::Invalid("the backup description is not valid"));
        }
        let mut out = BlockWriter::create(sink, protection)?;
        record(&mut out, BEGIN, &to_json(&begin)?)?;
        Ok(Self {
            out,
            begin,
            totals: Totals::default(),
            skipped_text: 0,
            documents: BTreeSet::new(),
        })
    }

    fn entry(&mut self, entry: &Entry, kind: EntryKind, tag: u8) -> Result<()> {
        if entry.kind != kind || !valid_entry(&self.begin, entry) {
            return Err(Error::Invalid("the entry is not valid"));
        }
        record(&mut self.out, tag, &to_json(entry)?)
    }

    pub fn directory(&mut self, entry: &Entry) -> Result<()> {
        self.entry(entry, EntryKind::Directory, DIRECTORY)?;
        self.totals.directories += 1;
        Ok(())
    }

    /// Stores a file from `data`. A failure to read `data` skips this file only;
    /// a failure to write the backup is an error.
    pub fn file(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<Stored> {
        self.file_with(entry, data, &mut |_| true)
    }

    /// As [`Self::file`], telling `each_piece` how much of the file has been
    /// stored so far. It returns false to cancel the backup.
    pub fn file_with(
        &mut self,
        entry: &Entry,
        data: &mut dyn Read,
        each_piece: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Stored> {
        self.entry(entry, EntryKind::File, FILE)?;
        let mut digest = blake3::Hasher::new();
        let mut size = 0u64;
        let mut chunk = vec![0u8; DATA_CHUNK];
        loop {
            match data.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    digest.update(&chunk[..n]);
                    size += n as u64;
                    record(&mut self.out, DATA, &chunk[..n])?;
                    if !each_piece(size) {
                        return Err(Error::Cancelled);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    record(&mut self.out, FILE_ABORT, &[])?;
                    return Ok(Stored::Unreadable(e));
                }
            }
        }
        let mut end = [0u8; FILE_END_LEN];
        end[..8].copy_from_slice(&size.to_be_bytes());
        end[8..].copy_from_slice(digest.finalize().as_bytes());
        record(&mut self.out, FILE_END, &end)?;
        self.totals.files += 1;
        self.totals.bytes += size;
        Ok(Stored::Whole(size))
    }

    /// Stores a small named document, such as the list of applications.
    pub fn document(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        if !self.begin.documents.iter().any(|d| d == name) || !self.documents.insert(name.into()) {
            return Err(Error::Invalid(
                "the document was not announced, or was written twice",
            ));
        }
        if bytes.len() > MAX_DOCUMENT {
            return Err(Error::Invalid("a document is too large"));
        }
        let mut payload = Vec::with_capacity(2 + name.len() + bytes.len());
        payload.extend_from_slice(&(name.len() as u16).to_be_bytes());
        payload.extend_from_slice(name.as_bytes());
        payload.extend_from_slice(bytes);
        record(&mut self.out, DOCUMENT, &payload)
    }

    /// Records something that could not be carried.
    pub fn skip(&mut self, mut skipped: Skipped) {
        self.totals.skipped += 1;
        if let Some((cut, _)) = skipped.reason.char_indices().nth(MAX_REASON) {
            skipped.reason.truncate(cut);
        }
        let text = skipped.path.len() + skipped.reason.len();
        if self.totals.skipped_listed.len() < MAX_SKIPPED_LISTED
            && self.skipped_text + text <= MAX_SKIPPED_TEXT
        {
            self.skipped_text += text;
            self.totals.skipped_listed.push(skipped);
        }
    }

    pub fn totals(&self) -> &Totals {
        &self.totals
    }

    /// Closes the backup. Until this returns, the backup is incomplete.
    pub fn finish(mut self) -> Result<Totals> {
        if self.documents.len() != self.begin.documents.len() {
            return Err(Error::Invalid("an announced document was not written"));
        }
        record(&mut self.out, END, &to_json(&self.totals)?)?;
        self.out.finish()?;
        Ok(self.totals)
    }
}

fn record<S: Sink>(out: &mut BlockWriter<S>, kind: u8, payload: &[u8]) -> Result<()> {
    let mut head = [0u8; 5];
    head[0] = kind;
    head[1..].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    out.write_all(&head)?;
    out.write_all(payload)
}

/// The next thing in a backup.
#[derive(Debug)]
pub enum Item {
    Directory(Entry),
    /// A file's entry. Call [`BackupReader::read_file`] before asking for the next item.
    File(Entry),
    Document {
        name: String,
        bytes: Vec<u8>,
    },
    /// The backup ended as it should. Nothing follows.
    End(Totals),
}

/// What [`BackupReader::read_file`] found.
#[derive(Debug)]
pub struct FileRead {
    /// False if the file was abandoned while the backup was made.
    pub whole: bool,
    pub bytes: u64,
    /// The first failure to write the file's data out. The backup was still read on.
    pub write_error: Option<io::Error>,
}

/// Reads one backup, in order.
pub struct BackupReader<S: Source> {
    input: BlockReader<S>,
    begin: Begin,
    in_file: bool,
    ended: bool,
    seen: Totals,
    documents: BTreeSet<String>,
}

impl<S: Source> BackupReader<S> {
    pub fn open(source: S, password: Option<&[u8]>) -> Result<Self> {
        Self::open_with(source, &Unlock::Password(password))
    }

    /// Opens a backup that is being sent from another PC, with the key the two
    /// agreed on.
    pub fn open_transfer(source: S, key: &[u8; 32]) -> Result<Self> {
        Self::open_with(source, &Unlock::Key(key))
    }

    fn open_with(source: S, unlock: &Unlock) -> Result<Self> {
        let mut input = BlockReader::open(source, unlock)?;
        let (kind, payload) = next_record(&mut input, MAX_JSON)?;
        if kind != BEGIN {
            return Err(Error::Damaged(
                "the backup does not start with its description",
            ));
        }
        let begin: Begin = from_json(&payload)?;
        if !valid_begin(&begin) {
            return Err(Error::Damaged("the backup description is not valid"));
        }
        Ok(Self {
            input,
            begin,
            in_file: false,
            ended: false,
            seen: Totals::default(),
            documents: BTreeSet::new(),
        })
    }

    pub fn begin(&self) -> &Begin {
        &self.begin
    }

    fn entry(&self, payload: &[u8], kind: EntryKind) -> Result<Entry> {
        let entry: Entry = from_json(payload)?;
        if entry.kind != kind || !valid_entry(&self.begin, &entry) {
            return Err(Error::Damaged("an entry is not valid"));
        }
        Ok(entry)
    }

    /// The next item. After [`Item::End`] there are no more.
    pub fn next_item(&mut self) -> Result<Item> {
        if self.in_file || self.ended {
            return Err(Error::Invalid("read the file, or stop after the end"));
        }
        let (kind, payload) = next_record(&mut self.input, MAX_DOCUMENT + 2 + 1024)?;
        match kind {
            DIRECTORY => {
                let entry = self.entry(&payload, EntryKind::Directory)?;
                self.seen.directories += 1;
                Ok(Item::Directory(entry))
            }
            FILE => {
                let entry = self.entry(&payload, EntryKind::File)?;
                self.in_file = true;
                Ok(Item::File(entry))
            }
            DOCUMENT => {
                let damaged = || Error::Damaged("a document cannot be read");
                let length = payload.get(..2).ok_or_else(damaged)?;
                let length = u16::from_be_bytes([length[0], length[1]]) as usize;
                let name = payload.get(2..2 + length).ok_or_else(damaged)?;
                let name = std::str::from_utf8(name).map_err(|_| damaged())?.to_owned();
                if !self.begin.documents.contains(&name) || !self.documents.insert(name.clone()) {
                    return Err(damaged());
                }
                Ok(Item::Document {
                    name,
                    bytes: payload[2 + length..].to_vec(),
                })
            }
            END => {
                let totals: Totals = from_json(&payload)?;
                if totals.files != self.seen.files
                    || totals.directories != self.seen.directories
                    || totals.bytes != self.seen.bytes
                    || self.documents.len() != self.begin.documents.len()
                    || !self.input.at_end()?
                {
                    return Err(Error::Damaged(
                        "the contents do not match the backup's own count",
                    ));
                }
                self.ended = true;
                Ok(Item::End(totals))
            }
            _ => Err(Error::Damaged("an unknown record")),
        }
    }

    /// Copies the current file's data to `out` and checks it against its digest.
    /// A failure to write to `out` is reported in the result, and the rest of the
    /// file is still read so that the backup can be read on.
    pub fn read_file(&mut self, out: &mut dyn Write) -> Result<FileRead> {
        self.read_file_with(out, &mut |_| true)
    }

    /// As [`Self::read_file`], telling `each_piece` how much of the file has
    /// been read so far. It returns false to cancel.
    pub fn read_file_with(
        &mut self,
        out: &mut dyn Write,
        each_piece: &mut dyn FnMut(u64) -> bool,
    ) -> Result<FileRead> {
        if !self.in_file {
            return Err(Error::Invalid("there is no file to read"));
        }
        let mut digest = blake3::Hasher::new();
        let mut bytes = 0u64;
        let mut write_error = None;
        loop {
            let (kind, payload) = next_record(&mut self.input, DATA_CHUNK)?;
            match kind {
                DATA => {
                    digest.update(&payload);
                    bytes += payload.len() as u64;
                    if write_error.is_none()
                        && let Err(e) = out.write_all(&payload)
                    {
                        write_error = Some(e);
                    }
                    if !each_piece(bytes) {
                        return Err(Error::Cancelled);
                    }
                }
                FILE_ABORT => {
                    self.in_file = false;
                    return Ok(FileRead {
                        whole: false,
                        bytes,
                        write_error,
                    });
                }
                FILE_END => {
                    if payload.len() != FILE_END_LEN
                        || payload[..8] != bytes.to_be_bytes()
                        || payload[8..] != *digest.finalize().as_bytes()
                    {
                        return Err(Error::Damaged("a file does not match its digest"));
                    }
                    self.in_file = false;
                    self.seen.files += 1;
                    self.seen.bytes += bytes;
                    return Ok(FileRead {
                        whole: true,
                        bytes,
                        write_error,
                    });
                }
                _ => return Err(Error::Damaged("a file is interrupted by another record")),
            }
        }
    }
}

fn next_record<S: Source>(input: &mut BlockReader<S>, limit: usize) -> Result<(u8, Vec<u8>)> {
    let mut head = [0u8; 5];
    input.read_exact(&mut head)?;
    let length = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if length > limit {
        return Err(Error::Damaged("a record is too large"));
    }
    let mut payload = vec![0u8; length];
    input.read_exact(&mut payload)?;
    Ok((head[0], payload))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::backup::stream::{StreamSink, StreamSource};

    pub(in crate::backup) fn begin(roots: &[&str], documents: &[&str]) -> Begin {
        Begin {
            created: 1_800_000_000,
            computer: "OLD-PC".into(),
            roots: roots
                .iter()
                .map(|id| Root {
                    id: (*id).into(),
                    kind: RootKind::Profile,
                    label: format!("{id} label"),
                    origin: format!("C:\\Users\\{id}"),
                })
                .collect(),
            documents: documents.iter().map(|d| (*d).into()).collect(),
            expected: Size::default(),
        }
    }

    pub(in crate::backup) fn entry(root: u32, path: &[&str], kind: EntryKind) -> Entry {
        Entry {
            root,
            path: path.iter().map(|p| (*p).into()).collect(),
            kind,
            modified: Some(1_700_000_000_123_456_700),
            created: None,
            read_only: false,
            hidden: false,
            system: false,
        }
    }

    fn sample() -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &["apps"]),
        )
        .unwrap();
        w.directory(&entry(0, &["Documents"], EntryKind::Directory))
            .unwrap();
        let stored = w
            .file(
                &entry(0, &["Documents", "a.txt"], EntryKind::File),
                &mut &b"hello"[..],
            )
            .unwrap();
        assert!(matches!(stored, Stored::Whole(5)));
        w.file(&entry(0, &["empty.bin"], EntryKind::File), &mut io::empty())
            .unwrap();
        w.document("apps", b"[]").unwrap();
        let totals = w.finish().unwrap();
        assert_eq!((totals.files, totals.directories, totals.bytes), (2, 1, 5));
        bytes
    }

    #[test]
    fn a_backup_reads_back_in_the_order_it_was_written() {
        let bytes = sample();
        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        assert_eq!(r.begin(), &begin(&["alice"], &["apps"]));
        assert!(matches!(r.next_item().unwrap(), Item::Directory(e) if e.path == ["Documents"]));
        assert!(
            matches!(r.next_item().unwrap(), Item::File(e) if e.path == ["Documents", "a.txt"])
        );
        let mut data = Vec::new();
        let read = r.read_file(&mut data).unwrap();
        assert!(read.whole && read.bytes == 5 && read.write_error.is_none());
        assert_eq!(data, b"hello");
        assert!(matches!(r.next_item().unwrap(), Item::File(_)));
        assert!(r.read_file(&mut io::sink()).unwrap().whole);
        assert!(
            matches!(r.next_item().unwrap(), Item::Document { name, bytes } if name == "apps" && bytes == b"[]")
        );
        assert!(matches!(r.next_item().unwrap(), Item::End(t) if t.files == 2));
        assert!(matches!(r.next_item(), Err(Error::Invalid(_))));
    }

    /// The engine this replaces refused more than 20,000 files in one backup.
    #[test]
    fn a_backup_holds_far_more_files_than_the_old_limit_of_twenty_thousand() {
        const FILES: u64 = 60_000;
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        for file in 0..FILES {
            let folder = format!("folder-{:03}", file / 500);
            let name = format!("file-{file}.txt");
            let e = entry(0, &[&folder, &name], EntryKind::File);
            w.file(&e, &mut name.as_bytes()).unwrap();
        }
        let totals = w.finish().unwrap();
        assert_eq!(totals.files, FILES);

        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        let mut last = String::new();
        loop {
            match r.next_item().unwrap() {
                Item::File(e) => {
                    let mut data = Vec::new();
                    assert!(r.read_file(&mut data).unwrap().whole);
                    assert_eq!(data, e.path[1].as_bytes());
                    last = e.path.join("/");
                }
                Item::End(read) => {
                    assert_eq!(read, totals);
                    break;
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(last, "folder-119/file-59999.txt");
    }

    #[test]
    fn a_file_must_be_read_before_the_next_item() {
        let bytes = sample();
        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        r.next_item().unwrap();
        r.next_item().unwrap();
        assert!(matches!(r.next_item(), Err(Error::Invalid(_))));
    }

    #[test]
    fn a_backup_that_was_never_finished_is_incomplete() {
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        w.file(&entry(0, &["a.txt"], EntryKind::File), &mut &b"hello"[..])
            .unwrap();
        drop(w);
        // Nothing reaches the sink until a block fills or the backup finishes.
        assert!(matches!(
            BackupReader::open(StreamSource(&bytes[..]), None),
            Err(Error::Incomplete)
        ));
    }

    struct FailsAfter(usize);
    impl Read for FailsAfter {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            if self.0 == 0 {
                return Err(io::Error::other("the file was locked"));
            }
            let n = self.0.min(into.len());
            self.0 -= n;
            Ok(n)
        }
    }

    #[test]
    fn a_file_that_stops_being_readable_is_skipped_and_the_backup_continues() {
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        let stored = w
            .file(
                &entry(0, &["locked.db"], EntryKind::File),
                &mut FailsAfter(1000),
            )
            .unwrap();
        assert!(matches!(stored, Stored::Unreadable(_)));
        w.skip(Skipped {
            root: 0,
            path: "locked.db".into(),
            reason: "the file was locked".into(),
        });
        w.file(&entry(0, &["ok.txt"], EntryKind::File), &mut &b"fine"[..])
            .unwrap();
        let totals = w.finish().unwrap();
        assert_eq!((totals.files, totals.skipped), (1, 1));

        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        assert!(matches!(r.next_item().unwrap(), Item::File(_)));
        let read = r.read_file(&mut io::sink()).unwrap();
        assert!(!read.whole && read.bytes == 1000);
        assert!(matches!(r.next_item().unwrap(), Item::File(_)));
        assert!(r.read_file(&mut io::sink()).unwrap().whole);
        assert!(matches!(r.next_item().unwrap(), Item::End(t) if t.skipped_listed.len() == 1));
    }

    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_failed_write_of_one_file_does_not_stop_the_read() {
        let bytes = sample();
        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        r.next_item().unwrap();
        r.next_item().unwrap();
        let read = r.read_file(&mut Full).unwrap();
        assert!(read.whole && read.write_error.is_some());
        assert!(matches!(r.next_item().unwrap(), Item::File(_)));
    }

    #[test]
    fn unsafe_and_unknown_paths_are_refused_when_writing() {
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &["apps"]),
        )
        .unwrap();
        for path in [
            &[".."][..],
            &["a", ".."],
            &["a/b"],
            &["a\\b"],
            &["C:"],
            &["nul"],
            &[],
        ] {
            let e = entry(0, path, EntryKind::File);
            assert!(
                matches!(w.file(&e, &mut io::empty()), Err(Error::Invalid(_))),
                "{path:?}"
            );
        }
        let other_root = entry(1, &["a"], EntryKind::File);
        assert!(matches!(
            w.file(&other_root, &mut io::empty()),
            Err(Error::Invalid(_))
        ));
        let wrong_kind = entry(0, &["a"], EntryKind::Directory);
        assert!(matches!(
            w.file(&wrong_kind, &mut io::empty()),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(w.document("other", b""), Err(Error::Invalid(_))));
        w.document("apps", b"").unwrap();
        assert!(matches!(w.document("apps", b""), Err(Error::Invalid(_))));
    }

    #[test]
    fn a_backup_missing_an_announced_document_cannot_be_finished() {
        let mut bytes = Vec::new();
        let w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&[], &["apps"]),
        )
        .unwrap();
        assert!(matches!(w.finish(), Err(Error::Invalid(_))));
    }

    #[test]
    fn duplicate_or_unsafe_root_names_are_refused() {
        for roots in [&["a", "A"][..], &[".."], &["a/b"]] {
            let result =
                BackupWriter::create(StreamSink(Vec::new()), &Protection::None, begin(roots, &[]));
            assert!(matches!(result, Err(Error::Invalid(_))), "{roots:?}");
        }
    }

    /// Writes raw records, to build backups that the writer itself would refuse.
    fn forged(records: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut out = BlockWriter::create(StreamSink(&mut bytes), &Protection::None).unwrap();
        for (kind, payload) in records {
            record(&mut out, *kind, payload).unwrap();
        }
        out.finish().unwrap();
        bytes
    }

    fn read_to_end(bytes: &[u8]) -> Result<()> {
        let mut r = BackupReader::open(StreamSource(bytes), None)?;
        loop {
            match r.next_item()? {
                Item::File(_) => {
                    r.read_file(&mut io::sink())?;
                }
                Item::End(_) => return Ok(()),
                _ => {}
            }
        }
    }

    #[test]
    fn a_forged_backup_cannot_name_paths_outside_its_roots() {
        let start = (BEGIN, to_json(&begin(&["alice"], &[])).unwrap());
        for path in [
            &[".."][..],
            &["..", "..", "Windows"],
            &["a", "..", ".."],
            &["C:"],
            &["a\\..\\b"],
        ] {
            let mut e = entry(0, &["placeholder"], EntryKind::File);
            e.path = path.iter().map(|p| (*p).into()).collect();
            let bytes = forged(&[start.clone(), (FILE, serde_json::to_vec(&e).unwrap())]);
            assert!(
                matches!(read_to_end(&bytes), Err(Error::Damaged(_))),
                "{path:?}"
            );
        }
        let mut other_root = entry(0, &["a"], EntryKind::File);
        other_root.root = 7;
        let bytes = forged(&[start, (FILE, serde_json::to_vec(&other_root).unwrap())]);
        assert!(matches!(read_to_end(&bytes), Err(Error::Damaged(_))));
    }

    #[test]
    fn a_forged_backup_is_caught_by_its_own_counts_and_digests() {
        let start = (BEGIN, to_json(&begin(&["alice"], &[])).unwrap());
        let file = (FILE, to_json(&entry(0, &["a"], EntryKind::File)).unwrap());
        let data = (DATA, b"hello".to_vec());
        let mut good_end = vec![0u8; FILE_END_LEN];
        good_end[..8].copy_from_slice(&5u64.to_be_bytes());
        good_end[8..].copy_from_slice(blake3::hash(b"hello").as_bytes());
        let totals = |files: u64| {
            let t = Totals {
                files,
                bytes: 5 * files.min(1),
                ..Totals::default()
            };
            (END, to_json(&t).unwrap())
        };

        let honest = forged(&[
            start.clone(),
            file.clone(),
            data.clone(),
            (FILE_END, good_end.clone()),
            totals(1),
        ]);
        read_to_end(&honest).unwrap();

        let mut bad_end = good_end.clone();
        bad_end[20] ^= 1;
        let cases = [
            (
                "wrong digest",
                vec![
                    start.clone(),
                    file.clone(),
                    data.clone(),
                    (FILE_END, bad_end),
                    totals(1),
                ],
            ),
            (
                "wrong count",
                vec![
                    start.clone(),
                    file.clone(),
                    data.clone(),
                    (FILE_END, good_end.clone()),
                    totals(2),
                ],
            ),
            (
                "record inside a file",
                vec![start.clone(), file.clone(), file.clone()],
            ),
            ("unknown record", vec![start.clone(), (99, vec![])]),
            ("two descriptions", vec![start.clone(), start.clone()]),
            (
                "data after the end",
                vec![start.clone(), totals(0), file.clone()],
            ),
            ("no description", vec![file.clone()]),
        ];
        for (name, records) in cases {
            assert!(
                matches!(read_to_end(&forged(&records)), Err(Error::Damaged(_))),
                "{name}"
            );
        }
    }

    #[test]
    fn the_list_of_skipped_items_always_fits_however_long_the_paths() {
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        // Each of these alone is fine; 3,000 of them were more than the last record may hold.
        let deep = "深い場所\\".repeat(120);
        for n in 0..3_000 {
            w.skip(Skipped {
                root: 0,
                path: format!("{deep}{n}"),
                reason: "x".repeat(5_000),
            });
        }
        let totals = w.finish().unwrap();
        assert_eq!(totals.skipped, 3_000);
        assert!(!totals.skipped_listed.is_empty() && totals.skipped_listed.len() < 2_000);
        assert!(
            totals
                .skipped_listed
                .iter()
                .all(|s| s.reason.len() == MAX_REASON)
        );
        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        assert!(matches!(r.next_item().unwrap(), Item::End(read) if read == totals));
    }

    #[test]
    fn a_large_file_reports_each_piece_and_can_be_cancelled_part_way() {
        let data = vec![7u8; DATA_CHUNK * 3 + 10];
        let e = entry(0, &["big.bin"], EntryKind::File);
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        let mut seen = Vec::new();
        w.file_with(&e, &mut &data[..], &mut |so_far| {
            seen.push(so_far);
            true
        })
        .unwrap();
        assert_eq!(seen.len(), 4);
        assert_eq!(seen.last(), Some(&(data.len() as u64)));
        w.finish().unwrap();

        let mut cancelled = BackupWriter::create(
            StreamSink(Vec::new()),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        assert!(matches!(
            cancelled.file_with(&e, &mut &data[..], &mut |so_far| so_far < DATA_CHUNK as u64),
            Err(Error::Cancelled)
        ));

        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        assert!(matches!(r.next_item().unwrap(), Item::File(_)));
        let mut pieces = 0;
        let stopped = r.read_file_with(&mut io::sink(), &mut |_| {
            pieces += 1;
            pieces < 2
        });
        assert!(matches!(stopped, Err(Error::Cancelled)));
    }

    #[test]
    fn an_entry_written_before_the_system_mark_existed_still_reads() {
        let old = r#"{"root":0,"path":["a.txt"],"kind":"file","modified":null,"created":null,"read_only":false,"hidden":true}"#;
        let entry: Entry = serde_json::from_str(old).unwrap();
        assert!(entry.hidden && !entry.system);
    }
}
