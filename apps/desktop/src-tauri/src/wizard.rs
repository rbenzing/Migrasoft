//! The commands behind the wizard: what can be backed up, where to, and the
//! one backup or restore that runs at a time.
//!
//! A backup or restore runs on its own thread. The interface starts it, asks
//! for its status while it runs, and may cancel it.

use migrasoft_core::{
    applications::{self, Application},
    backup::{self, Existing, Progress, Protection, RestoreReport, RootKind, Totals},
    job::{self, Document, Plan, Source},
    preference_restore::{self, Carried},
    profiles::{self, Profile},
    settings,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

const BACKUP_NAME_PREFIX: &str = "Migrasoft Backup";
const FIRST_PART: &str = "backup-0001.msb";

type CommandResult<T> = Result<T, String>;

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    #[default]
    Idle,
    Running,
    Done,
    Failed,
    Cancelled,
}

/// What a finished backup made.
#[derive(Debug, Clone, Serialize)]
pub struct BackupDone {
    folder: String,
    protected: bool,
    totals: Totals,
}

/// What a finished restore did.
#[derive(Debug, Clone, Serialize)]
pub struct RestoreDone {
    report: RestoreReport,
    /// What applying the settings did, if the backup had settings and they were asked for.
    settings: Option<Carried>,
    /// Why the settings could not be applied, when they could not.
    settings_error: Option<String>,
    /// Applications from the backup that are not installed on this PC.
    reinstall: Vec<Application>,
}

/// The one job, as the interface sees it.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    state: State,
    restoring: bool,
    files: u64,
    bytes: u64,
    current: String,
    /// True while a backup is counting what it will carry, before it writes anything.
    measuring: bool,
    /// Bytes the job expects to handle, or 0 if that is not known.
    total_bytes: u64,
    /// Why the job failed, when it did.
    message: String,
    backup: Option<BackupDone>,
    restore: Option<RestoreDone>,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(Mutex::default);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn status() -> MutexGuard<'static, Status> {
    // A panic while the lock was held leaves the status readable, which is all it is for.
    STATUS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Records progress and says whether to go on.
fn report(progress: &Progress) -> bool {
    let mut status = status();
    status.files = progress.files;
    status.bytes = progress.bytes;
    status.current.clone_from(&progress.current);
    !CANCEL.load(Ordering::Relaxed)
}

enum Finished {
    Backup(BackupDone),
    Restore(Box<RestoreDone>),
}

/// Starts `work` as the one running job.
fn start(
    restoring: bool,
    work: impl FnOnce() -> backup::Result<Finished> + Send + 'static,
) -> CommandResult<()> {
    {
        let mut status = status();
        if status.state == State::Running {
            return Err("A backup or restore is already running.".into());
        }
        *status = Status {
            state: State::Running,
            restoring,
            ..Status::default()
        };
    }
    CANCEL.store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let result = work();
        let mut status = status();
        match result {
            Ok(Finished::Backup(done)) => {
                status.state = State::Done;
                status.backup = Some(done);
            }
            Ok(Finished::Restore(done)) => {
                status.state = State::Done;
                status.restore = Some(*done);
            }
            Err(backup::Error::Cancelled) => status.state = State::Cancelled,
            Err(error) => {
                status.state = State::Failed;
                status.message = error.to_string();
            }
        }
        status.current.clear();
    });
    Ok(())
}

#[tauri::command]
pub fn wizard_status() -> Status {
    status().clone()
}

#[tauri::command]
pub fn wizard_cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

