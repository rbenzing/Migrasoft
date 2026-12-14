//! Folders into a backup, and a backup back into folders.
//!
//! Backing up never follows links and never downloads online-only files: both
//! are listed as skipped. A file that cannot be opened or read is skipped too,
//! and the backup goes on.
//!
//! Restoring writes each file under a temporary name and renames it into place
//! only after its digest has been checked, so a failed restore never leaves a
//! half-written file under a real name. It refuses to write through a link.

use super::{
    Error, Result,
    record::{BackupReader, BackupWriter, Entry, EntryKind, Item, Skipped, Stored, Totals},
    stream::{Sink, Source},
};
use crate::file_name::valid_component;
use std::{
    collections::HashSet,
    fs::{self, File, FileTimes, Metadata},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const PARTIAL_SUFFIX: &str = ".migrasoft-partial";
/// How many skipped items a restore lists by name. All of them are counted.
const MAX_SKIPPED_LISTED: usize = 2000;

/// How far a backup or restore has got.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Progress {
    pub files: u64,
    pub bytes: u64,
    /// The file being worked on, for display.
    pub current: String,
}

/// What to do when a file to restore already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Existing {
    /// Leave the existing file as it is.
    Keep,
    /// Replace it with the file from the backup.
    Replace,
}

/// What a restore did.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct RestoreReport {
    pub files: u64,
    pub directories: u64,
    pub bytes: u64,
    /// Files left alone because they already existed.
    pub kept: u64,
    /// How many items could not be restored, including those not listed.
    pub skipped: u64,
    pub skipped_listed: Vec<Skipped>,
    /// What the backup itself recorded when it was made.
    pub backup: Totals,
}

#[cfg(windows)]
mod attributes {
    use std::{fs::Metadata, os::windows::fs::MetadataExt};
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    const REPARSE_POINT: u32 = 0x400;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

    pub fn hidden(m: &Metadata) -> bool {
        m.file_attributes() & HIDDEN != 0
    }
    /// Symbolic links, junctions and every other reparse point.
    pub fn link(m: &Metadata) -> bool {
        m.file_attributes() & REPARSE_POINT != 0
    }
    /// A hidden system junction such as "My Documents" or "Application Data", which
    /// Windows keeps in every profile for old programs. It holds no data of its own.
    pub fn compatibility_junction(m: &Metadata) -> bool {
        let all = HIDDEN | SYSTEM | REPARSE_POINT;
        m.file_attributes() & all == all
    }
    /// A cloud file whose data is not on this PC. Reading it would download it.
    pub fn online_only(m: &Metadata) -> bool {
        m.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
    }
}

#[cfg(not(windows))]
mod attributes {
    use std::fs::Metadata;
    pub fn hidden(_: &Metadata) -> bool {
        false
    }
    pub fn link(m: &Metadata) -> bool {
        m.file_type().is_symlink()
    }
    pub fn compatibility_junction(_: &Metadata) -> bool {
        false
    }
    pub fn online_only(_: &Metadata) -> bool {
        false
    }
}

fn nanoseconds(time: io::Result<SystemTime>) -> Option<i64> {
    let since = time.ok()?.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_nanos()).ok()
}

fn system_time(nanoseconds: Option<i64>) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_nanos(u64::try_from(nanoseconds?).ok()?))
}

fn entry(root: u32, path: &[String], kind: EntryKind, m: &Metadata) -> Entry {
    Entry {
        root,
        path: path.to_vec(),
        kind,
        modified: nanoseconds(m.modified()),
        created: nanoseconds(m.created()),
        read_only: m.permissions().readonly(),
        hidden: attributes::hidden(m),
    }
}

