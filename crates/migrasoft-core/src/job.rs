//! One backup job: what the user chose, written as one backup.
//!
//! A backup on a drive is a folder of part files. It is written under a
//! temporary name and given its real name only when it is complete, so a
//! folder with a backup's name always holds a whole backup.

use crate::{
    applications,
    backup::{
        self, BackupReader, BackupWriter, Begin, Error, FolderSink, FolderSource, Item, PART_BYTES,
        Progress, Protection, Result, Root, RootKind, Sink, Size, Totals, add_tree, is_part_name,
        measure,
    },
    file_name::valid_component,
    profiles,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const PARTIAL_SUFFIX: &str = ".partial";

/// A folder to carry: a user profile, or any other folder.
#[derive(Debug, Clone)]
pub struct Source {
    pub kind: RootKind,
    /// What the user sees, such as the account name.
    pub label: String,
    pub path: PathBuf,
    /// For a profile: the application data folders to carry, as paths below the
    /// profile that start with `AppData`. Empty for any other folder.
    pub app_data: Vec<Vec<String>>,
    /// Where to read the folder from, when that is not `path`: the same folder
    /// inside a snapshot, where files that are in use can be read.
    pub read_from: Option<PathBuf>,
}

impl Source {
    /// The folder the files are read from.
    fn reading(&self) -> &Path {
        self.read_from.as_deref().unwrap_or(&self.path)
    }
}

/// A small named item carried beside the files, such as the application list.
#[derive(Debug, Clone)]
pub struct Document {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Everything one backup will hold.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Name of this PC.
    pub computer: String,
    /// Seconds since 1970-01-01 UTC.
    pub created: u64,
    pub sources: Vec<Source>,
    pub documents: Vec<Document>,
    /// How much the backup is expected to hold, from [`Plan::measure`]. It is
    /// recorded in the backup so that a restore can show its progress.
    pub expected: Size,
}

/// The most one part of a backup may hold on a drive with `file_system`, as
/// Windows names it. FAT drives cannot hold a file of 4 GiB, so a backup is
/// split into parts there, and on a drive whose file system is not known.
/// Elsewhere it is one file. Every released version reads parts of any size.
pub fn part_bytes(file_system: Option<&str>) -> u64 {
    match file_system {
        Some(name)
            if ["NTFS", "exFAT", "ReFS"]
                .iter()
                .any(|whole| name.eq_ignore_ascii_case(whole)) =>
        {
            u64::MAX
        }
        _ => PART_BYTES,
    }
}

/// Room a backup needs beyond its files: part headers, block framing and the
/// file list. One part in a hundred plus 16 MiB is far more than it uses.
fn overhead(bytes: u64) -> u64 {
    bytes / 100 + 16 * 1024 * 1024
}

/// Refuses a backup that would not fit in `free` bytes. The backup is
/// compressed, so it may need less than `expected`; it never needs more than
/// this allows for.
pub fn check_room(expected: Size, free: u64) -> Result<()> {
    let needed = expected.bytes.saturating_add(overhead(expected.bytes));
    if needed > free {
        return Err(Error::NoRoom { needed, free });
    }
    Ok(())
}

/// True if `folder` is a usable application data folder: below one of the
/// areas of `AppData`, by valid names.
fn valid_app_data(folder: &[String]) -> bool {
    folder.len() >= 3
        && folder[0].eq_ignore_ascii_case(applications::APP_DATA)
        && folder.iter().all(|name| valid_component(name))
}

impl Plan {
    /// Checks the plan and returns its folders as they are resolved on disk:
    /// something was chosen, each folder is a real folder, and none lies inside
    /// another.
    fn checked_sources(&self) -> Result<Vec<PathBuf>> {
        if self.sources.is_empty() && self.documents.is_empty() {
            return Err(Error::Invalid("nothing was chosen to back up"));
        }
        let mut resolved = Vec::with_capacity(self.sources.len());
        for source in &self.sources {
            if !source.path.is_absolute() {
                return Err(Error::Invalid("a folder to back up needs its full path"));
            }
            let metadata = fs::symlink_metadata(&source.path)?;
            if !metadata.is_dir() {
                return Err(Error::Invalid("a folder to back up is not a folder"));
            }
            let app_data_fits = match source.kind {
                RootKind::Profile => source.app_data.iter().all(|f| valid_app_data(f)),
                RootKind::Folder => source.app_data.is_empty(),
            };
            if !app_data_fits {
                return Err(Error::Invalid("an application data folder is not valid"));
            }
            resolved.push(fs::canonicalize(&source.path)?);
        }
        for (index, path) in resolved.iter().enumerate() {
            if resolved
                .iter()
                .enumerate()
                .any(|(other, outer)| other != index && path.starts_with(outer))
            {
                return Err(Error::Invalid(
                    "a folder to back up is inside another one, or chosen twice",
                ));
            }
        }
        Ok(resolved)
    }

    fn begin(&self) -> Begin {
        let roots = self
            .sources
            .iter()
            .enumerate()
            .map(|(index, source)| Root {
                id: match source.kind {
                    RootKind::Profile => format!("profile-{}", index + 1),
                    RootKind::Folder => format!("folder-{}", index + 1),
                },
                kind: source.kind,
                label: source.label.clone(),
                origin: source.path.display().to_string(),
            })
            .collect();
        Begin {
            created: self.created,
            computer: self.computer.clone(),
            roots,
            documents: self.documents.iter().map(|d| d.name.clone()).collect(),
            expected: self.expected,
        }
    }

    /// Counts what the backup would carry, without reading any file.
    /// `keep_going` returns false to cancel.
    pub fn measure(&self, keep_going: &mut dyn FnMut() -> bool) -> Result<Size> {
        self.checked_sources()?;
        let mut total = Size::default();
        for source in &self.sources {
            let leave_out = |path: &[String]| match source.kind {
                RootKind::Profile => profiles::leave_out(path, &source.app_data),
                RootKind::Folder => false,
            };
            let size = measure(source.reading(), &leave_out, keep_going)?;
            total.files += size.files;
            total.bytes += size.bytes;
        }
        Ok(total)
    }

    /// Writes the backup to `sink`. `progress` returns false to cancel.
    pub fn run<S: Sink>(
        &self,
        sink: S,
        protection: &Protection,
        progress: &mut dyn FnMut(&Progress) -> bool,
    ) -> Result<Totals> {
        self.checked_sources()?;
        let mut writer = BackupWriter::create(sink, protection, self.begin())?;
        // Documents go first, so a backup can say what it holds without being read through.
        for document in &self.documents {
            writer.document(&document.name, &document.bytes)?;
        }
        for (index, source) in self.sources.iter().enumerate() {
            let leave_out = |path: &[String]| match source.kind {
                RootKind::Profile => profiles::leave_out(path, &source.app_data),
                RootKind::Folder => false,
            };
            add_tree(
                &mut writer,
                index as u32,
                source.reading(),
                &leave_out,
                progress,
            )?;
        }
        writer.finish()
    }

    /// Writes the backup as a new folder called `name` inside `parent`, in
    /// parts of at most `part_bytes` (see [`part_bytes`]), and returns that
    /// folder. If the backup fails or is cancelled, nothing is left.
    pub fn run_to_folder(
        &self,
        parent: &Path,
        name: &str,
        part_bytes: u64,
        protection: &Protection,
        progress: &mut dyn FnMut(&Progress) -> bool,
    ) -> Result<(PathBuf, Totals)> {
        if !valid_component(name) {
            return Err(Error::Invalid("the backup's name cannot be a folder name"));
        }
        let folder = parent.join(name);
        if fs::symlink_metadata(&folder).is_ok() {
            return Err(Error::Invalid("a backup with this name is already there"));
        }
        // The backup must not be written into something it is backing up.
        let destination = fs::canonicalize(parent)?;
        if self
            .checked_sources()?
            .iter()
            .any(|source| destination.starts_with(source))
        {
            return Err(Error::Invalid(
                "the destination is inside a folder that is being backed up",
            ));
        }
        let partial = parent.join(format!("{name}{PARTIAL_SUFFIX}"));
        // Left by an earlier run that was interrupted.
        remove_parts(&partial)?;
        fs::create_dir(&partial)?;
        let sink = FolderSink::new(&partial, part_bytes);
        let totals = match self.run(sink, protection, progress) {
            Ok(totals) => totals,
            Err(e) => {
                let _ = remove_parts(&partial);
                return Err(e);
            }
        };
        // The backup is whole from here on, so it is never deleted: a folder
        // that cannot be renamed yet is kept and the user is told where it is.
        match rename_when_free(&partial, &folder) {
            Ok(()) => Ok((folder, totals)),
            Err(e) => Err(Error::Io(io::Error::new(
                e.kind(),
                format!(
                    "The backup is complete, but its folder could not be given its final name ({e}). \
                     It is in \"{}\": rename that folder to \"{name}\" and it is ready to restore.",
                    partial.display()
                ),
            ))),
        }
    }
}

/// Renames a folder, trying for a few seconds: a virus scanner or the search
/// index reading a file that was just written makes Windows refuse at first.
fn rename_when_free(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if tries < 20 && e.kind() == io::ErrorKind::PermissionDenied => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Removes a backup folder: one that holds only backup parts. Anything else in
/// it is left alone and reported, because it is not ours to delete.
pub fn remove_parts(folder: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let ours =
            entry.file_name().to_str().is_some_and(is_part_name) && entry.file_type()?.is_file();
        if !ours {
            return Err(io::Error::other(format!(
                "{} holds files that are not part of a backup",
                folder.display()
            )));
        }
        fs::remove_file(entry.path())?;
    }
    fs::remove_dir(folder)
}

/// Reads the documents at the start of a backup that has just been opened,
/// leaving the reader at its first file or folder. Documents are written before
/// anything else, so this never reads past them.
pub fn leading_documents<S: backup::Source>(reader: &mut BackupReader<S>) -> Result<Vec<Document>> {
    let mut documents = Vec::new();
    while documents.len() < reader.begin().documents.len() {
        match reader.next_item()? {
            Item::Document { name, bytes } => documents.push(Document { name, bytes }),
            _ => {
                return Err(Error::Damaged(
                    "the backup's documents are not at its start",
                ));
            }
        }
    }
    Ok(documents)
}

/// What a backup says it holds, and its documents, read from the start of the
/// backup without going through the files.
pub fn describe(folder: &Path, password: Option<&[u8]>) -> Result<(Begin, Vec<Document>)> {
    let mut reader = open_folder(folder, password)?;
    let documents = leading_documents(&mut reader)?;
    Ok((reader.begin().clone(), documents))
}

/// The calendar date, as year, month and day, of a time in seconds since
/// 1970-01-01. By Howard Hinnant's `civil_from_days`.
pub fn calendar_date(seconds: u64) -> (i64, i64, i64) {
    let days = (seconds / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// A folder name for a backup of `computer` made at `created`, such as
/// `Migrasoft Backup OFFICE-PC 2026-12-14`. `created` is in seconds since
/// 1970-01-01 by the clock whose date the name is to carry: the PC's own, so
/// that a backup made in the evening is not named after tomorrow.
pub fn backup_name(computer: &str, created: u64) -> String {
    let computer: String = computer
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .take(32)
        .collect();
    let computer = if computer.is_empty() { "PC" } else { &computer };
    let (year, month, day) = calendar_date(created);
    format!("Migrasoft Backup {computer} {year:04}-{month:02}-{day:02}")
}

/// Reads the backup in `folder` back from the drive, from its first byte to
/// its last, and checks that every file in it is whole and that it holds what
/// `written` says was put into it. A drive that loses or changes what is
/// written to it, as failing and counterfeit USB sticks do, is found here
/// and not on the new PC. `progress` returns false to cancel.
pub fn check_folder(
    folder: &Path,
    password: Option<&[u8]>,
    written: &Totals,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<()> {
    let read = backup::verify(&mut open_folder(folder, password)?, progress)?;
    if read != *written {
        return Err(Error::Damaged(
            "the backup read back from the drive is not the one that was written",
        ));
    }
    Ok(())
}

/// Opens the backup in `folder` for reading.
pub fn open_folder(folder: &Path, password: Option<&[u8]>) -> Result<BackupReader<FolderSource>> {
    BackupReader::open(FolderSource::new(folder), password)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{Existing, folder_needs_password, restore, verify};

    fn profile(root: &Path) -> PathBuf {
        let profile = root.join("alice");
        fs::create_dir_all(profile.join("Documents")).unwrap();
        fs::create_dir_all(profile.join("AppData/Roaming/App")).unwrap();
        fs::write(profile.join("Documents/letter.txt"), b"dear").unwrap();
        fs::write(profile.join("AppData/Roaming/App/state.db"), b"state").unwrap();
        fs::write(profile.join("NTUSER.DAT"), b"hive").unwrap();
        fs::write(profile.join("ntuser.dat.LOG1"), b"log").unwrap();
        profile
    }

    fn plan(sources: Vec<Source>, documents: &[(&str, &[u8])]) -> Plan {
        Plan {
            computer: "OLD-PC".into(),
            created: 1_800_000_000,
            sources,
            documents: documents
                .iter()
                .map(|(name, bytes)| Document {
                    name: (*name).into(),
                    bytes: bytes.to_vec(),
                })
                .collect(),
            expected: Size::default(),
        }
    }

    #[test]
    fn a_backup_is_split_into_parts_only_where_a_drive_needs_it() {
        for whole in ["NTFS", "exFAT", "ReFS", "ntfs", "EXFAT"] {
            assert_eq!(part_bytes(Some(whole)), u64::MAX, "{whole}");
        }
        // FAT cannot hold a file of 4 GiB; a drive that does not say may be FAT.
        for split in [Some("FAT32"), Some("FAT"), Some("UDF"), Some(""), None] {
            assert_eq!(part_bytes(split), PART_BYTES, "{split:?}");
        }
    }

    #[test]
    fn a_backup_in_one_part_reads_back_as_one_split_into_many_does() {
        let (old_pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folder = old_pc.path().join("Projects");
        fs::create_dir_all(&folder).unwrap();
        // Several blocks' worth that does not compress, so that small parts split it.
        let mut noise = vec![0u8; 3 * 1024 * 1024];
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        for byte in &mut noise {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = state as u8;
        }
        fs::write(folder.join("photo.raw"), &noise).unwrap();
        let plan = plan(vec![source(RootKind::Folder, "Projects", &folder)], &[]);
        let parts = |name: &str, bytes: u64| {
            let (written, totals) = plan
                .run_to_folder(drive.path(), name, bytes, &Protection::None, &mut |_| true)
                .unwrap();
            check_folder(&written, None, &totals, &mut |_| true).unwrap();
            fs::read_dir(&written).unwrap().count()
        };
        assert_eq!(parts("One", part_bytes(Some("NTFS"))), 1);
        assert!(parts("Many", 1024 * 1024) >= 3);
    }

    fn source(kind: RootKind, label: &str, path: &Path) -> Source {
        Source {
            kind,
            label: label.into(),
            path: path.to_owned(),
            app_data: Vec::new(),
            read_from: None,
        }
    }

    fn names(path: &[&str]) -> Vec<String> {
        path.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn chosen_application_data_travels_inside_its_profile_without_caches() {
        let (pc, drive, new_pc) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let alice = profile(pc.path());
        let app = alice.join("AppData/Roaming/App");
        fs::create_dir_all(app.join("Profiles/Cache")).unwrap();
        fs::write(app.join("Profiles/history.db"), b"history").unwrap();
        fs::write(app.join("Profiles/Cache/blob"), b"rebuilt on its own").unwrap();
        fs::create_dir_all(alice.join("AppData/Roaming/Other")).unwrap();
        fs::write(alice.join("AppData/Roaming/Other/data"), b"not chosen").unwrap();
        fs::create_dir_all(alice.join("AppData/Local/Temp")).unwrap();
        fs::write(alice.join("AppData/Local/Temp/junk"), b"junk").unwrap();

        let mut with_app = source(RootKind::Profile, "Alice", &alice);
        with_app.app_data = vec![names(&["AppData", "Roaming", "App"])];
        let (folder, totals) = plan(vec![with_app], &[])
            .run_to_folder(
                drive.path(),
                "Backup",
                PART_BYTES,
                &Protection::None,
                &mut |_| true,
            )
            .unwrap();
        // letter.txt, state.db and history.db.
        assert_eq!((totals.files, totals.skipped), (3, 0));

        let target = |_| Some(new_pc.path().to_owned());
        let mut reader = open_folder(&folder, None).unwrap();
        restore(
            &mut reader,
            &target,
            Existing::Keep,
            &mut |_, _| {},
            &mut |_| true,
        )
        .unwrap();
        let restored = new_pc.path().join("AppData");
        assert_eq!(
            fs::read(restored.join("Roaming/App/state.db")).unwrap(),
            b"state"
        );
        assert_eq!(
            fs::read(restored.join("Roaming/App/Profiles/history.db")).unwrap(),
            b"history"
        );
        assert!(!restored.join("Roaming/App/Profiles/Cache").exists());
        assert!(!restored.join("Roaming/Other").exists());
        assert!(!restored.join("Local").exists());
    }

    #[test]
    fn application_data_must_be_below_appdata_and_only_a_profile_has_it() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        for (kind, folder) in [
            (RootKind::Profile, &["Documents", "Private", "Diary"][..]),
            (RootKind::Profile, &["AppData", "Roaming"]),
            (RootKind::Profile, &["AppData", "..", "..", "Windows"]),
            (RootKind::Folder, &["AppData", "Roaming", "App"]),
        ] {
            let mut chosen = source(kind, "Alice", &alice);
            chosen.app_data = vec![names(folder)];
            let refused = plan(vec![chosen], &[]).run_to_folder(
                drive.path(),
                "Backup",
                PART_BYTES,
                &Protection::None,
                &mut |_| true,
            );
            assert!(matches!(refused, Err(Error::Invalid(_))), "{folder:?}");
            assert_eq!(fs::read_dir(drive.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn a_profile_an_extra_folder_and_documents_become_one_backup_folder() {
        let (pc, drive, new_pc) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let alice = profile(pc.path());
        let photos = pc.path().join("Photos");
        fs::create_dir(&photos).unwrap();
        fs::write(photos.join("AppData"), b"a file that only looks special").unwrap();
        fs::write(photos.join("NTUSER.DAT"), b"also just a file here").unwrap();

        let plan = plan(
            vec![
                source(RootKind::Profile, "Alice", &alice),
                source(RootKind::Folder, "Photos", &photos),
            ],
            &[("applications", b"[]"), ("settings", b"{}")],
        );
        let (folder, totals) = plan
            .run_to_folder(
                drive.path(),
                "Migrasoft Backup OLD-PC",
                PART_BYTES,
                &Protection::Password(b"pw"),
                &mut |_| true,
            )
            .unwrap();
        assert_eq!(folder, drive.path().join("Migrasoft Backup OLD-PC"));
        assert_eq!((totals.files, totals.skipped), (3, 0));
        let on_drive: Vec<_> = fs::read_dir(drive.path()).unwrap().collect();
        assert_eq!(
            on_drive.len(),
            1,
            "only the finished backup is on the drive"
        );

        assert!(folder_needs_password(&folder).unwrap());
        assert!(matches!(
            open_folder(&folder, None),
            Err(Error::PasswordRequired)
        ));
        let mut reader = open_folder(&folder, Some(b"pw")).unwrap();
        let begin = reader.begin().clone();
        assert_eq!(begin.computer, "OLD-PC");
        assert_eq!(
            begin
                .roots
                .iter()
                .map(|r| (r.id.as_str(), r.kind, r.label.as_str()))
                .collect::<Vec<_>>(),
            [
                ("profile-1", RootKind::Profile, "Alice"),
                ("folder-2", RootKind::Folder, "Photos")
            ]
        );
        assert_eq!(begin.roots[0].origin, alice.display().to_string());

        let mut documents = Vec::new();
        let target = |root| Some(new_pc.path().join(["alice", "Photos"][root as usize]));
        fs::create_dir(new_pc.path().join("alice")).unwrap();
        fs::create_dir(new_pc.path().join("Photos")).unwrap();
        let report = restore(
            &mut reader,
            &target,
            Existing::Keep,
            &mut |name, _| documents.push(name.to_owned()),
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(report.files, 3);
        assert_eq!(documents, ["applications", "settings"]);
        let restored = new_pc.path().join("alice");
        assert_eq!(
            fs::read(restored.join("Documents/letter.txt")).unwrap(),
            b"dear"
        );
        // Application data and the registry files are not part of a profile backup...
        assert!(!restored.join("AppData").exists());
        assert!(!restored.join("NTUSER.DAT").exists());
        assert!(!restored.join("ntuser.dat.LOG1").exists());
        // ...but in any other folder those names mean nothing.
        assert!(new_pc.path().join("Photos/AppData").is_file());
        assert!(new_pc.path().join("Photos/NTUSER.DAT").is_file());
    }

    #[test]
    fn a_backup_describes_itself_and_gives_its_documents_without_reading_the_files() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        let plan = plan(
            vec![source(RootKind::Profile, "Alice", &alice)],
            &[("applications", b"[1]"), ("settings", b"{}")],
        );
        let (folder, _) = plan
            .run_to_folder(
                drive.path(),
                "Backup",
                PART_BYTES,
                &Protection::Password(b"pw"),
                &mut |_| true,
            )
            .unwrap();
        let (begin, documents) = describe(&folder, Some(b"pw")).unwrap();
        assert_eq!((begin.computer.as_str(), begin.roots.len()), ("OLD-PC", 1));
        let read: Vec<_> = documents
            .iter()
            .map(|d| (d.name.as_str(), &d.bytes[..]))
            .collect();
        assert_eq!(
            read,
            [("applications", &b"[1]"[..]), ("settings", &b"{}"[..])]
        );
        assert!(matches!(
            describe(&folder, Some(b"no")),
            Err(Error::WrongPassword)
        ));

        // A backup with no documents describes itself too.
        let bare = self::plan(vec![source(RootKind::Profile, "Alice", &alice)], &[]);
        let (folder, _) = bare
            .run_to_folder(
                drive.path(),
                "Bare",
                PART_BYTES,
                &Protection::None,
                &mut |_| true,
            )
            .unwrap();
        assert!(describe(&folder, None).unwrap().1.is_empty());
    }

    #[test]
    fn a_plan_is_measured_as_it_is_then_backed_up_and_the_backup_records_it() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        let photos = pc.path().join("Photos");
        fs::create_dir(&photos).unwrap();
        fs::write(photos.join("one.jpg"), vec![1u8; 5000]).unwrap();
        let mut with_app = source(RootKind::Profile, "Alice", &alice);
        with_app.app_data = vec![names(&["AppData", "Roaming", "App"])];
        let mut plan = plan(
            vec![with_app, source(RootKind::Folder, "Photos", &photos)],
            &[],
        );

        let expected = plan.measure(&mut || true).unwrap();
        // letter.txt and state.db from the profile, without its registry files, and the photo.
        assert_eq!((expected.files, expected.bytes), (3, 4 + 5 + 5000));
        assert!(matches!(plan.measure(&mut || false), Err(Error::Cancelled)));

        plan.expected = expected;
        let (folder, totals) = plan
            .run_to_folder(
                drive.path(),
                "Backup",
                PART_BYTES,
                &Protection::None,
                &mut |_| true,
            )
            .unwrap();
        assert_eq!(
            (totals.files, totals.bytes),
            (expected.files, expected.bytes)
        );
        assert_eq!(describe(&folder, None).unwrap().0.expected, expected);
    }

    #[test]
    fn a_folder_read_from_elsewhere_is_still_recorded_as_where_it_lives() {
        let (pc, snapshot, drive, new_pc) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        // The live folder, and the same folder as a snapshot holds it.
        let live = pc.path().join("Mail");
        fs::create_dir(&live).unwrap();
        fs::write(live.join("inbox.db"), b"changed since the snapshot").unwrap();
        let frozen = snapshot.path().join("Mail");
        fs::create_dir(&frozen).unwrap();
        fs::write(frozen.join("inbox.db"), b"as it was").unwrap();

        let mut mail = source(RootKind::Folder, "Mail", &live);
        mail.read_from = Some(frozen);
        let plan = plan(vec![mail], &[]);
        assert_eq!(plan.measure(&mut || true).unwrap().bytes, 9);
        let (folder, _) = plan
            .run_to_folder(
                drive.path(),
                "Backup",
                PART_BYTES,
                &Protection::None,
                &mut |_| true,
            )
            .unwrap();

        let mut reader = open_folder(&folder, None).unwrap();
        assert_eq!(reader.begin().roots[0].origin, live.display().to_string());
        let target = |_| Some(new_pc.path().to_owned());
        restore(
            &mut reader,
            &target,
            Existing::Keep,
            &mut |_, _| {},
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(
            fs::read(new_pc.path().join("inbox.db")).unwrap(),
            b"as it was"
        );
    }

    #[test]
    fn a_backup_that_would_not_fit_is_refused_with_the_numbers() {
        let gigabyte = 1024 * 1024 * 1024;
        let size = |bytes| Size { files: 10, bytes };
        check_room(size(0), 32 * 1024 * 1024).unwrap();
        check_room(size(10 * gigabyte), 11 * gigabyte).unwrap();
        // Exactly the size of the files is not enough: the backup has its own overhead.
        for free in [0, gigabyte, 10 * gigabyte] {
            let refused = check_room(size(10 * gigabyte), free);
            let Err(Error::NoRoom {
                needed,
                free: reported,
            }) = refused
            else {
                panic!("{free} bytes free was accepted");
            };
            assert!(needed > 10 * gigabyte && reported == free);
        }
        let message = check_room(size(10 * gigabyte), gigabyte)
            .unwrap_err()
            .to_string();
        assert_eq!(
            message,
            "The backup needs about 10.1 GB and the drive has 1.0 GB free."
        );
        // A size near the largest number does not overflow.
        assert!(check_room(size(u64::MAX), u64::MAX - 1).is_err());
    }

    #[test]
    fn a_backup_is_named_after_the_pc_and_the_date() {
        assert_eq!(
            backup_name("OFFICE-PC", 1_797_206_400),
            "Migrasoft Backup OFFICE-PC 2026-12-14"
        );
        assert_eq!(
            backup_name("OFFICE-PC", 1_797_292_799),
            "Migrasoft Backup OFFICE-PC 2026-12-14"
        );
        assert_eq!(backup_name("a", 0), "Migrasoft Backup a 1970-01-01");
        assert_eq!(
            backup_name("a", 951_782_400),
            "Migrasoft Backup a 2000-02-29"
        );
        assert_eq!(
            backup_name("a", 4_102_444_799),
            "Migrasoft Backup a 2099-12-31"
        );
        // Whatever the PC is called, the result is a usable folder name.
        for computer in ["", "My PC", "a/b\\c:d", "nul.", &"x".repeat(300)] {
            let name = backup_name(computer, 1_797_206_400);
            assert!(valid_component(&name), "{name}");
        }
        assert_eq!(backup_name("", 0), "Migrasoft Backup PC 1970-01-01");
    }

    #[test]
    fn a_backup_without_a_password_says_so_and_opens_without_one() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        let plan = plan(vec![source(RootKind::Profile, "Alice", &alice)], &[]);
        let (folder, totals) = plan
            .run_to_folder(
                drive.path(),
                "Open",
                PART_BYTES,
                &Protection::None,
                &mut |_| true,
            )
            .unwrap();
        assert!(!folder_needs_password(&folder).unwrap());
        assert_eq!(
            verify(&mut open_folder(&folder, None).unwrap(), &mut |_| true).unwrap(),
            totals
        );
    }

    #[test]
    fn a_cancelled_or_failed_backup_leaves_nothing_on_the_drive() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        let plan = plan(vec![source(RootKind::Profile, "Alice", &alice)], &[]);
        let cancelled = plan.run_to_folder(
            drive.path(),
            "Backup",
            PART_BYTES,
            &Protection::None,
            &mut |_| false,
        );
        assert!(matches!(cancelled, Err(Error::Cancelled)));
        assert_eq!(fs::read_dir(drive.path()).unwrap().count(), 0);

        // The same name can then be used again.
        plan.run_to_folder(
            drive.path(),
            "Backup",
            PART_BYTES,
            &Protection::None,
            &mut |_| true,
        )
        .unwrap();
    }

    #[test]
    fn an_existing_backup_is_never_overwritten() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        let plan = plan(vec![source(RootKind::Profile, "Alice", &alice)], &[]);
        plan.run_to_folder(
            drive.path(),
            "Backup",
            PART_BYTES,
            &Protection::None,
            &mut |_| true,
        )
        .unwrap();
        let again = plan.run_to_folder(
            drive.path(),
            "Backup",
            PART_BYTES,
            &Protection::None,
            &mut |_| true,
        );
        assert!(matches!(again, Err(Error::Invalid(_))));
        verify(
            &mut open_folder(&drive.path().join("Backup"), None).unwrap(),
            &mut |_| true,
        )
        .unwrap();
    }

    #[test]
    fn leftovers_of_an_interrupted_backup_are_cleared_but_other_files_are_not_touched() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        let plan = plan(vec![source(RootKind::Profile, "Alice", &alice)], &[]);
        let partial = drive.path().join("Backup.partial");
        fs::create_dir(&partial).unwrap();
        fs::write(partial.join("backup-0001.msb"), b"half a backup").unwrap();
        plan.run_to_folder(
            drive.path(),
            "Backup",
            PART_BYTES,
            &Protection::None,
            &mut |_| true,
        )
        .unwrap();
        assert!(!partial.exists());

        let partial = drive.path().join("Other.partial");
        fs::create_dir(&partial).unwrap();
        fs::write(partial.join("holiday.jpg"), b"not ours").unwrap();
        let refused = plan.run_to_folder(
            drive.path(),
            "Other",
            PART_BYTES,
            &Protection::None,
            &mut |_| true,
        );
        assert!(matches!(refused, Err(Error::Io(_))));
        assert_eq!(fs::read(partial.join("holiday.jpg")).unwrap(), b"not ours");
    }

    #[test]
    fn choices_that_cannot_work_are_refused_before_anything_is_written() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        let run = |plan: Plan, parent: &Path, name: &str| {
            let result =
                plan.run_to_folder(parent, name, PART_BYTES, &Protection::None, &mut |_| true);
            assert_eq!(fs::read_dir(drive.path()).unwrap().count(), 0);
            result
        };
        let alice_source = || source(RootKind::Profile, "Alice", &alice);

        let nothing = run(plan(vec![], &[]), drive.path(), "Backup");
        assert!(matches!(nothing, Err(Error::Invalid(_))));

        let nested = vec![
            alice_source(),
            source(RootKind::Folder, "Docs", &alice.join("Documents")),
        ];
        assert!(matches!(
            run(plan(nested, &[]), drive.path(), "Backup"),
            Err(Error::Invalid(_))
        ));

        let twice = vec![alice_source(), alice_source()];
        assert!(matches!(
            run(plan(twice, &[]), drive.path(), "Backup"),
            Err(Error::Invalid(_))
        ));

        let file = vec![source(RootKind::Folder, "File", &alice.join("NTUSER.DAT"))];
        assert!(matches!(
            run(plan(file, &[]), drive.path(), "Backup"),
            Err(Error::Invalid(_))
        ));

        let missing = vec![source(RootKind::Folder, "Gone", &pc.path().join("gone"))];
        assert!(matches!(
            run(plan(missing, &[]), drive.path(), "Backup"),
            Err(Error::Io(_))
        ));

        let relative = vec![source(RootKind::Folder, "Relative", Path::new("Documents"))];
        assert!(matches!(
            run(plan(relative, &[]), drive.path(), "Backup"),
            Err(Error::Invalid(_))
        ));

        let bad_name = run(plan(vec![alice_source()], &[]), drive.path(), "a/b");
        assert!(matches!(bad_name, Err(Error::Invalid(_))));

        // Writing the backup into the profile it is backing up would never end.
        let inside = plan(vec![alice_source()], &[]).run_to_folder(
            &alice.join("Documents"),
            "Backup",
            PART_BYTES,
            &Protection::None,
            &mut |_| true,
        );
        assert!(matches!(inside, Err(Error::Invalid(_))));
        assert!(!alice.join("Documents/Backup").exists());
        assert!(!alice.join("Documents/Backup.partial").exists());
    }

    #[test]
    fn a_backup_read_back_from_the_drive_is_found_whole_or_found_out() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let alice = profile(pc.path());
        fs::write(alice.join("Documents/big.bin"), vec![5u8; 600_000]).unwrap();
        let password = Protection::Password(b"correct horse");
        let (folder, written) = plan(vec![source(RootKind::Profile, "Alice", &alice)], &[])
            .run_to_folder(drive.path(), "Backup", PART_BYTES, &password, &mut |_| true)
            .unwrap();

        let mut seen = Vec::new();
        check_folder(&folder, Some(b"correct horse"), &written, &mut |p| {
            seen.push((p.files, p.bytes));
            true
        })
        .unwrap();
        assert_eq!(seen.last(), Some(&(written.files, written.bytes)));

        // Stopped part-way: the backup is neither passed nor failed.
        let stopped = check_folder(&folder, Some(b"correct horse"), &written, &mut |p| {
            p.bytes < 300_000
        });
        assert!(matches!(stopped, Err(Error::Cancelled)));

        // Not the backup that was written: the counts differ.
        let mut other = written.clone();
        other.files += 1;
        assert!(matches!(
            check_folder(&folder, Some(b"correct horse"), &other, &mut |_| true),
            Err(Error::Damaged(_))
        ));

        // A drive that gave back one wrong byte.
        let part = folder.join("backup-0001.msb");
        let mut bytes = fs::read(&part).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        fs::write(&part, bytes).unwrap();
        assert!(matches!(
            check_folder(&folder, Some(b"correct horse"), &written, &mut |_| true),
            Err(Error::Damaged(_))
        ));
    }
}