fn elevated() -> bool {
    #[cfg(windows)]
    {
        migrasoft_winfs::current_identity().is_ok_and(|identity| identity.elevated)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn computer() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

/// What the first screen needs to know about this PC.
#[derive(Debug, Serialize)]
pub struct Overview {
    computer: String,
    /// True if the app has administrator rights, which other users' profiles need.
    elevated: bool,
    profiles: Vec<Profile>,
}

#[tauri::command]
pub async fn wizard_overview() -> CommandResult<Overview> {
    tauri::async_runtime::spawn_blocking(|| Overview {
        computer: computer(),
        elevated: elevated(),
        profiles: profiles::list(),
    })
    .await
    .map_err(text)
}

/// The profiles on this PC that match `paths`, refusing any path that is not a
/// profile here and any profile this app has no right to read.
fn chosen_profiles(paths: &[String]) -> CommandResult<Vec<Profile>> {
    let known = profiles::list();
    let elevated = elevated();
    paths
        .iter()
        .map(|path| {
            let profile = known
                .iter()
                .find(|p| p.path.eq_ignore_ascii_case(path))
                .ok_or("A chosen profile is not on this PC.")?;
            if !profile.current && !elevated {
                return Err(format!(
                    "{} belongs to another user. Restart as administrator to include it.",
                    profile.name
                ));
            }
            Ok(profile.clone())
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct ApplicationList {
    applications: Vec<Application>,
    /// Data folders that no listed application claims.
    other: Vec<Vec<String>>,
}

#[tauri::command]
pub async fn wizard_applications(profiles: Vec<String>) -> CommandResult<ApplicationList> {
    tauri::async_runtime::spawn_blocking(move || {
        let folders: Vec<PathBuf> = chosen_profiles(&profiles)?
            .iter()
            .map(|p| PathBuf::from(&p.path))
            .collect();
        let applications = applications::with_data(applications::installed(), &folders);
        let other = applications::unclaimed(&applications, &folders);
        Ok(ApplicationList {
            applications,
            other,
        })
    })
    .await
    .map_err(text)?
}

#[derive(Debug, Serialize)]
pub struct SettingRow {
    label: String,
    /// True if the app sets this on the new PC; false if the user will set it by hand.
    applied: bool,
}

#[tauri::command]
pub async fn wizard_settings() -> CommandResult<Vec<SettingRow>> {
    tauri::async_runtime::spawn_blocking(|| {
        let snapshot = settings::capture().map_err(text)?;
        Ok(settings::RULES
            .iter()
            .filter(|rule| snapshot.values.contains_key(rule.id))
            .map(|rule| SettingRow {
                label: rule.label.into(),
                applied: settings::writable(rule),
            })
            .collect())
    })
    .await
    .map_err(text)?
}

#[derive(Debug, Serialize)]
pub struct Drive {
    root: String,
    label: String,
    removable: bool,
    free: u64,
    total: u64,
}

#[tauri::command]
pub async fn wizard_drives() -> CommandResult<Vec<Drive>> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(windows)]
        {
            migrasoft_winfs::drives::list()
                .into_iter()
                .map(|d| Drive {
                    root: d.root,
                    label: d.label,
                    removable: d.removable,
                    free: d.free,
                    total: d.total,
                })
                .collect()
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    })
    .await
    .map_err(text)
}

#[derive(Debug, Deserialize)]
pub struct BackupRequest {
    /// Profile folders, as listed by `wizard_overview`.
    profiles: Vec<String>,
    /// Other folders to carry.
    folders: Vec<String>,
    /// The chosen applications, with the data folders to carry for each.
    applications: Vec<Application>,
    /// Further data folders the user chose, as paths below a profile.
    other_data: Vec<Vec<String>>,
    settings: bool,
    /// The drive or folder the backup folder is created in.
    destination: String,
    /// Empty or absent for a backup that is not encrypted.
    password: Option<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// A name for a new backup folder in `destination` that is not taken.
fn free_name(destination: &Path, created: u64) -> CommandResult<String> {
    let base = job::backup_name(&computer(), created);
    (1..100)
        .map(|n| {
            if n == 1 {
                base.clone()
            } else {
                format!("{base} ({n})")
            }
        })
        .find(|name| fs::symlink_metadata(destination.join(name)).is_err())
        .ok_or_else(|| "There are too many backups from today on this drive.".into())
}

fn plan(request: &BackupRequest, created: u64) -> CommandResult<Plan> {
    let mut app_data: Vec<Vec<String>> = request
        .applications
        .iter()
        .flat_map(|a| a.data.iter().cloned())
        .chain(request.other_data.iter().cloned())
        .collect();
    app_data.sort();
    app_data.dedup();
    let mut sources: Vec<Source> = chosen_profiles(&request.profiles)?
        .into_iter()
        .map(|profile| Source {
            kind: RootKind::Profile,
            label: profile.name,
            path: PathBuf::from(profile.path),
            app_data: app_data.clone(),
        })
        .collect();
    for folder in &request.folders {
        let path = PathBuf::from(folder);
        let label = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(folder)
            .to_owned();
        sources.push(Source {
            kind: RootKind::Folder,
            label,
            path,
            app_data: Vec::new(),
        });
    }
    let mut documents = Vec::new();
    if !request.applications.is_empty() {
        documents.push(Document {
            name: applications::DOCUMENT.into(),
            bytes: applications::to_document(&request.applications),
        });
    }
    if request.settings {
        let snapshot = settings::capture().map_err(text)?;
        documents.push(Document {
            name: preference_restore::DOCUMENT.into(),
            bytes: preference_restore::to_document(&snapshot).map_err(text)?,
        });
    }
    Ok(Plan {
        computer: computer(),
        created,
        sources,
        documents,
        expected: backup::Size::default(),
    })
}

/// Bytes free where a backup would be written, or `None` if that cannot be told.
fn free_space(destination: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        migrasoft_winfs::drives::free_space(destination).ok()
    }
    #[cfg(not(windows))]
    {
        let _ = destination;
        None
    }
}

#[tauri::command]
pub fn wizard_start_backup(request: BackupRequest) -> CommandResult<()> {
    let created = now();
    let mut plan = plan(&request, created)?;
    let destination = PathBuf::from(&request.destination);
    if !destination.is_dir() {
        return Err("The destination is not a drive or folder that can be written to.".into());
    }
    let name = free_name(&destination, created)?;
    let password = request
        .password
        .filter(|password| !password.is_empty())
        .map(Zeroizing::new);
    start(false, move || {
        let protection = match &password {
            Some(password) => Protection::Password(password.as_bytes()),
            None => Protection::None,
        };
        // Count first: it gives the progress its total, and a backup that will not
        // fit is refused before anything is written.
        status().measuring = true;
        plan.expected = plan.measure(&mut || !CANCEL.load(Ordering::Relaxed))?;
        {
            let mut status = status();
            status.measuring = false;
            status.total_bytes = plan.expected.bytes;
        }
        if let Some(free) = free_space(&destination) {
            job::check_room(plan.expected, free)?;
        }
        let (folder, totals) = plan.run_to_folder(&destination, &name, &protection, &mut report)?;
        Ok(Finished::Backup(BackupDone {
            folder: folder.display().to_string(),
            protected: password.is_some(),
            totals,
        }))
    })
}

/// A backup found on a drive.
#[derive(Debug, Serialize)]
pub struct Found {
    folder: String,
    name: String,
    protected: bool,
}

fn backups_in(folder: &Path) -> Vec<Found> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<Found> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let path = entry.path();
            if !name.starts_with(BACKUP_NAME_PREFIX) || !path.join(FIRST_PART).is_file() {
                return None;
            }
            Some(Found {
                protected: backup::folder_needs_password(&path).ok()?,
                folder: path.display().to_string(),
                name,
            })
        })
        .collect();
    found.sort_by(|a, b| b.name.cmp(&a.name));
    found
}