/// Adds everything under `base` to the backup, below root number `root`.
///
/// `exclude` is asked about every path (as names below `base`); what it excludes
/// is left out without being listed as skipped. `progress` is called for every
/// file and returns false to cancel.
pub fn add_tree<S: Sink>(
    writer: &mut BackupWriter<S>,
    root: u32,
    base: &Path,
    exclude: &dyn Fn(&[String]) -> bool,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<()> {
    let mut pending = vec![(base.to_owned(), Vec::<String>::new())];
    while let Some((directory, path)) = pending.pop() {
        let children = match read_sorted(&directory) {
            Ok(children) => children,
            Err(e) => {
                skip(writer, root, &path, &e.to_string());
                continue;
            }
        };
        let mut folders = Vec::new();
        for child in children {
            let Some(name) = child
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
            else {
                skip(writer, root, &path, "a name here is not valid text");
                continue;
            };
            let mut child_path = path.clone();
            child_path.push(name);
            if exclude(&child_path) {
                continue;
            }
            match add_one(writer, root, &child, &child_path, progress)? {
                Outcome::Stored | Outcome::LeftOut => {}
                Outcome::Folder => folders.push((child, child_path)),
                Outcome::Skipped(reason) => skip(writer, root, &child_path, &reason),
            }
        }
        // The last one pushed is visited first, so push in reverse name order.
        pending.extend(folders.into_iter().rev());
    }
    Ok(())
}

enum Outcome {
    Stored,
    LeftOut,
    Folder,
    Skipped(String),
}

/// What a path in a folder being backed up is.
enum Kind {
    Folder(Metadata),
    File(Metadata),
    /// Deliberately not carried, and not worth telling the user about.
    LeftOut,
    /// Cannot be carried, for this reason.
    Skipped(String),
}

/// Decides what to do with one path, without reading its contents.
fn classify(path: &Path, names: &[String]) -> Kind {
    let skipped = |reason: &str| Kind::Skipped(reason.to_owned());
    if !names.last().is_some_and(|n| valid_component(n)) {
        return skipped("the name cannot be used on Windows");
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => return skipped(&e.to_string()),
    };
    if attributes::compatibility_junction(&metadata) {
        return Kind::LeftOut;
    }
    if attributes::link(&metadata) {
        return skipped("a link or junction (not followed)");
    }
    if metadata.is_dir() {
        return Kind::Folder(metadata);
    }
    if !metadata.is_file() {
        return skipped("not a file or folder");
    }
    if attributes::online_only(&metadata) {
        return skipped("an online-only file (not downloaded)");
    }
    Kind::File(metadata)
}

/// Adds one file or folder. A folder's contents are left to the caller.
fn add_one<S: Sink>(
    writer: &mut BackupWriter<S>,
    root: u32,
    path: &Path,
    names: &[String],
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<Outcome> {
    let metadata = match classify(path, names) {
        Kind::Folder(metadata) => {
            writer.directory(&entry(root, names, EntryKind::Directory, &metadata))?;
            return Ok(Outcome::Folder);
        }
        Kind::File(metadata) => metadata,
        Kind::LeftOut => return Ok(Outcome::LeftOut),
        Kind::Skipped(reason) => return Ok(Outcome::Skipped(reason)),
    };
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(e) => return Ok(Outcome::Skipped(e.to_string())),
    };
    let stored = writer.file(&entry(root, names, EntryKind::File, &metadata), &mut file)?;
    if let Stored::Unreadable(e) = stored {
        return Ok(Outcome::Skipped(e.to_string()));
    }
    let totals = writer.totals();
    let update = Progress {
        files: totals.files,
        bytes: totals.bytes,
        current: names.join("\\"),
    };
    if !progress(&update) {
        return Err(Error::Cancelled);
    }
    Ok(Outcome::Stored)
}

/// How much a backup of a folder would hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Size {
    pub files: u64,
    pub bytes: u64,
}

