//! The commands behind the wizard: what can be backed up, where to, and the
//! one backup or restore that runs at a time.
//!
//! A backup or restore runs on its own thread. The interface starts it, asks
//! for its status while it runs, and may cancel it.

use crate::log;
use migrasoft_core::{
    application_settings,
    applications::{self, Application},
    backup::{self, Existing, Progress, Protection, RestoreReport, RootKind, Totals},
    desktop_picture,
    job::{self, Document, Plan, Source},
    preference_restore::{self, Carried},
    profiles::{self, Profile},
    settings, transfer,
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
    /// The backup's folder on a drive, or empty when it was sent to another PC.
    folder: String,
    /// The PC the backup was sent to, when it was sent.
    sent_to: Option<String>,
    /// True if files were read from a Windows snapshot, so that files in use
    /// by other programs are in the backup.
    snapshot: bool,
    /// Why no snapshot was used, when none was.
    snapshot_note: String,
    protected: bool,
    /// True if the backup was read back from the drive and found whole. False if
    /// the user skipped that check. Always false for a backup sent to another PC,
    /// which checks each file as it arrives.
    checked: bool,
    /// The names of the top-level folders, in the order the skipped items number them.
    roots: Vec<String>,
    /// Applications' registry keys that were to be carried and are not in the
    /// backup, because they had gone or could not be read when it was made.
    settings_left_out: Vec<String>,
    totals: Totals,
}

/// What the new PC shows while it waits for the old one.
#[derive(Debug, Clone, Serialize)]
pub struct Receiving {
    /// The code to type on the old PC.
    code: String,
    /// This PC's addresses, for typing on the old PC if it does not find this one.
    addresses: Vec<String>,
    /// True once the old PC has connected with the right code. It then counts
    /// what it will send, which can take minutes, before anything arrives.
    connected: bool,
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
    /// True if the backup has a list of applications at all.
    applications_listed: bool,
    /// What putting the applications' registry settings back did, if the backup
    /// had any and they belonged here.
    application_settings: Option<application_settings::Carried>,
    /// Why those settings were not put back, when they were not.
    application_settings_note: Option<String>,
    /// True if the desktop picture from the backup is now this PC's.
    desktop_picture: bool,
    /// Why the desktop picture could not be set, when it could not.
    desktop_picture_error: Option<String>,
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
    /// True while a finished backup is read back from the drive to check it.
    checking: bool,
    /// Bytes the job expects to handle, or 0 if that is not known.
    total_bytes: u64,
    /// Set while this PC waits to receive, and until the transfer ends.
    receiving: Option<Receiving>,
    /// What the arriving backup holds, once the old PC has connected.
    incoming: Option<BackupInfo>,
    /// True while the arriving backup waits for the user to choose what to put back.
    choosing: bool,
    /// Why the job failed, when it did.
    message: String,
    backup: Option<BackupDone>,
    restore: Option<RestoreDone>,
    /// Where the finished job's report was saved, once it has been.
    #[serde(skip)]
    report_file: Option<String>,
    /// The app's log, or empty if it has none. Filled in when the status is asked for.
    log: String,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(Mutex::default);
static CANCEL: AtomicBool = AtomicBool::new(false);
/// Ends the running job's connection to the other PC, if it has one. Without
/// it a job that is waiting for the other PC would not notice being cancelled.
static CONNECTION: LazyLock<Mutex<Option<transfer::Stopper>>> = LazyLock::new(Mutex::default);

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

/// Why a job ended without finishing.
enum Stopped {
    Cancelled,
    Failed(String),
}

impl From<backup::Error> for Stopped {
    fn from(error: backup::Error) -> Self {
        match error {
            backup::Error::Cancelled => Self::Cancelled,
            other => Self::Failed(other.to_string()),
        }
    }
}

impl From<transfer::Error> for Stopped {
    fn from(error: transfer::Error) -> Self {
        match error {
            transfer::Error::Cancelled | transfer::Error::Backup(backup::Error::Cancelled) => {
                Self::Cancelled
            }
            other => Self::Failed(other.to_string()),
        }
    }
}

impl From<std::io::Error> for Stopped {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

fn cancelled() -> bool {
    CANCEL.load(Ordering::Relaxed)
}

fn yes_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

/// What a finished backup made, as one line of the log.
fn backup_summary(done: &BackupDone) -> String {
    let totals = &done.totals;
    let mut line = format!(
        "{} files in {} folders, {} bytes, {} skipped.",
        totals.files, totals.directories, totals.bytes, totals.skipped
    );
    match &done.sent_to {
        Some(pc) => line.push_str(&format!(" Sent to {pc}.")),
        None => line.push_str(&format!(
            " Saved to {}. Encrypted: {}. Read back and found whole: {}.",
            done.folder,
            yes_no(done.protected),
            yes_no(done.checked)
        )),
    }
    line.push_str(&format!(" Snapshot: {}.", yes_no(done.snapshot)));
    if !done.snapshot_note.is_empty() {
        line.push_str(&format!(" {}", done.snapshot_note));
    }
    if !done.settings_left_out.is_empty() {
        line.push_str(&format!(
            " Application settings not read: {}.",
            done.settings_left_out.join(", ")
        ));
    }
    line
}

/// What a finished restore did, as one line of the log.
fn restore_summary(done: &RestoreDone) -> String {
    let report = &done.report;
    let settings = match (&done.settings, &done.settings_error) {
        (Some(carried), _) => {
            let outcome = match carried.status {
                preference_restore::Status::Applied => "applied",
                preference_restore::Status::NoChanges => "nothing written",
                preference_restore::Status::RolledBack => "a write failed and all were put back",
                preference_restore::Status::RecoveryRequired => {
                    "a write failed and not all could be put back"
                }
            };
            format!(
                "{outcome}, {} differed, {} the same, {} to set by hand. {}",
                carried.changed.len(),
                carried.same,
                carried.by_hand.len(),
                carried.detail
            )
        }
        (None, Some(error)) => format!("not applied. {error}"),
        (None, None) => "none applied".into(),
    };
    let picture = match (&done.desktop_picture_error, done.desktop_picture) {
        (Some(error), _) => format!("not set. {error}"),
        (None, true) => "set".into(),
        (None, false) => "none set".into(),
    };
    let registry = match (&done.application_settings, &done.application_settings_note) {
        (Some(carried), _) => format!(
            "{} values written, {} kept, {} failed",
            carried.written, carried.kept, carried.failed
        ),
        (None, Some(note)) => format!("not put back. {note}"),
        (None, None) => "none put back".into(),
    };
    format!(
        "{} files in {} folders, {} bytes, {} already here and kept, {} not restored. \
         Windows settings: {} Desktop picture: {picture}. Application settings: {registry}. \
         Applications to install again: {}.",
        report.files,
        report.directories,
        report.bytes,
        report.kept,
        report.skipped,
        // The detail may be empty, and may or may not end its own sentence.
        format_args!("{}.", settings.trim_end().trim_end_matches('.')),
        done.reinstall.len()
    )
}

/// How a job ended, as the log says it.
fn outcome(result: &Result<Finished, Stopped>) -> String {
    match result {
        Ok(Finished::Backup(done)) => format!("finished. {}", backup_summary(done)),
        Ok(Finished::Restore(done)) => format!("finished. {}", restore_summary(done)),
        Err(Stopped::Cancelled) => "stopped by the user.".into(),
        Err(Stopped::Failed(message)) => format!("did not finish. {message}"),
    }
}

/// Starts the log in `folder` and notes which app, on which Windows, is running.
pub fn open_log(folder: &Path) {
    // Without a log the app works as before; the status then names none.
    if log::open(folder).is_err() {
        return;
    }
    #[cfg(windows)]
    let build = settings::windows_build().map_or_else(|_| "unknown".into(), |n| n.to_string());
    #[cfg(not(windows))]
    let build = "none";
    log::line(&format!(
        "Migrasoft {} started. Windows build: {build}. Administrator: {}.",
        env!("CARGO_PKG_VERSION"),
        yes_no(elevated())
    ));
}

/// Marks the one job as running, or refuses if one already is.
fn claim(first: Status) -> CommandResult<()> {
    let mut status = status();
    if status.state == State::Running {
        return Err("A backup or restore is already running.".into());
    }
    *status = Status {
        state: State::Running,
        ..first
    };
    CANCEL.store(false, Ordering::Relaxed);
    Ok(())
}

/// Starts `work` as the one running job. `what` names it in the log, such as
/// "Backup to E:\".
fn start(
    what: String,
    first: Status,
    work: impl FnOnce() -> Result<Finished, Stopped> + Send + 'static,
) -> CommandResult<()> {
    claim(first)?;
    log::line(&format!("{what}: started."));
    std::thread::spawn(move || {
        // A fault in the job must end the job, not leave it "running" for ever.
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
                Err(Stopped::Failed(
                    "Migrasoft ran into a fault and stopped. Nothing more was changed.".into(),
                ))
            });
        *locked(&CONNECTION) = None;
        // Cancelling a job that waits for the other PC ends its connection, which
        // the job sees as a failed connection.
        let result = match result {
            Err(Stopped::Failed(_)) if cancelled() => Err(Stopped::Cancelled),
            other => other,
        };
        log::line(&format!("{what}: {}", outcome(&result)));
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
            Err(Stopped::Cancelled) => status.state = State::Cancelled,
            Err(Stopped::Failed(message)) => {
                status.state = State::Failed;
                status.message = message;
            }
        }
        status.current.clear();
        status.measuring = false;
        status.checking = false;
        status.choosing = false;
    });
    Ok(())
}