/// The backups at the top of every ready drive, newest first on each.
#[tauri::command]
pub async fn wizard_find_backups() -> CommandResult<Vec<Found>> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(windows)]
        {
            migrasoft_winfs::drives::list()
                .iter()
                .flat_map(|drive| backups_in(Path::new(&drive.root)))
                .collect()
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    })
    .await
    .map_err(text)
}

#[derive(Debug, Serialize)]
pub struct RootInfo {
    kind: RootKind,
    label: String,
    /// Where the folder was on the old PC.
    origin: String,
}

/// What a backup holds, for the restore screens.
#[derive(Debug, Serialize)]
pub struct BackupInfo {
    computer: String,
    /// Seconds since 1970-01-01 UTC.
    created: u64,
    roots: Vec<RootInfo>,
    applications: Vec<Application>,
    /// How many settings the backup holds, if any.
    settings: Option<usize>,
}

fn password_bytes(password: &Option<Zeroizing<String>>) -> Option<&[u8]> {
    password.as_ref().map(|p| p.as_bytes())
}

fn secret(password: Option<String>) -> Option<Zeroizing<String>> {
    password.filter(|p| !p.is_empty()).map(Zeroizing::new)
}

#[tauri::command]
pub async fn wizard_open_backup(
    folder: String,
    password: Option<String>,
) -> CommandResult<BackupInfo> {
    let password = secret(password);
    tauri::async_runtime::spawn_blocking(move || {
        let (begin, documents) =
            job::describe(Path::new(&folder), password_bytes(&password)).map_err(text)?;
        let document = |name: &str| documents.iter().find(|d| d.name == name);
        Ok(BackupInfo {
            computer: begin.computer,
            created: begin.created,
            roots: begin
                .roots
                .into_iter()
                .map(|root| RootInfo {
                    kind: root.kind,
                    label: root.label,
                    origin: root.origin,
                })
                .collect(),
            applications: document(applications::DOCUMENT)
                .and_then(|d| applications::from_document(&d.bytes))
                .unwrap_or_default(),
            settings: document(preference_restore::DOCUMENT)
                .and_then(|d| preference_restore::from_document(&d.bytes).ok())
                .map(|snapshot| snapshot.values.len()),
        })
    })
    .await
    .map_err(text)?
}