/// Counts what [`add_tree`] would carry from `base`, without reading any file.
/// The count is an estimate: files can change before they are backed up, and a
/// file that turns out to be unreadable is counted here but skipped there.
/// `keep_going` is asked for every folder and returns false to cancel.
pub fn measure(
    base: &Path,
    exclude: &dyn Fn(&[String]) -> bool,
    keep_going: &mut dyn FnMut() -> bool,
) -> Result<Size> {
    let mut size = Size::default();
    let mut pending = vec![(base.to_owned(), Vec::<String>::new())];
    while let Some((directory, path)) = pending.pop() {
        if !keep_going() {
            return Err(Error::Cancelled);
        }
        let Ok(children) = read_sorted(&directory) else {
            continue;
        };
        for child in children {
            let Some(name) = child
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            let mut child_path = path.clone();
            child_path.push(name);
            if exclude(&child_path) {
                continue;
            }
            match classify(&child, &child_path) {
                Kind::Folder(_) => pending.push((child, child_path)),
                Kind::File(metadata) => {
                    size.files += 1;
                    size.bytes += metadata.len();
                }
                Kind::LeftOut | Kind::Skipped(_) => {}
            }
        }
    }
    Ok(size)
}

fn read_sorted(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut children = fs::read_dir(directory)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    children.sort();
    Ok(children)
}

fn skip<S: Sink>(writer: &mut BackupWriter<S>, root: u32, path: &[String], reason: &str) {
    writer.skip(Skipped {
        root,
        path: path.join("\\"),
        reason: reason.to_owned(),
    });
}

/// Reads a whole backup and checks every file against its digest, writing nothing.
pub fn verify<S: Source>(reader: &mut BackupReader<S>) -> Result<Totals> {
    loop {
        match reader.next_item()? {
            Item::File(_) => {
                reader.read_file(&mut io::sink())?;
            }
            Item::End(totals) => return Ok(totals),
            Item::Directory(_) | Item::Document { .. } => {}
        }
    }
}