#[tauri::command]
pub fn wizard_status() -> Status {
    let mut status = status().clone();
    status.log = log::file();
    status
}

#[tauri::command]
pub fn wizard_cancel() {
    CANCEL.store(true, Ordering::Relaxed);
    if let Some(connection) = locked(&CONNECTION).as_ref() {
        connection.stop();
    }
}

/// Makes the job's connection the one that cancelling ends. Fails if the job
/// was cancelled before the connection existed.
fn cancel_ends(connection: std::io::Result<transfer::Stopper>) -> Result<(), Stopped> {
    *locked(&CONNECTION) = Some(connection?);
    if cancelled() {
        return Err(Stopped::Cancelled);
    }
    Ok(())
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

/// True if restarting as administrator keeps the app this user's: see
/// `CurrentIdentity::can_elevate`.
fn can_elevate() -> bool {
    #[cfg(windows)]
    {
        migrasoft_winfs::current_identity().is_ok_and(|identity| identity.can_elevate)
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
    /// True if the app can restart with those rights and still be this user's.
    can_elevate: bool,
    profiles: Vec<Profile>,
}

#[tauri::command]
pub async fn wizard_overview() -> CommandResult<Overview> {
    tauri::async_runtime::spawn_blocking(|| Overview {
        computer: computer(),
        elevated: elevated(),
        can_elevate: can_elevate(),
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
        let chosen = chosen_profiles(&profiles)?;
        let folders: Vec<PathBuf> = chosen.iter().map(|p| PathBuf::from(&p.path)).collect();
        let mut applications = applications::with_data(applications::installed(), &folders);
        // The registry that can be read is the signed-in user's, so settings
        // kept there are carried when that user's profile is.
        if chosen.iter().any(|profile| profile.current) {
            application_settings::find(&mut applications);
        }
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
        // A picture that cannot be carried is listed for the user to set again.
        let picture = desktop_picture::capture();
        let carried = matches!(picture, Ok(Some(_)));
        let picture = match picture {
            Ok(None) => None,
            _ => Some(SettingRow {
                label: "Desktop picture".into(),
                applied: carried,
            }),
        };
        Ok(settings::RULES
            .iter()
            .filter(|rule| snapshot.values.contains_key(rule.id))
            // How a picture is fitted is of no use without the picture.
            .filter(|rule| carried || !settings::fits_picture(rule))
            .map(|rule| SettingRow {
                label: rule.label.into(),
                applied: settings::writable(rule),
            })
            .chain(picture)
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

/// `created`, in seconds since 1970-01-01 UTC, as the same count by a clock
/// that is `east` seconds ahead of UTC.
fn local(created: u64, east: i64) -> u64 {
    created.saturating_add_signed(east)
}

/// A name for a new backup folder in `destination` that is not taken, dated
/// by this PC's clock.
fn free_name(destination: &Path, created: u64) -> CommandResult<String> {
    let east = migrasoft_winfs::local_time::seconds_east_of_utc();
    let base = job::backup_name(&computer(), local(created, east));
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

/// What to back up, and the applications' registry keys that were asked for
/// and cannot be in it.
fn plan(request: &BackupRequest, created: u64) -> CommandResult<(Plan, Vec<String>)> {
    let mut app_data: Vec<Vec<String>> = request
        .applications
        .iter()
        .flat_map(|a| a.data.iter().cloned())
        .chain(request.other_data.iter().cloned())
        .collect();
    app_data.sort();
    app_data.dedup();
    let profiles = chosen_profiles(&request.profiles)?;
    let signed_in = profiles
        .iter()
        .find(|profile| profile.current)
        .map(|profile| profile.path.clone());
    let mut sources: Vec<Source> = profiles
        .into_iter()
        .map(|profile| Source {
            kind: RootKind::Profile,
            label: profile.name,
            path: PathBuf::from(profile.path),
            app_data: app_data.clone(),
            read_from: None,
        })
        .collect();
    for folder in &request.folders {
        let path = PathBuf::from(folder);
        if !path.is_absolute() || !path.is_dir() {
            return Err(format!("{folder} is not a folder on this PC."));
        }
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
            read_from: None,
        });
    }
    let mut documents = Vec::new();
    let mut settings_left_out = Vec::new();
    if !request.applications.is_empty() {
        documents.push(Document {
            name: applications::DOCUMENT.into(),
            bytes: applications::to_document(&request.applications),
        });
        // Their settings in the registry, which is the signed-in user's.
        if let Some(profile) = &signed_in {
            let captured =
                application_settings::capture(&request.applications, profile).map_err(text)?;
            settings_left_out = captured.left_out;
            if let Some(bytes) = captured.document {
                documents.push(Document {
                    name: application_settings::DOCUMENT.into(),
                    bytes,
                });
            }
        }
    }
    if request.settings {
        let snapshot = settings::capture().map_err(text)?;
        documents.push(Document {
            name: preference_restore::DOCUMENT.into(),
            bytes: preference_restore::to_document(&snapshot).map_err(text)?,
        });
        // One that cannot be carried was listed at the settings step as by hand.
        if let Ok(Some(bytes)) = desktop_picture::capture() {
            documents.push(Document {
                name: desktop_picture::DOCUMENT.into(),
                bytes,
            });
        }
    }
    apart(&sources)?;
    let plan = Plan {
        computer: computer(),
        created,
        sources,
        documents,
        expected: backup::Size::default(),
    };
    Ok((plan, settings_left_out))
}

/// A folder as Windows resolves it, for telling whether one is inside another.
fn resolved(path: &Path) -> CommandResult<PathBuf> {
    fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Refuses a folder chosen twice or inside another chosen folder, naming both:
/// its files would be in the backup twice.
fn apart(sources: &[Source]) -> CommandResult<()> {
    let places = sources
        .iter()
        .map(|source| resolved(&source.path))
        .collect::<CommandResult<Vec<_>>>()?;
    for (index, inner) in places.iter().enumerate() {
        for (other, outer) in places.iter().enumerate() {
            if index != other && inner.starts_with(outer) && (inner != outer || index > other) {
                return Err(if inner == outer {
                    format!("{} was chosen twice.", sources[index].path.display())
                } else {
                    format!(
                        "{} is inside {}, which is already being backed up. Remove one of them.",
                        sources[index].path.display(),
                        sources[other].path.display()
                    )
                });
            }
        }
    }
    Ok(())
}

/// The shortest password a backup may be protected with.
const MIN_PASSWORD: usize = 8;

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

/// The file system of the drive `destination` is on, such as "NTFS" or "FAT32",
/// or nothing if Windows does not say.
fn file_system(destination: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        migrasoft_winfs::drives::file_system(destination).ok()
    }
    #[cfg(not(windows))]
    {
        let _ = destination;
        None
    }
}

/// Points the plan at a Windows snapshot of its folders, if one can be taken,
/// so that files in use are read too. The snapshot lasts as long as the value
/// returned; the text says why there is none.
#[cfg(windows)]
fn snapshot_for(plan: &mut Plan) -> (Option<migrasoft_winfs::snapshot::Snapshot>, String) {
    if plan.sources.is_empty() {
        return (None, String::new());
    }
    if !elevated() {
        return (None, "Migrasoft was not started as administrator.".into());
    }
    let folders: Vec<PathBuf> = plan.sources.iter().map(|s| s.path.clone()).collect();
    let taken = std::env::current_exe().and_then(|app| {
        migrasoft_winfs::snapshot::Snapshot::take(&app, &folders, &|| !cancelled())
    });
    match taken {
        Ok(snapshot) => {
            // A folder on a drive that cannot be snapshotted comes back as it
            // is, and is read where it lives.
            let mut live = Vec::new();
            for (source, inside) in plan.sources.iter_mut().zip(snapshot.folders()) {
                if *inside == source.path {
                    live.push(source.label.clone());
                } else {
                    source.read_from = Some(inside.clone());
                }
            }
            let note = if live.is_empty() {
                String::new()
            } else {
                format!(
                    "Not {}: Windows cannot snapshot the drive it is on, so a file open in another program there was skipped.",
                    live.join(", ")
                )
            };
            (Some(snapshot), note)
        }
        Err(error) => (None, error.to_string()),
    }
}

#[cfg(not(windows))]
fn snapshot_for(_: &mut Plan) -> (Option<()>, String) {
    (None, "Snapshots are a Windows feature.".into())
}

/// Removes the snapshot and says whether one was used. Fails if it did not
/// last as long as the backup: everything read after it ended was missing, and
/// only listed as skipped.
#[cfg(windows)]
fn snapshot_held(snapshot: Option<migrasoft_winfs::snapshot::Snapshot>) -> Result<bool, Stopped> {
    let Some(snapshot) = snapshot else {
        return Ok(false);
    };
    snapshot.finish().map(|()| true).map_err(|error| {
        Stopped::Failed(format!(
            "The Windows snapshot ended before the backup did, so files would be missing from it ({error}). \
             Nothing was kept. Start the backup again."
        ))
    })
}

#[cfg(not(windows))]
fn snapshot_held(_: Option<()>) -> Result<bool, Stopped> {
    Ok(false)
}

fn root_names(plan: &Plan) -> Vec<String> {
    plan.sources.iter().map(|s| s.label.clone()).collect()
}

/// Counts what the plan will carry, for the progress total and the room check.
fn measure(plan: &mut Plan) -> backup::Result<()> {
    status().measuring = true;
    let measured = plan.measure(&mut || !cancelled());
    let mut status = status();
    status.measuring = false;
    plan.expected = measured?;
    status.total_bytes = plan.expected.bytes;
    Ok(())
}

/// A PC found waiting to receive.
#[derive(Debug, Serialize)]
pub struct FoundPc {
    name: String,
    address: String,
}

#[tauri::command]
pub async fn wizard_find_pcs() -> CommandResult<Vec<FoundPc>> {
    tauri::async_runtime::spawn_blocking(|| {
        transfer::find(std::time::Duration::from_millis(1500))
            .into_iter()
            .map(|found| FoundPc {
                name: found.name,
                address: found.address.to_string(),
            })
            .collect()
    })
    .await
    .map_err(text)
}

/// An address as typed or as found: `192.168.1.20` or `192.168.1.20:47474`.
fn pc_address(typed: &str) -> CommandResult<std::net::SocketAddrV4> {
    let typed = typed.trim();
    typed
        .parse()
        .or_else(|_| {
            typed
                .parse()
                .map(|ip| std::net::SocketAddrV4::new(ip, transfer::PORT))
        })
        .map_err(|_| {
            "Enter the new PC's address as it is shown there, such as 192.168.1.20.".into()
        })
}

/// Sends a backup to the PC at `address` that shows `code`.
#[tauri::command]
pub fn wizard_start_send(
    request: BackupRequest,
    address: String,
    code: String,
) -> CommandResult<()> {
    let (mut plan, settings_left_out) = plan(&request, now())?;
    let address = pc_address(&address)?;
    let code =
        transfer::tidy_code(&code).ok_or("The code is the eight digits shown on the new PC.")?;
    start(
        format!("Backup sent to {}", address.ip()),
        Status::default(),
        move || {
            // Connect first: a wrong code is found out in a moment, not after counting.
            // The new PC waits, for as long as the counting takes, for the backup to start.
            let outgoing = transfer::connect(address, &code, &|| !cancelled())?;
            cancel_ends(outgoing.stopper())?;
            let (snapshot, snapshot_note) = snapshot_for(&mut plan);
            measure(&mut plan)?;
            let protection = Protection::Key(outgoing.key());
            let totals = plan.run(outgoing.sink()?, &protection, &mut report)?;
            // Checked before the old PC waits to hear that this was everything.
            let from_snapshot = snapshot_held(snapshot)?;
            outgoing.finish()?;
            Ok(Finished::Backup(BackupDone {
                folder: String::new(),
                sent_to: Some(address.ip().to_string()),
                snapshot: from_snapshot,
                snapshot_note,
                protected: true,
                checked: false,
                roots: root_names(&plan),
                settings_left_out,
                totals,
            }))
        },
    )
}

#[tauri::command]
pub fn wizard_start_backup(request: BackupRequest) -> CommandResult<()> {
    let created = now();
    let (mut plan, settings_left_out) = plan(&request, created)?;
    let destination = PathBuf::from(&request.destination);
    if !destination.is_dir() {
        return Err("The destination is not a drive or folder that can be written to.".into());
    }
    let inside = resolved(&destination)?;
    for source in &plan.sources {
        if inside.starts_with(resolved(&source.path)?) {
            return Err(format!(
                "The backup cannot be written inside {}, which is being backed up. Choose another drive.",
                source.path.display()
            ));
        }
    }
    let name = free_name(&destination, created)?;
    let password = request
        .password
        .filter(|password| !password.is_empty())
        .map(Zeroizing::new);
    if password
        .as_ref()
        .is_some_and(|password| password.chars().count() < MIN_PASSWORD)
    {
        return Err(format!(
            "Use a password of at least {MIN_PASSWORD} characters."
        ));
    }
    start(
        format!("Backup to {}", destination.display()),
        Status::default(),
        move || {
            let protection = match &password {
                Some(password) => Protection::Password(password.as_bytes()),
                None => Protection::None,
            };
            let (snapshot, snapshot_note) = snapshot_for(&mut plan);
            // Count first: it gives the progress its total, and a backup that will not
            // fit is refused before anything is written.
            measure(&mut plan)?;
            if let Some(free) = free_space(&destination) {
                job::check_room(plan.expected, free)?;
            }
            // One file on NTFS and exFAT; parts that a FAT drive can hold anywhere else.
            let part_bytes = job::part_bytes(file_system(&destination).as_deref());
            let (folder, totals) =
                plan.run_to_folder(&destination, &name, part_bytes, &protection, &mut report)?;
            let from_snapshot = snapshot_held(snapshot).inspect_err(|_| {
                // A backup with files missing must not look like a whole one.
                let _ = job::remove_parts(&folder);
            })?;
            let checked = read_back(&folder, password_bytes(&password), &totals)?;
            Ok(Finished::Backup(BackupDone {
                folder: folder.display().to_string(),
                sent_to: None,
                snapshot: from_snapshot,
                snapshot_note,
                protected: password.is_some(),
                checked,
                roots: root_names(&plan),
                settings_left_out,
                totals,
            }))
        },
    )
}

/// Reads a backup that has just been written back from its drive. Returns true
/// if it is whole and false if the user skipped the check. A backup the drive
/// does not give back as written is removed: it could not be restored.
fn read_back(folder: &Path, password: Option<&[u8]>, written: &Totals) -> Result<bool, Stopped> {
    {
        let mut status = status();
        status.checking = true;
        status.files = 0;
        status.bytes = 0;
        status.total_bytes = written.bytes;
    }
    match job::check_folder(folder, password, written, &mut report) {
        Ok(()) => Ok(true),
        // Stopping here skips the check and keeps the backup, which is complete.
        Err(backup::Error::Cancelled) => {
            CANCEL.store(false, Ordering::Relaxed);
            Ok(false)
        }
        Err(error) => {
            let _ = job::remove_parts(folder);
            Err(Stopped::Failed(format!(
                "The backup was written, but the drive did not give it back whole: {error} \
                 It was removed. Try again, and if it happens again use another drive."
            )))
        }
    }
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
            // A name ending in ".partial" is a backup that never finished.
            if !name.starts_with(BACKUP_NAME_PREFIX)
                || name.ends_with(".partial")
                || !path.join(FIRST_PART).is_file()
            {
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

#[derive(Debug, Clone, Serialize)]
pub struct RootInfo {
    kind: RootKind,
    label: String,
    /// Where the folder was on the old PC.
    origin: String,
}

/// What a backup holds, for the restore screens.
#[derive(Debug, Clone, Serialize)]
pub struct BackupInfo {
    computer: String,
    /// Seconds since 1970-01-01 UTC.
    created: u64,
    /// How many bytes of files the backup was counted to hold when it was made.
    bytes: u64,
    roots: Vec<RootInfo>,
    applications: Vec<Application>,
    /// How many settings the backup holds, if any.
    settings: Option<usize>,
    /// Why the settings the backup holds cannot be applied, when it holds
    /// some that this app does not read.
    settings_error: Option<String>,
}

fn password_bytes(password: &Option<Zeroizing<String>>) -> Option<&[u8]> {
    password.as_ref().map(|p| p.as_bytes())
}

fn secret(password: Option<String>) -> Option<Zeroizing<String>> {
    password.filter(|p| !p.is_empty()).map(Zeroizing::new)
}

/// The Windows settings among `documents` as they will be applied, and
/// whether the desktop picture comes with them. How a picture is fitted to the
/// screen goes with the picture: without it, this PC keeps its own and its fit.
fn settings_to_apply(
    documents: &[Document],
) -> Option<std::io::Result<(settings::Snapshot, bool)>> {
    let document = |name: &str| documents.iter().find(|d| d.name == name);
    let has_picture = document(desktop_picture::DOCUMENT).is_some();
    document(preference_restore::DOCUMENT).map(|saved| {
        let snapshot = preference_restore::from_document(&saved.bytes)?;
        Ok(if has_picture {
            (snapshot, true)
        } else {
            (snapshot.without_picture_fit(), false)
        })
    })
}

/// What a backup's description and documents say it holds.
fn backup_info(begin: backup::Begin, documents: &[Document]) -> BackupInfo {
    let document = |name: &str| documents.iter().find(|d| d.name == name);
    let settings = settings_to_apply(documents);
    BackupInfo {
        computer: begin.computer,
        created: begin.created,
        bytes: begin.expected.bytes,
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
        settings: settings
            .as_ref()
            .and_then(|read| read.as_ref().ok())
            // The picture counts as a setting, as it did when the backup was made.
            .map(|(snapshot, picture)| snapshot.values.len() + usize::from(*picture)),
        settings_error: settings
            .and_then(Result::err)
            .map(|error| error.to_string()),
    }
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
        Ok(backup_info(begin, &documents))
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
    /// What to do with application data that is already on this PC.
    replace_application_data: bool,
    settings: bool,
}

/// What to do with a file that is already on this PC: one answer for the
/// user's own files, another for application data.
#[derive(Debug, Clone, Copy)]
struct IfThere {
    files: Existing,
    application_data: Existing,
}

impl IfThere {
    fn new(replace_files: bool, replace_application_data: bool) -> Self {
        let existing = |replace| {
            if replace {
                Existing::Replace
            } else {
                Existing::Keep
            }
        };
        Self {
            files: existing(replace_files),
            application_data: existing(replace_application_data),
        }
    }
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
    // Two things put into one folder would be mixed together, and where both
    // hold a file of the same name only one of the two would survive.
    for (index, target) in targets.iter().enumerate() {
        let Some(target) = target else { continue };
        if let Some(other) = targets[..index].iter().position(|earlier| {
            earlier
                .as_ref()
                .is_some_and(|e| e.eq_ignore_ascii_case(target))
        }) {
            return Err(format!(
                "{} and {} would both be put into {target}. Choose a different place for one of them.",
                roots[other].label, roots[index].label
            ));
        }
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

/// True if the registry settings read for the profile at `old_profile` on the
/// old PC belong to the signed-in user of this PC, whose profile is `mine`:
/// that is, if that profile is being put into this one. Put anywhere else, or
/// left out, its applications' settings are not this user's to have.
fn settings_belong_here(
    roots: &[backup::Root],
    targets: &[Option<PathBuf>],
    old_profile: &str,
    mine: Option<&Path>,
) -> bool {
    let Some(mine) = mine else {
        return false;
    };
    roots.iter().zip(targets).any(|(root, target)| {
        root.kind == RootKind::Profile
            && root.origin.eq_ignore_ascii_case(old_profile)
            && target
                .as_deref()
                .is_some_and(|target| target.as_os_str().eq_ignore_ascii_case(mine.as_os_str()))
    })
}

/// Puts back the rest of an open backup, then applies its settings and works out
/// what to install again. `documents` are the ones already read from it.
fn restore_from<S: backup::Source>(
    reader: &mut backup::BackupReader<S>,
    documents: Vec<Document>,
    targets: &[Option<PathBuf>],
    if_there: IfThere,
    apply_settings: bool,
) -> backup::Result<RestoreDone> {
    let mut documents = documents;
    let mut keep = |name: &str, bytes: &[u8]| {
        documents.push(Document {
            name: name.to_owned(),
            bytes: bytes.to_vec(),
        });
    };
    let target = |root: u32| targets.get(root as usize).cloned().flatten();
    // A profile's application data is what lies in its AppData folder.
    let roots = reader.begin().roots.clone();
    let profiles: Vec<bool> = roots
        .iter()
        .map(|root| root.kind == RootKind::Profile)
        .collect();
    let existing = |entry: &backup::Entry| {
        let in_profile = profiles.get(entry.root as usize).copied().unwrap_or(false);
        if in_profile && entry.path[0].eq_ignore_ascii_case("AppData") {
            if_there.application_data
        } else {
            if_there.files
        }
    };
    let report = backup::restore_with(reader, &target, &existing, &mut keep, &mut report)?;

    let document = |name: &str| documents.iter().find(|d| d.name == name);
    let applied = settings_to_apply(&documents)
        .filter(|_| apply_settings)
        .map(|read| read.and_then(|(snapshot, _)| preference_restore::carry_settings(&snapshot)));
    let (settings, settings_error) = match applied {
        Some(Ok(carried)) => (Some(carried), None),
        Some(Err(error)) => (None, Some(error.to_string())),
        None => (None, None),
    };
    // The picture after the settings, which say how it is fitted to the screen.
    let picture = document(desktop_picture::DOCUMENT)
        .filter(|_| apply_settings)
        .map(|saved| {
            let kept_in = std::env::var_os("LOCALAPPDATA")
                .map(|folder| PathBuf::from(folder).join("Migrasoft"))
                .ok_or_else(|| std::io::Error::other("this user's data folder was not found"))?;
            desktop_picture::carry(&saved.bytes, &kept_in)
        });
    let registry = document(application_settings::DOCUMENT).map(|saved| {
        let old_profile = application_settings::profile_of(&saved.bytes)?;
        let mine = profiles::list()
            .into_iter()
            .find(|profile| profile.current)
            .map(|profile| PathBuf::from(profile.path));
        let Some(mine) = mine.filter(|mine| {
            settings_belong_here(&roots, targets, &old_profile, Some(mine.as_path()))
        }) else {
            return Ok(None);
        };
        let replace = if_there.application_data == Existing::Replace;
        application_settings::carry(&saved.bytes, replace, &mine.to_string_lossy()).map(Some)
    });
    let (application_settings, application_settings_note) = match registry {
        None => (None, None),
        Some(Ok(Some(carried))) => (Some(carried), None),
        Some(Ok(None)) => (
            None,
            Some("They belong with a profile from the old PC that was not put into yours.".into()),
        ),
        Some(Err(error)) => (None, Some(error.to_string())),
    };
    let here = applications::installed();
    let reinstall = document(applications::DOCUMENT)
        .and_then(|saved| applications::from_document(&saved.bytes))
        .map(|saved| {
            applications::to_reinstall(&saved, &here)
                .into_iter()
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Ok(RestoreDone {
        report,
        settings,
        settings_error,
        reinstall,
        applications_listed: document(applications::DOCUMENT).is_some(),
        application_settings,
        application_settings_note,
        desktop_picture: matches!(picture, Some(Ok(()))),
        desktop_picture_error: picture.and_then(Result::err).map(|e| e.to_string()),
    })
}

const BACKUP_REPORT: &str = "Migrasoft backup report";
const RESTORE_REPORT: &str = "Migrasoft restore report";

/// One report is saved at a time, so that two askers cannot each write one.
static SAVING: Mutex<()> = Mutex::new(());

/// Saves the finished backup's or restore's report, worded by the interface,
/// as a text file in `folder` and returns the file. Asked again about the same
/// job, it returns the same file and writes nothing.
fn save_report(folder: &Path, report: &str) -> CommandResult<String> {
    use std::io::Write;
    let _one_at_a_time = locked(&SAVING);
    // The status is only looked at and noted in, never held while the file is
    // written: a desktop on a slow drive must not stop the window from asking
    // how the job is doing.
    let (name, saved) = {
        let status = status();
        if status.state != State::Done {
            return Err("No backup or restore has finished, so there is nothing to save.".into());
        }
        let name = if status.restoring {
            RESTORE_REPORT
        } else {
            BACKUP_REPORT
        };
        (name, status.report_file.clone())
    };
    if let Some(saved) = saved {
        return Ok(saved);
    }
    // Windows' own line ends, for whatever the user opens the file with.
    let report = report.replace("\r\n", "\n").replace('\n', "\r\n");
    for n in 1..100 {
        let name = if n == 1 {
            format!("{name}.txt")
        } else {
            format!("{name} ({n}).txt")
        };
        let path = folder.join(name);
        // Never over a file that is already there: an earlier report is as much
        // worth keeping as this one.
        let mut file = match fs::File::options().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(text(error)),
        };
        if let Err(error) = file.write_all(report.as_bytes()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(text(error));
        }
        let saved = path.display().to_string();
        let mut status = status();
        // Not noted against a job that started while the file was written.
        if status.state == State::Done {
            status.report_file = Some(saved.clone());
        }
        return Ok(saved);
    }
    Err(format!(
        "There are too many reports named {name} in {}.",
        folder.display()
    ))
}

/// Saves the finished backup's or restore's report to the signed-in user's desktop.
#[tauri::command]
pub async fn wizard_save_report(app: tauri::AppHandle, report: String) -> CommandResult<String> {
    use tauri::Manager;
    let desktop = app.path().desktop_dir().map_err(text)?;
    tauri::async_runtime::spawn_blocking(move || save_report(&desktop, &report))
        .await
        .map_err(text)?
}

/// Lets the user choose a folder in the Windows folder picker, over the app's
/// window. Nothing if they cancel.
#[tauri::command]
pub async fn wizard_choose_folder(window: tauri::WebviewWindow) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        window
            .dialog()
            .file()
            .set_parent(&window)
            .blocking_pick_folder()
            .map(|folder| folder.into_path().map_err(text))
            .transpose()
            .map(|chosen| chosen.map(|path| path.display().to_string()))
    })
    .await
    .map_err(text)?
}

#[tauri::command]
pub async fn wizard_start_restore(request: RestoreRequest) -> CommandResult<()> {
    // Opening a protected backup takes a moment of hard work for its key.
    tauri::async_runtime::spawn_blocking(move || start_restore(request))
        .await
        .map_err(text)?
}

fn start_restore(request: RestoreRequest) -> CommandResult<()> {
    let password = secret(request.password);
    let folder = PathBuf::from(&request.folder);
    let roots = job::open_folder(&folder, password_bytes(&password))
        .map_err(text)?
        .begin()
        .roots
        .clone();
    let targets = restore_targets(&roots, &request.targets)?;
    let first = Status {
        restoring: true,
        ..Status::default()
    };
    start(
        format!("Restore from {}", folder.display()),
        first,
        move || {
            let mut reader = job::open_folder(&folder, password_bytes(&password))?;
            status().total_bytes = reader.begin().expected.bytes;
            let done = restore_from(
                &mut reader,
                Vec::new(),
                &targets,
                IfThere::new(request.replace_existing, request.replace_application_data),
                request.settings,
            )?;
            Ok(Finished::Restore(Box::new(done)))
        },
    )
}

/// What the user chose to do with an arriving backup.
struct Choice {
    targets: Vec<Option<PathBuf>>,
    if_there: IfThere,
    settings: bool,
}

/// The top-level folders of the arriving backup, while it waits for a choice.
static ARRIVING: LazyLock<Mutex<Option<Vec<backup::Root>>>> = LazyLock::new(Mutex::default);
static CHOICE: LazyLock<Mutex<Option<Choice>>> = LazyLock::new(Mutex::default);

fn locked<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// This PC's addresses on private networks and cable links, for the user to read out.
fn own_addresses() -> Vec<String> {
    migrasoft_core::network::addresses()
        .map(|addresses| {
            addresses
                .into_iter()
                // Every address but this PC's own loopback: the old PC accepts any on its networks.
                .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
                .map(|ip| ip.to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Waits for the old PC, shows what it is sending, waits for the user's choice
/// and restores straight from the connection.
fn receive(listener: transfer::Listener, code: &str) -> Result<Finished, Stopped> {
    let incoming = listener.accept(code, &|| !cancelled())?;
    // One transfer per code: nobody else is answered from here on.
    drop(listener);
    cancel_ends(incoming.stopper())?;
    if let Some(receiving) = status().receiving.as_mut() {
        receiving.connected = true;
    }
    let mut reader = incoming.reader()?;
    let documents = job::leading_documents(&mut reader)?;
    let begin = reader.begin().clone();
    *locked(&ARRIVING) = Some(begin.roots.clone());
    {
        let mut status = status();
        status.total_bytes = begin.expected.bytes;
        status.incoming = Some(backup_info(begin, &documents));
        status.choosing = true;
    }
    let choice = loop {
        if cancelled() {
            return Err(Stopped::Cancelled);
        }
        if let Some(choice) = locked(&CHOICE).take() {
            break choice;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    status().choosing = false;
    let done = restore_from(
        &mut reader,
        documents,
        &choice.targets,
        choice.if_there,
        choice.settings,
    )?;
    // Everything is restored whether or not the old PC hears of it: if it has
    // gone, that is its user's to see there, and no reason to call this a failure.
    let _ = incoming.acknowledge();
    Ok(Finished::Restore(Box::new(done)))
}

/// Starts waiting on `listener` for a backup from another PC. The status then
/// carries the code to type there.
fn start_receive(listener: transfer::Listener) -> CommandResult<()> {
    let code = transfer::new_code().map_err(text)?;
    let first = Status {
        restoring: true,
        receiving: Some(Receiving {
            code: code.clone(),
            addresses: own_addresses(),
            connected: false,
        }),
        ..Status::default()
    };
    start("Restore from another PC".into(), first, move || {
        // Cleared here, once this is the running job, so that a start that is
        // refused cannot disturb a transfer that is already waiting.
        *locked(&ARRIVING) = None;
        *locked(&CHOICE) = None;
        let result = receive(listener, &code);
        *locked(&ARRIVING) = None;
        *locked(&CHOICE) = None;
        result
    })
}

#[tauri::command]
pub fn wizard_start_receive() -> CommandResult<()> {
    let listener = transfer::Listener::open(&computer())
        .map_err(|error| format!("This PC could not start listening for the old PC: {error}"))?;
    start_receive(listener)
}

#[derive(Debug, Deserialize)]
pub struct ReceiveRequest {
    targets: Vec<Option<String>>,
    replace_existing: bool,
    replace_application_data: bool,
    settings: bool,
}

/// Says what to do with the backup that is arriving, so that it is put back.
#[tauri::command]
pub fn wizard_continue_receive(request: ReceiveRequest) -> CommandResult<()> {
    let roots = locked(&ARRIVING)
        .clone()
        .ok_or("No backup is arriving from another PC.")?;
    let targets = restore_targets(&roots, &request.targets)?;
    *locked(&CHOICE) = Some(Choice {
        targets,
        if_there: IfThere::new(request.replace_existing, request.replace_application_data),
        settings: request.settings,
    });
    Ok(())
}

/// Starts a copy of the app with administrator rights and closes this one.
/// Returns false if the user answered No at the Windows prompt.
#[tauri::command]
pub fn wizard_restart_as_administrator(app: tauri::AppHandle) -> CommandResult<bool> {
    #[cfg(windows)]
    {
        use migrasoft_winfs::elevate::{AFTER_ARGUMENT, Restart, restart_elevated};
        if !can_elevate() {
            return Err(
                "Sign in to Windows as an administrator and start Migrasoft there. \
                 Restarting from this account would run it as a different person."
                    .into(),
            );
        }
        // The new copy waits for this one to close before it opens its window.
        let after = [AFTER_ARGUMENT.to_owned(), std::process::id().to_string()];
        match restart_elevated(&after).map_err(text)? {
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

    /// The commands share one job, so the tests that start one take turns.
    static ONE_JOB: Mutex<()> = Mutex::new(());

    #[test]
    fn a_backup_from_another_pc_is_shown_then_put_back_where_the_user_chooses() {
        use std::net::{Ipv4Addr, SocketAddrV4};
        let _turn = ONE_JOB
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (old_pc, new_pc) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let music = old_pc.path().join("Music");
        fs::create_dir_all(music.join("Album")).unwrap();
        fs::write(music.join("Album/track.flac"), vec![9u8; 400_000]).unwrap();

        // Nothing is arriving yet, so there is nothing to choose.
        let choice = |target: &Path| ReceiveRequest {
            targets: vec![Some(target.display().to_string())],
            replace_existing: false,
            replace_application_data: true,
            settings: true,
        };
        assert!(wizard_continue_receive(choice(new_pc.path())).is_err());

        // Listen on this PC only, so the test opens nothing to the network.
        let local = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let listener = transfer::Listener::bind(local, local, "NEW-PC").unwrap();
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, listener.port().unwrap());
        start_receive(listener).unwrap();
        let waiting = wizard_status();
        assert!(waiting.state == State::Running && waiting.incoming.is_none());
        let code = waiting.receiving.expect("the new PC shows a code").code;
        assert_eq!(transfer::tidy_code(&code).as_deref(), Some(code.as_str()));

        // The old PC, played by the engine: the commands on this side are the ones under test.
        let sender = std::thread::spawn(move || {
            let plan = Plan {
                computer: "OLD-PC".into(),
                created: 1_800_000_000,
                sources: vec![Source {
                    kind: RootKind::Folder,
                    label: "Music".into(),
                    path: music,
                    app_data: Vec::new(),
                    read_from: None,
                }],
                documents: Vec::new(),
                expected: backup::Size::default(),
            };
            let outgoing = transfer::connect(address, &code, &|| true).unwrap();
            let sink = outgoing.sink().unwrap();
            let totals = plan
                .run(sink, &Protection::Key(outgoing.key()), &mut |_| true)
                .unwrap();
            outgoing.finish().unwrap();
            totals
        });

        let deadline = Instant::now() + Duration::from_secs(60);
        let arrived = loop {
            let status = wizard_status();
            assert_eq!(status.state, State::Running, "{}", status.message);
            if status.choosing {
                break status;
            }
            assert!(Instant::now() < deadline, "the backup did not arrive");
            std::thread::sleep(Duration::from_millis(20));
        };
        let info = arrived.incoming.expect("the arriving backup is described");
        assert_eq!((info.computer.as_str(), info.roots.len()), ("OLD-PC", 1));
        assert_eq!(info.roots[0].label, "Music");

        // Choices that do not match the backup are refused, and it keeps waiting.
        let wrong = ReceiveRequest {
            targets: Vec::new(),
            replace_existing: false,
            replace_application_data: true,
            settings: false,
        };
        assert!(wizard_continue_receive(wrong).is_err());
        assert!(wizard_status().choosing);

        let target = new_pc.path().join("Music from the old PC");
        wizard_continue_receive(choice(&target)).unwrap();
        let status = finished();
        assert_eq!(status.state, State::Done, "{}", status.message);
        let result = status
            .restore
            .expect("a finished transfer reports what it did");
        let sent = sender.join().unwrap();
        assert_eq!((result.report.files, sent.files), (1, 1));
        assert_eq!(
            fs::read(target.join("Album/track.flac")).unwrap(),
            vec![9u8; 400_000]
        );
        assert!(
            wizard_continue_receive(choice(&target)).is_err(),
            "nothing is arriving any more"
        );
    }

    #[test]
    fn waiting_for_another_pc_can_be_stopped() {
        use std::net::{Ipv4Addr, SocketAddrV4};
        let _turn = ONE_JOB
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let local = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        start_receive(transfer::Listener::bind(local, local, "NEW-PC").unwrap()).unwrap();
        assert!(wizard_status().receiving.is_some());
        wizard_cancel();
        assert_eq!(finished().state, State::Cancelled);
    }

    #[test]
    fn an_address_is_taken_with_or_without_its_port_and_nonsense_is_refused() {
        assert_eq!(
            pc_address(" 192.168.1.20 ").unwrap().to_string(),
            "192.168.1.20:47474"
        );
        assert_eq!(
            pc_address("169.254.7.7:5000").unwrap().to_string(),
            "169.254.7.7:5000"
        );
        for typed in ["", "new-pc", "192.168.1", "192.168.1.20:port"] {
            assert!(pc_address(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn a_folder_goes_through_the_backup_and_restore_commands_and_comes_back_the_same() {
        let _turn = ONE_JOB
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let before = wizard_status().state;
        let missing = wizard_start_backup(request(&drive.path().join("missing"), "pw"));
        assert!(missing.is_err());
        assert_eq!(wizard_status().state, before);

        wizard_start_backup(request(drive.path(), "correct horse")).unwrap();
        let status = finished();
        assert_eq!(status.state, State::Done, "{}", status.message);
        let done = status
            .backup
            .expect("a finished backup reports what it made");
        assert!(done.protected);
        // The test program is not the app, so it cannot be its own snapshot worker:
        // either the app is not elevated, or the worker did not start. Both say why.
        assert!(!done.snapshot && !done.snapshot_note.is_empty());
        // It was read back from the "drive" after it was written.
        assert!(done.checked);
        assert_eq!((done.totals.files, done.totals.skipped), (2, 0));
        // The job counted what it would carry before it started.
        assert_eq!(status.total_bytes, done.totals.bytes);
        assert!(!status.measuring);
        let folder = PathBuf::from(&done.folder);
        assert!(folder.starts_with(drive.path()));
        assert!(folder.join(FIRST_PART).is_file());

        // The log says what the backup made, on one line and without its password.
        let line = outcome(&Ok(Finished::Backup(done.clone())));
        assert!(
            line.starts_with("finished. 2 files in 2 folders, 200017 bytes, 0 skipped. Saved to "),
            "{line}"
        );
        assert!(
            line.contains(". Encrypted: yes. Read back and found whole: yes. Snapshot: no. "),
            "{line}"
        );
        assert!(!line.contains("correct horse") && !line.contains('\n'));

        // The backup's report is saved under its own name, once.
        let old_desktop = tempfile::tempdir().unwrap();
        let saved = save_report(old_desktop.path(), "Carried: 2 files").unwrap();
        assert_eq!(
            Path::new(&saved),
            old_desktop.path().join("Migrasoft backup report.txt")
        );
        assert_eq!(save_report(old_desktop.path(), "again").unwrap(), saved);
        assert_eq!(fs::read(&saved).unwrap(), b"Carried: 2 files");

        // The backup is found by name and says it is protected.
        let found = backups_in(drive.path());
        assert_eq!(found.len(), 1);
        assert!(found[0].protected && found[0].folder == done.folder);

        // A second backup on the same day gets its own name, and its own report.
        wizard_start_backup(request(drive.path(), "correct horse")).unwrap();
        let second = finished().backup.unwrap();
        assert_ne!(second.folder, done.folder);
        assert_eq!(
            Path::new(&save_report(old_desktop.path(), "the second").unwrap()),
            old_desktop.path().join("Migrasoft backup report (2).txt")
        );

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
            replace_application_data: true,
            settings: true,
        };
        // The wrong password, and choices that do not match the backup, start nothing.
        let target = new_pc.path().join("Restored Projects");
        assert!(start_restore(restore(vec![Some(target.display().to_string())], "wrong")).is_err());
        assert!(start_restore(restore(vec![], "correct horse")).is_err());
        assert!(start_restore(restore(vec![Some("relative".into())], "correct horse")).is_err());
        assert!(!target.exists());

        start_restore(restore(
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

        let line = outcome(&Ok(Finished::Restore(Box::new(result.clone()))));
        assert_eq!(
            line,
            "finished. 2 files in 2 folders, 200017 bytes, 0 already here and kept, 0 not restored. \
             Windows settings: none applied. Desktop picture: none set. \
             Application settings: none put back. Applications to install again: 0."
        );

        // The restore's report is saved once, beside an earlier one and not over it.
        let desktop = tempfile::tempdir().unwrap();
        let earlier = desktop.path().join("Migrasoft restore report.txt");
        fs::write(&earlier, b"an earlier restore").unwrap();
        let saved = save_report(desktop.path(), "Restored: 2 files\nNothing was skipped.").unwrap();
        assert_eq!(
            Path::new(&saved),
            desktop.path().join("Migrasoft restore report (2).txt")
        );
        assert_eq!(
            fs::read(&saved).unwrap(),
            b"Restored: 2 files\r\nNothing was skipped."
        );
        assert_eq!(fs::read(&earlier).unwrap(), b"an earlier restore");
        // Asked again, as after the window is reloaded: the same file, and no third.
        assert_eq!(
            save_report(desktop.path(), "something else").unwrap(),
            saved
        );
        assert_eq!(fs::read_dir(desktop.path()).unwrap().count(), 2);
        // A folder that is not there is an error the user is told, not a silent loss.
        super::status().report_file = None;
        assert!(save_report(&desktop.path().join("missing"), "report").is_err());

        // With no finished job there is nothing to save.
        *super::status() = Status::default();
        assert!(save_report(desktop.path(), "report").is_err());
        assert_eq!(fs::read_dir(desktop.path()).unwrap().count(), 2);
    }

    #[test]
    fn application_settings_go_where_their_profile_goes_and_nowhere_else() {
        let root = |kind, label: &str, origin: &str| backup::Root {
            id: label.into(),
            kind,
            label: label.into(),
            origin: origin.into(),
        };
        let roots = [
            root(RootKind::Profile, "Ann", r"C:\Users\Ann"),
            root(RootKind::Profile, "Ben", r"C:\Users\Ben"),
            root(RootKind::Folder, "Projects", r"D:\Projects"),
        ];
        let mine = Path::new(r"C:\Users\ann.smith");
        let put = |ann: Option<&str>, ben: Option<&str>| {
            vec![ann.map(PathBuf::from), ben.map(PathBuf::from), None]
        };
        let here = |targets: &[Option<PathBuf>], whose: &str| {
            settings_belong_here(&roots, targets, whose, Some(mine))
        };
        // Ann's settings were read on the old PC. Her profile goes into mine: they are mine.
        let into_mine = put(Some(r"c:\users\ANN.SMITH"), None);
        assert!(here(&into_mine, r"C:\Users\Ann"));
        assert!(here(&into_mine, r"c:\users\ann"), "whatever the case");
        // Her profile left out, or put into someone else's: they are not.
        assert!(!here(&put(None, None), r"C:\Users\Ann"));
        assert!(!here(
            &put(Some(r"C:\Users\Someone"), None),
            r"C:\Users\Ann"
        ));
        // Ben's profile put into mine does not make Ann's settings mine.
        assert!(!here(
            &put(None, Some(r"C:\Users\ann.smith")),
            r"C:\Users\Ann"
        ));
        // A folder that happens to come from the same place is not a profile.
        let folder = [root(RootKind::Folder, "Ann", r"C:\Users\Ann")];
        let target = [Some(mine.to_path_buf())];
        assert!(!settings_belong_here(
            &folder,
            &target,
            r"C:\Users\Ann",
            Some(mine)
        ));
        // And when it is not known who is signed in, nothing is written.
        assert!(!settings_belong_here(
            &roots,
            &into_mine,
            r"C:\Users\Ann",
            None
        ));
    }

    #[test]
    fn settings_a_backup_holds_and_this_app_cannot_read_are_said_to_be_there() {
        let begin = || backup::Begin {
            created: 1_800_000_000,
            computer: "OLD-PC".into(),
            roots: Vec::new(),
            documents: Vec::new(),
            expected: backup::Size::default(),
        };
        let settings = |bytes: &[u8]| {
            vec![Document {
                name: preference_restore::DOCUMENT.into(),
                bytes: bytes.to_vec(),
            }]
        };
        // No settings at all: nothing to say.
        let none = backup_info(begin(), &[]);
        assert!(none.settings.is_none() && none.settings_error.is_none());
        // Saved by a version whose list of settings was another one.
        let earlier = backup_info(
            begin(),
            &settings(br#"{"schema":3,"values":{},"omitted":{}}"#),
        );
        assert!(earlier.settings.is_none());
        assert!(
            earlier
                .settings_error
                .as_deref()
                .is_some_and(|why| why.contains("another version")),
            "{:?}",
            earlier.settings_error
        );
        // Damaged.
        let damaged = backup_info(begin(), &settings(b"not settings"));
        assert!(damaged.settings.is_none() && damaged.settings_error.is_some());
    }

    #[test]
    fn a_backup_is_dated_by_the_pcs_own_clock() {
        // 01:20 on 15 December in UTC is 20:20 on the 14th in New York.
        let created = 1_797_297_600 + 80 * 60;
        let name = |east| job::backup_name("PC", local(created, east));
        assert_eq!(name(0), "Migrasoft Backup PC 2026-12-15");
        assert_eq!(name(-5 * 3600), "Migrasoft Backup PC 2026-12-14");
        // And east of UTC a backup late in the evening is already tomorrow's there.
        assert_eq!(name(14 * 3600), "Migrasoft Backup PC 2026-12-15");
        assert_eq!(local(0, -3600), 0, "never before the clock began");
    }

    #[test]
    fn the_desktop_picture_counts_as_a_setting_and_its_fit_only_with_it() {
        let begin = backup::Begin {
            created: 1_800_000_000,
            computer: "OLD-PC".into(),
            roots: Vec::new(),
            documents: Vec::new(),
            expected: backup::Size::default(),
        };
        let mut old_pc = settings::Snapshot {
            schema: settings::CURRENT_SCHEMA,
            values: Default::default(),
            omitted: settings::RULES
                .iter()
                .map(|rule| (rule.id.to_owned(), settings::Observation::Missing))
                .collect(),
        };
        for (id, value) in [
            ("theme.apps_light", 1),
            ("desktop.picture_fit", 10),
            ("desktop.picture_tile", 0),
        ] {
            old_pc.omitted.remove(id);
            old_pc.values.insert(id.to_owned(), value.into());
        }
        let mut documents = vec![Document {
            name: preference_restore::DOCUMENT.into(),
            bytes: preference_restore::to_document(&old_pc).unwrap(),
        }];
        // A plain desktop on the old PC: this PC keeps its picture and its fit.
        let (applied, picture) = settings_to_apply(&documents).unwrap().unwrap();
        assert!(!picture);
        assert_eq!(
            applied.values.keys().collect::<Vec<_>>(),
            ["theme.apps_light"]
        );
        assert_eq!(backup_info(begin.clone(), &documents).settings, Some(1));

        documents.push(Document {
            name: desktop_picture::DOCUMENT.into(),
            bytes: b"BM a picture".to_vec(),
        });
        let (applied, picture) = settings_to_apply(&documents).unwrap().unwrap();
        assert!(picture);
        assert_eq!(applied, old_pc);
        // The three settings and the picture, as the backup's own screen counted them.
        assert_eq!(backup_info(begin, &documents).settings, Some(4));
        assert!(settings_to_apply(&[]).is_none());
    }

    #[test]
    fn a_profile_that_is_not_on_this_pc_is_refused() {
        let unknown = chosen_profiles(&["C:\\Users\\Nobody Here".to_owned()]);
        assert!(unknown.unwrap_err().contains("not on this PC"));
        assert!(chosen_profiles(&[]).unwrap().is_empty());
    }

    fn folders(folders: &[&Path], destination: &Path, password: Option<&str>) -> BackupRequest {
        BackupRequest {
            profiles: Vec::new(),
            folders: folders.iter().map(|f| f.display().to_string()).collect(),
            applications: Vec::new(),
            other_data: Vec::new(),
            settings: false,
            destination: destination.display().to_string(),
            password: password.map(Into::into),
        }
    }

    /// None of these starts a job, so they need no turn.
    #[test]
    fn a_folder_that_cannot_be_backed_up_is_refused_at_once_and_by_name() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let projects = pc.path().join("Projects");
        let inner = projects.join("Website");
        fs::create_dir_all(&inner).unwrap();
        let start = |chosen: &[&Path], destination: &Path| {
            wizard_start_backup(folders(chosen, destination, None)).unwrap_err()
        };

        let mistyped = pc.path().join("Projets");
        assert!(start(&[&mistyped], drive.path()).contains("Projets is not a folder"));
        assert!(start(&[Path::new("Projects")], drive.path()).contains("not a folder"));

        let nested = start(&[&projects, &inner], drive.path());
        assert!(
            nested.contains("Website is inside") && nested.contains("Projects"),
            "{nested}"
        );
        let nested = start(&[&inner, &projects], drive.path());
        assert!(nested.contains("Website is inside"), "{nested}");
        assert!(start(&[&projects, &projects], drive.path()).contains("chosen twice"));

        let into_itself = start(&[&projects], &inner);
        assert!(
            into_itself.contains("cannot be written inside"),
            "{into_itself}"
        );
    }

    #[test]
    fn a_password_too_short_to_protect_anything_is_refused() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let refused = wizard_start_backup(folders(&[pc.path()], drive.path(), Some("seven77")));
        assert!(refused.unwrap_err().contains("at least 8 characters"));
        assert!(fs::read_dir(drive.path()).unwrap().next().is_none());
    }

    #[test]
    fn two_things_cannot_be_restored_into_the_same_folder() {
        let new_pc = tempfile::tempdir().unwrap();
        let root = |label: &str| backup::Root {
            id: label.to_lowercase(),
            kind: RootKind::Folder,
            label: label.into(),
            origin: format!("D:\\{label}"),
        };
        let roots = [root("Photos"), root("Music"), root("Videos")];
        let here = new_pc.path().join("Media").display().to_string();
        let same = restore_targets(
            &roots,
            &[Some(here.clone()), None, Some(here.to_uppercase())],
        );
        let refused = same.unwrap_err();
        assert!(
            refused.contains("Photos and Videos would both"),
            "{refused}"
        );
        assert!(
            !new_pc.path().join("Media").exists(),
            "nothing is created first"
        );

        let apart = restore_targets(
            &roots,
            &[
                Some(here),
                None,
                Some(new_pc.path().join("Videos").display().to_string()),
            ],
        );
        assert_eq!(apart.unwrap().iter().flatten().count(), 2);
    }

    #[test]
    fn a_backup_that_never_finished_is_not_offered_for_restore() {
        let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::write(pc.path().join("letter.txt"), b"dear").unwrap();
        let plan = Plan {
            computer: "OLD-PC".into(),
            created: 1_800_000_000,
            sources: vec![Source {
                kind: RootKind::Folder,
                label: "Files".into(),
                path: pc.path().to_owned(),
                app_data: Vec::new(),
                read_from: None,
            }],
            documents: Vec::new(),
            expected: backup::Size::default(),
        };
        // Both hold a readable backup; one has the name of a run that was cut short.
        for name in [
            "Migrasoft Backup OLD-PC 2026-12-14",
            "Migrasoft Backup OLD-PC 2026-12-13.partial",
        ] {
            plan.run_to_folder(
                drive.path(),
                name,
                backup::PART_BYTES,
                &Protection::None,
                &mut |_| true,
            )
            .unwrap();
        }
        let found: Vec<String> = backups_in(drive.path())
            .into_iter()
            .map(|found| found.name)
            .collect();
        assert_eq!(found, ["Migrasoft Backup OLD-PC 2026-12-14"]);
    }

    #[test]
    fn the_log_says_how_a_job_that_did_not_finish_ended() {
        assert_eq!(outcome(&Err(Stopped::Cancelled)), "stopped by the user.");
        assert_eq!(
            outcome(&Err(Stopped::Failed(
                "There is not enough space on the disk.".into()
            ))),
            "did not finish. There is not enough space on the disk."
        );
    }

    #[test]
    fn the_installer_lets_in_the_port_and_the_addresses_a_transfer_uses() {
        let hooks = include_str!("../windows/hooks.nsh");
        let port = format!("localport={}", transfer::PORT);
        assert_eq!(hooks.matches(&port).count(), 2, "TCP and UDP on {port}");
        // The ranges the app itself accepts, besides the networks this PC is on.
        for range in [
            "localsubnet",
            "10.0.0.0/8",
            "172.16.0.0/12",
            "192.168.0.0/16",
            "169.254.0.0/16",
        ] {
            assert!(hooks.contains(range), "{range}");
        }
        // What it adds on install it takes away on uninstall.
        assert!(hooks.contains("!macro NSIS_HOOK_PREUNINSTALL"));
    }

    #[test]
    fn a_job_that_faults_ends_as_failed_and_the_next_one_can_start() {
        let _turn = ONE_JOB
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        start("A test".into(), Status::default(), || {
            panic!("a fault inside the job")
        })
        .unwrap();
        let status = finished();
        assert_eq!(status.state, State::Failed);
        assert!(status.message.contains("fault"), "{}", status.message);
        // Not stuck: another job is accepted.
        start("A test".into(), Status::default(), || {
            Err(Stopped::Cancelled)
        })
        .unwrap();
        assert_eq!(finished().state, State::Cancelled);
    }
}