#[derive(Debug, Deserialize)]
pub struct RestoreRequest {
    folder: String,
    password: Option<String>,
    /// For each top-level folder of the backup, in order: where to put it, or
    /// nothing to leave it out.
    targets: Vec<Option<String>>,
    replace_existing: bool,
    settings: bool,
}

/// Checks the destinations against the backup and this PC, and creates the
/// folders that other folders are restored into.
fn restore_targets(
    roots: &[backup::Root],
    targets: &[Option<String>],
) -> CommandResult<Vec<Option<PathBuf>>> {
    if roots.len() != targets.len() {
        return Err("The choices do not match what the backup holds.".into());
    }
    roots
        .iter()
        .zip(targets)
        .map(|(root, target)| {
            let Some(target) = target else {
                return Ok(None);
            };
            let path = match root.kind {
                // A profile is only ever restored into a profile of this PC.
                RootKind::Profile => PathBuf::from(
                    chosen_profiles(std::slice::from_ref(target))?
                        .remove(0)
                        .path,
                ),
                RootKind::Folder => {
                    let path = PathBuf::from(target);
                    if !path.is_absolute() {
                        return Err(format!("{target} is not a full path."));
                    }
                    fs::create_dir_all(&path).map_err(text)?;
                    path
                }
            };
            Ok(Some(path))
        })
        .collect()
}