/// Restores a backup.
///
/// `target` gives the folder for each root number, or `None` to leave that root
/// out. `document` receives each named document. `progress` is called for every
/// file and returns false to cancel.
pub fn restore<S: Source>(
    reader: &mut BackupReader<S>,
    target: &dyn Fn(u32) -> Option<PathBuf>,
    existing: Existing,
    document: &mut dyn FnMut(&str, &[u8]),
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<RestoreReport> {
    let mut report = RestoreReport::default();
    let mut folders = Folders::default();
    loop {
        match reader.next_item()? {
            Item::Directory(entry) => {
                let Some(base) = target(entry.root) else {
                    continue;
                };
                match folders.ensure(&base, &entry.path) {
                    Ok(_) => report.directories += 1,
                    Err(e) => skip_restore(&mut report, &entry, &e.to_string()),
                }
            }
            Item::File(entry) => {
                let Some(base) = target(entry.root) else {
                    reader.read_file(&mut io::sink())?;
                    continue;
                };
                restore_file(reader, &mut folders, &base, &entry, existing, &mut report)?;
                let update = Progress {
                    files: report.files,
                    bytes: report.bytes,
                    current: entry.path.join("\\"),
                };
                if !progress(&update) {
                    return Err(Error::Cancelled);
                }
            }
            Item::Document { name, bytes } => document(&name, &bytes),
            Item::End(totals) => {
                report.backup = totals;
                return Ok(report);
            }
        }
    }
}

fn skip_restore(report: &mut RestoreReport, entry: &Entry, reason: &str) {
    report.skipped += 1;
    if report.skipped_listed.len() < MAX_SKIPPED_LISTED {
        report.skipped_listed.push(Skipped {
            root: entry.root,
            path: entry.path.join("\\"),
            reason: reason.to_owned(),
        });
    }
}

fn restore_file<S: Source>(
    reader: &mut BackupReader<S>,
    folders: &mut Folders,
    base: &Path,
    entry: &Entry,
    existing: Existing,
    report: &mut RestoreReport,
) -> Result<()> {
    let (parents, name) = entry.path.split_at(entry.path.len() - 1);
    let prepared = folders.ensure(base, parents).and_then(|folder| {
        let destination = folder.join(&name[0]);
        match fs::symlink_metadata(&destination) {
            Ok(m) if attributes::link(&m) || !m.is_file() => Err(io::Error::other(
                "something that is not a file is in the way",
            )),
            Ok(_) => Ok((destination, true)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok((destination, false)),
            Err(e) => Err(e),
        }
    });
    let (destination, exists) = match prepared {
        Ok(found) => found,
        Err(e) => {
            reader.read_file(&mut io::sink())?;
            skip_restore(report, entry, &e.to_string());
            return Ok(());
        }
    };
    if exists && existing == Existing::Keep {
        reader.read_file(&mut io::sink())?;
        report.kept += 1;
        return Ok(());
    }

    let mut partial = destination.clone().into_os_string();
    partial.push(PARTIAL_SUFFIX);
    let partial = PathBuf::from(partial);
    let written = write_partial(reader, &partial, entry);
    let outcome = match written {
        Ok(Some(bytes)) => {
            put_in_place(&partial, &destination, exists, entry).map(|()| Some(bytes))
        }
        Ok(None) => Ok(None),
        Err(Failure::Backup(e)) => {
            let _ = fs::remove_file(&partial);
            return Err(e);
        }
        Err(Failure::File(e)) => Err(e),
    };
    match outcome {
        Ok(Some(bytes)) => {
            report.files += 1;
            report.bytes += bytes;
        }
        // Abandoned while the backup was made, and counted as skipped then.
        Ok(None) => {
            let _ = fs::remove_file(&partial);
        }
        Err(e) => {
            let _ = fs::remove_file(&partial);
            skip_restore(report, entry, &e.to_string());
        }
    }
    Ok(())
}

enum Failure {
    /// The backup could not be read: the restore stops.
    Backup(Error),
    /// This one file could not be written: the restore goes on.
    File(io::Error),
}

/// Writes the current file to `partial`. `None` means the backup holds only part of it.
fn write_partial<S: Source>(
    reader: &mut BackupReader<S>,
    partial: &Path,
    entry: &Entry,
) -> std::result::Result<Option<u64>, Failure> {
    // A leftover from an earlier, interrupted restore.
    let _ = fs::remove_file(partial);
    let mut file = match File::options().write(true).create_new(true).open(partial) {
        Ok(f) => f,
        Err(e) => {
            reader.read_file(&mut io::sink()).map_err(Failure::Backup)?;
            return Err(Failure::File(e));
        }
    };
    let read = reader.read_file(&mut file).map_err(Failure::Backup)?;
    if let Some(e) = read.write_error {
        return Err(Failure::File(e));
    }
    if !read.whole {
        return Ok(None);
    }
    let mut times = FileTimes::new();
    if let Some(modified) = system_time(entry.modified) {
        times = times.set_modified(modified);
    }
    #[cfg(windows)]
    if let Some(created) = system_time(entry.created) {
        use std::os::windows::fs::FileTimesExt;
        times = times.set_created(created);
    }
    // Not flushed to the drive file by file: that takes minutes for a profile's
    // worth of small files, and an interrupted restore is simply run again.
    file.set_times(times).map_err(Failure::File)?;
    Ok(Some(read.bytes))
}

fn put_in_place(partial: &Path, destination: &Path, exists: bool, entry: &Entry) -> io::Result<()> {
    if exists {
        // A read-only file cannot be replaced on Windows.
        let mut permissions = fs::metadata(destination)?.permissions();
        if permissions.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(destination, permissions)?;
        }
    }
    fs::rename(partial, destination)?;
    if entry.read_only {
        let mut permissions = fs::metadata(destination)?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(destination, permissions)?;
    }
    Ok(())
}

/// Creates destination folders, and remembers the ones already checked.
#[derive(Default)]
struct Folders {
    checked: HashSet<PathBuf>,
}

impl Folders {
    /// Makes sure `base` plus `names` is a real folder, creating what is missing.
    /// Refuses to go through a link, so nothing is written outside `base`.
    fn ensure(&mut self, base: &Path, names: &[String]) -> io::Result<PathBuf> {
        let mut folder = base.to_owned();
        for name in names {
            folder.push(name);
            if self.checked.contains(&folder) {
                continue;
            }
            match fs::symlink_metadata(&folder) {
                Ok(m) if attributes::link(&m) || !m.is_dir() => {
                    return Err(io::Error::other(
                        "something that is not a folder is in the way",
                    ));
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(&folder)?,
                Err(e) => return Err(e),
            }
            self.checked.insert(folder.clone());
        }
        Ok(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{
        record::tests::begin,
        stream::{FolderSink, FolderSource, Protection, StreamSink, StreamSource},
    };

    fn everything(_: &[String]) -> bool {
        false
    }

    fn back_up(source: &Path, exclude: &dyn Fn(&[String]) -> bool) -> (Vec<u8>, Totals) {
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        add_tree(&mut w, 0, source, exclude, &mut |_| true).unwrap();
        let totals = w.finish().unwrap();
        (bytes, totals)
    }

    fn restore_to(bytes: &[u8], destination: &Path, existing: Existing) -> RestoreReport {
        let mut r = BackupReader::open(StreamSource(bytes), None).unwrap();
        let target = |_| Some(destination.to_owned());
        restore(&mut r, &target, existing, &mut |_, _| {}, &mut |_| true).unwrap()
    }

    fn tree(root: &Path) {
        fs::create_dir_all(root.join("Documents/Work/Deep")).unwrap();
        fs::create_dir(root.join("Empty")).unwrap();
        fs::write(root.join("Documents/note.txt"), b"a note").unwrap();
        fs::write(root.join("Documents/Work/plan.md"), vec![b'x'; 300_000]).unwrap();
        fs::write(root.join("Documents/Work/Deep/zero.bin"), b"").unwrap();
        fs::write(root.join("top.txt"), b"top").unwrap();
    }

    #[test]
    fn a_folder_tree_round_trips_with_its_contents_and_times() {
        let (source, destination) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(source.path());
        let old = UNIX_EPOCH + Duration::from_secs(1_500_000_000);
        File::options()
            .write(true)
            .open(source.path().join("top.txt"))
            .unwrap()
            .set_times(FileTimes::new().set_modified(old))
            .unwrap();

        let (bytes, totals) = back_up(source.path(), &everything);
        assert_eq!(
            (totals.files, totals.directories, totals.skipped),
            (4, 4, 0)
        );

        let report = restore_to(&bytes, destination.path(), Existing::Keep);
        assert_eq!(
            (report.files, report.directories, report.skipped),
            (4, 4, 0)
        );
        assert_eq!(report.bytes, 6 + 300_000 + 3);
        assert_eq!(report.backup, totals);
        let d = destination.path();
        assert_eq!(fs::read(d.join("Documents/note.txt")).unwrap(), b"a note");
        assert_eq!(
            fs::read(d.join("Documents/Work/plan.md")).unwrap().len(),
            300_000
        );
        assert_eq!(
            fs::read(d.join("Documents/Work/Deep/zero.bin")).unwrap(),
            b""
        );
        assert!(d.join("Empty").is_dir());
        assert_eq!(
            fs::metadata(d.join("top.txt")).unwrap().modified().unwrap(),
            old
        );
        let leftovers = fs::read_dir(d).unwrap().filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(PARTIAL_SUFFIX)
        });
        assert_eq!(leftovers.count(), 0);
    }

    /// Bytes that do not compress, so that a backup needs more than one part.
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
    fn a_tree_round_trips_through_split_encrypted_parts() {
        let (source, parts, destination) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        const FOLDERS: usize = 2;
        const FILES: usize = 100;
        for folder in 0..FOLDERS {
            let dir = source.path().join(format!("folder-{folder:02}"));
            fs::create_dir(&dir).unwrap();
            for file in 0..FILES {
                let name = dir.join(format!("file-{file:04}.txt"));
                fs::write(name, format!("{folder}/{file}")).unwrap();
            }
        }
        let large = noise(3 * 1024 * 1024);
        fs::write(source.path().join("large.bin"), &large).unwrap();
        let files = (FOLDERS * FILES + 1) as u64;

        // A part size of zero is raised to the smallest that holds one block.
        let mut w = BackupWriter::create(
            FolderSink::new(parts.path(), 0),
            &Protection::Password(b"pw"),
            begin(&["alice"], &[]),
        )
        .unwrap();
        add_tree(&mut w, 0, source.path(), &everything, &mut |_| true).unwrap();
        let totals = w.finish().unwrap();
        assert_eq!(totals.files, files);
        assert!(
            fs::read_dir(parts.path()).unwrap().count() >= 3,
            "expected several parts"
        );

        let mut r = BackupReader::open(FolderSource::new(parts.path()), Some(b"pw")).unwrap();
        assert_eq!(verify(&mut r).unwrap(), totals);

        let mut r = BackupReader::open(FolderSource::new(parts.path()), Some(b"pw")).unwrap();
        let target = |_| Some(destination.path().to_owned());
        let report = restore(&mut r, &target, Existing::Keep, &mut |_, _| {}, &mut |_| {
            true
        })
        .unwrap();
        assert_eq!((report.files, report.skipped), (files, 0));
        assert_eq!(
            fs::read_to_string(destination.path().join("folder-01/file-0099.txt")).unwrap(),
            "1/99"
        );
        assert_eq!(
            fs::read(destination.path().join("large.bin")).unwrap(),
            large
        );
    }

    #[test]
    fn measuring_counts_what_a_backup_then_carries() {
        let source = tempfile::tempdir().unwrap();
        tree(source.path());
        let exclude = |path: &[String]| path == ["Documents", "Work"];
        for exclude in [&everything as &dyn Fn(&[String]) -> bool, &exclude] {
            let measured = measure(source.path(), exclude, &mut || true).unwrap();
            let (_, totals) = back_up(source.path(), exclude);
            assert_eq!(
                (measured.files, measured.bytes),
                (totals.files, totals.bytes)
            );
        }
        let cancelled = measure(source.path(), &everything, &mut || false);
        assert!(matches!(cancelled, Err(Error::Cancelled)));
    }

    #[test]
    fn excluded_paths_are_left_out_without_being_listed_as_skipped() {
        let (source, destination) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(source.path());
        let exclude = |path: &[String]| path == ["Documents", "Work"];
        let (bytes, totals) = back_up(source.path(), &exclude);
        assert_eq!((totals.files, totals.skipped), (2, 0));
        restore_to(&bytes, destination.path(), Existing::Keep);
        assert!(!destination.path().join("Documents/Work").exists());
        assert!(destination.path().join("Documents/note.txt").exists());
    }

    #[test]
    fn an_existing_file_is_kept_or_replaced_as_asked() {
        let (source, destination) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(source.path());
        let (bytes, _) = back_up(source.path(), &everything);
        fs::write(destination.path().join("top.txt"), b"already here").unwrap();

        let report = restore_to(&bytes, destination.path(), Existing::Keep);
        assert_eq!((report.files, report.kept), (3, 1));
        assert_eq!(
            fs::read(destination.path().join("top.txt")).unwrap(),
            b"already here"
        );

        let report = restore_to(&bytes, destination.path(), Existing::Replace);
        assert_eq!((report.files, report.kept), (4, 0));
        assert_eq!(
            fs::read(destination.path().join("top.txt")).unwrap(),
            b"top"
        );
    }

    #[test]
    fn a_read_only_file_keeps_its_flag_and_can_be_replaced() {
        let (source, destination) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = source.path().join("locked.txt");
        fs::write(&file, b"v1").unwrap();
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions).unwrap();

        let (bytes, _) = back_up(source.path(), &everything);
        restore_to(&bytes, destination.path(), Existing::Keep);
        let restored = destination.path().join("locked.txt");
        assert!(fs::metadata(&restored).unwrap().permissions().readonly());

        let report = restore_to(&bytes, destination.path(), Existing::Replace);
        assert_eq!((report.files, report.skipped), (1, 0));
        assert!(fs::metadata(&restored).unwrap().permissions().readonly());

        // Let the temporary folders be deleted.
        for path in [&file, &restored] {
            let mut permissions = fs::metadata(path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions).unwrap();
        }
    }

    #[test]
    fn a_root_left_out_of_a_restore_writes_nothing() {
        let (source, destination) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(source.path());
        let (bytes, totals) = back_up(source.path(), &everything);
        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        let report = restore(
            &mut r,
            &|_| None,
            Existing::Keep,
            &mut |_, _| {},
            &mut |_| true,
        )
        .unwrap();
        assert_eq!((report.files, report.directories), (0, 0));
        assert_eq!(report.backup, totals);
        assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
    }

    #[test]
    fn something_in_the_way_skips_that_file_and_the_restore_goes_on() {
        let (source, destination) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(source.path());
        let (bytes, _) = back_up(source.path(), &everything);
        // A file where the backup has a folder, and a folder where it has a file.
        fs::write(destination.path().join("Documents"), b"not a folder").unwrap();
        fs::create_dir(destination.path().join("top.txt")).unwrap();

        let report = restore_to(&bytes, destination.path(), Existing::Replace);
        assert_eq!(report.files, 0);
        assert!(report.skipped >= 4, "{report:?}");
        assert_eq!(
            fs::read(destination.path().join("Documents")).unwrap(),
            b"not a folder"
        );
        assert!(destination.path().join("top.txt").is_dir());
    }

    #[test]
    fn cancelling_stops_a_backup_and_a_restore() {
        let (source, destination) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        tree(source.path());
        let mut w = BackupWriter::create(
            StreamSink(Vec::new()),
            &Protection::None,
            begin(&["alice"], &[]),
        )
        .unwrap();
        let cancelled = add_tree(&mut w, 0, source.path(), &everything, &mut |_| false);
        assert!(matches!(cancelled, Err(Error::Cancelled)));

        let (bytes, _) = back_up(source.path(), &everything);
        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        let target = |_| Some(destination.path().to_owned());
        let cancelled = restore(&mut r, &target, Existing::Keep, &mut |_, _| {}, &mut |_| {
            false
        });
        assert!(matches!(cancelled, Err(Error::Cancelled)));
    }

    #[test]
    fn documents_are_handed_to_the_caller_on_restore() {
        let mut bytes = Vec::new();
        let mut w = BackupWriter::create(
            StreamSink(&mut bytes),
            &Protection::None,
            begin(&[], &["settings", "applications"]),
        )
        .unwrap();
        w.document("applications", b"[1]").unwrap();
        w.document("settings", b"{}").unwrap();
        w.finish().unwrap();

        let mut seen = Vec::new();
        let mut r = BackupReader::open(StreamSource(&bytes[..]), None).unwrap();
        let mut collect = |name: &str, data: &[u8]| seen.push((name.to_owned(), data.to_vec()));
        restore(&mut r, &|_| None, Existing::Keep, &mut collect, &mut |_| {
            true
        })
        .unwrap();
        assert_eq!(
            seen,
            [
                ("applications".to_owned(), b"[1]".to_vec()),
                ("settings".to_owned(), b"{}".to_vec())
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn links_are_listed_as_skipped_and_never_followed_or_written_through() {
        use std::os::unix::fs::symlink;
        let (source, outside, destination) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        fs::write(outside.path().join("secret.txt"), b"outside").unwrap();
        fs::create_dir(source.path().join("Real")).unwrap();
        fs::write(source.path().join("Real/a.txt"), b"a").unwrap();
        symlink(outside.path(), source.path().join("LinkedFolder")).unwrap();
        symlink(
            outside.path().join("secret.txt"),
            source.path().join("linked.txt"),
        )
        .unwrap();

        let (bytes, totals) = back_up(source.path(), &everything);
        assert_eq!((totals.files, totals.skipped), (1, 2));
        assert!(
            totals
                .skipped_listed
                .iter()
                .all(|s| s.reason.contains("link"))
        );

        // On restore, a link where the backup has a folder must not be written through.
        symlink(outside.path(), destination.path().join("Real")).unwrap();
        let report = restore_to(&bytes, destination.path(), Existing::Replace);
        assert_eq!((report.files, report.skipped), (0, 2));
        assert!(!outside.path().join("a.txt").exists());
    }
}