#[tauri::command]
pub fn wizard_start_restore(request: RestoreRequest) -> CommandResult<()> {
    let password = secret(request.password);
    let folder = PathBuf::from(&request.folder);
    let roots = job::open_folder(&folder, password_bytes(&password))
        .map_err(text)?
        .begin()
        .roots
        .clone();
    let targets = restore_targets(&roots, &request.targets)?;
    let existing = if request.replace_existing {
        Existing::Replace
    } else {
        Existing::Keep
    };
    start(true, move || {
        let mut reader = job::open_folder(&folder, password_bytes(&password))?;
        status().total_bytes = reader.begin().expected.bytes;
        let (mut saved_settings, mut saved_applications) = (None, None);
        let mut keep = |name: &str, bytes: &[u8]| {
            if name == preference_restore::DOCUMENT {
                saved_settings = Some(bytes.to_vec());
            } else if name == applications::DOCUMENT {
                saved_applications = applications::from_document(bytes);
            }
        };
        let target = |root: u32| targets.get(root as usize).cloned().flatten();
        let report = backup::restore(&mut reader, &target, existing, &mut keep, &mut report)?;

        let applied = saved_settings.filter(|_| request.settings).map(|bytes| {
            preference_restore::from_document(&bytes)
                .and_then(|snapshot| preference_restore::carry_settings(&snapshot))
        });
        let (settings, settings_error) = match applied {
            Some(Ok(carried)) => (Some(carried), None),
            Some(Err(error)) => (None, Some(error.to_string())),
            None => (None, None),
        };
        let here = applications::installed();
        let reinstall = saved_applications
            .map(|saved| {
                applications::to_reinstall(&saved, &here)
                    .into_iter()
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        Ok(Finished::Restore(Box::new(RestoreDone {
            report,
            settings,
            settings_error,
            reinstall,
        })))
    })
}

/// Starts a copy of the app with administrator rights and closes this one.
/// Returns false if the user answered No at the Windows prompt.
#[tauri::command]
pub fn wizard_restart_as_administrator(app: tauri::AppHandle) -> CommandResult<bool> {
    #[cfg(windows)]
    {
        use migrasoft_winfs::elevate::{Restart, restart_elevated};
        match restart_elevated(&[]).map_err(text)? {
            Restart::Started => {
                app.exit(0);
                Ok(true)
            }
            Restart::Declined => Ok(false),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Administrator rights are a Windows feature.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Waits for the running job to end and returns its final status.
    fn finished() -> Status {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let status = wizard_status();
            if status.state != State::Running {
                return status;
            }
            assert!(Instant::now() < deadline, "the job did not end");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The commands share one job, so everything that starts one is in this test.
    #[test]
    fn a_folder_goes_through_the_backup_and_restore_commands_and_comes_back_the_same() {
        let (old_pc, drive, new_pc) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let projects = old_pc.path().join("Projects");
        fs::create_dir_all(projects.join("site/assets")).unwrap();
        fs::write(projects.join("notes.txt"), b"remember the milk").unwrap();
        fs::write(projects.join("site/assets/logo.bin"), vec![7u8; 200_000]).unwrap();
        let request = |destination: &Path, password: &str| BackupRequest {
            profiles: Vec::new(),
            folders: vec![projects.display().to_string()],
            applications: Vec::new(),
            other_data: Vec::new(),
            settings: false,
            destination: destination.display().to_string(),
            password: Some(password.into()),
        };

        // A destination that does not exist is refused before a job starts.
        let missing = wizard_start_backup(request(&drive.path().join("missing"), "pw"));
        assert!(missing.is_err());
        assert_eq!(wizard_status().state, State::Idle);

        wizard_start_backup(request(drive.path(), "correct horse")).unwrap();
        let status = finished();
        assert_eq!(status.state, State::Done, "{}", status.message);
        let done = status
            .backup
            .expect("a finished backup reports what it made");
        assert!(done.protected);
        assert_eq!((done.totals.files, done.totals.skipped), (2, 0));
        // The job counted what it would carry before it started.
        assert_eq!(status.total_bytes, done.totals.bytes);
        assert!(!status.measuring);
        let folder = PathBuf::from(&done.folder);
        assert!(folder.starts_with(drive.path()));
        assert!(folder.join(FIRST_PART).is_file());

        // The backup is found by name and says it is protected.
        let found = backups_in(drive.path());
        assert_eq!(found.len(), 1);
        assert!(found[0].protected && found[0].folder == done.folder);

        // A second backup on the same day gets its own name.
        wizard_start_backup(request(drive.path(), "correct horse")).unwrap();
        let second = finished().backup.unwrap();
        assert_ne!(second.folder, done.folder);

        let open = |password: Option<&str>| {
            tauri::async_runtime::block_on(wizard_open_backup(
                done.folder.clone(),
                password.map(str::to_owned),
            ))
        };
        assert!(open(None).unwrap_err().contains("needs its password"));
        assert!(open(Some("wrong")).unwrap_err().contains("not correct"));
        let info = open(Some("correct horse")).unwrap();
        assert_eq!(info.roots.len(), 1);
        assert_eq!(info.roots[0].label, "Projects");
        assert_eq!(info.roots[0].origin, projects.display().to_string());
        assert!(info.applications.is_empty() && info.settings.is_none());

        let restore = |targets: Vec<Option<String>>, password: &str| RestoreRequest {
            folder: done.folder.clone(),
            password: Some(password.into()),
            targets,
            replace_existing: false,
            settings: true,
        };
        // The wrong password, and choices that do not match the backup, start nothing.
        let target = new_pc.path().join("Restored Projects");
        assert!(
            wizard_start_restore(restore(vec![Some(target.display().to_string())], "wrong"))
                .is_err()
        );
        assert!(wizard_start_restore(restore(vec![], "correct horse")).is_err());
        assert!(
            wizard_start_restore(restore(vec![Some("relative".into())], "correct horse")).is_err()
        );
        assert!(!target.exists());

        wizard_start_restore(restore(
            vec![Some(target.display().to_string())],
            "correct horse",
        ))
        .unwrap();
        let status = finished();
        assert_eq!(status.state, State::Done, "{}", status.message);
        assert!(status.restoring);
        let result = status
            .restore
            .expect("a finished restore reports what it did");
        assert_eq!((result.report.files, result.report.skipped), (2, 0));
        // The backup held no settings, so none were applied even though they were asked for.
        assert!(result.settings.is_none() && result.settings_error.is_none());
        assert_eq!(
            fs::read(target.join("notes.txt")).unwrap(),
            b"remember the milk"
        );
        assert_eq!(
            fs::read(target.join("site/assets/logo.bin")).unwrap(),
            vec![7u8; 200_000]
        );
    }

    #[test]
    fn a_profile_that_is_not_on_this_pc_is_refused() {
        let unknown = chosen_profiles(&["C:\\Users\\Nobody Here".to_owned()]);
        assert!(unknown.unwrap_err().contains("not on this PC"));
        assert!(chosen_profiles(&[]).unwrap().is_empty());
    }
}
