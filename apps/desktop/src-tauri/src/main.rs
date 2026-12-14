#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use migrasoft_core::{
    inventory,
    repository::{BackupReport, Repository, Summary},
};
use serde::Serialize;
use std::{path::Path, sync::Mutex};
use zeroize::Zeroizing;

mod wizard;
static OPERATION: Mutex<()> = Mutex::new(());
fn run<T>(f: impl FnOnce() -> std::io::Result<T>) -> Result<T, String> {
    let _lock = OPERATION
        .try_lock()
        .map_err(|_| "Another operation is active or the worker failed".to_string())?;
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("Windows x64 required".into());
    }
    f().map_err(|e| e.to_string())
}
#[derive(Serialize)]
struct Created {
    recovery_key: Option<String>,
}
#[tauri::command]
async fn create_repository(
    path: String,
    password: String,
    recovery: bool,
) -> Result<Created, String> {
    let secret = Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let (_, token) = Repository::create(Path::new(&path), secret.as_bytes(), recovery)?;
            Ok(Created {
                recovery_key: token.map(|t| t.to_string()),
            })
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn inspect_backup_source(
    source: String,
) -> Result<migrasoft_core::repository::PreflightReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::repository::inspect_source(Path::new(&source)))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn compare_generations(
    path: String,
    secret: String,
    recovery: bool,
    old: String,
    new: String,
    offset: usize,
) -> Result<migrasoft_core::repository::Difference, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .compare_generations(&old, &new, offset, 100)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn backup_folder(
    path: String,
    source: String,
    secret: String,
    recovery: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .backup(Path::new(&source))
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn backup_folder_incremental(
    path: String,
    source: String,
    secret: String,
    recovery: bool,
    baseline: Option<String>,
) -> Result<migrasoft_core::repository::IncrementalBackup, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .backup_incremental(Path::new(&source), baseline.as_deref())
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn list_generations(
    path: String,
    secret: String,
    recovery: bool,
) -> Result<Vec<Summary>, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.list())
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn verify_generation(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
) -> Result<Summary, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.verify(&id))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn restore_folder(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
) -> Result<Summary, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .restore_new(&id, Path::new(&destination))
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn application_inventory() -> Result<inventory::Inventory, String> {
    tauri::async_runtime::spawn_blocking(|| run(|| Ok(inventory::discover())))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn export_archive(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
) -> Result<Summary, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .export(&id, Path::new(&destination))
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn import_archive(
    archive: String,
    path: String,
    secret: String,
    recovery: bool,
) -> Result<Summary, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::import(
                Path::new(&archive),
                Path::new(&path),
                secret.as_bytes(),
                recovery,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn system_inventory() -> Result<migrasoft_core::system::System, String> {
    tauri::async_runtime::spawn_blocking(|| run(|| Ok(migrasoft_core::system::discover())))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn snapshot_preflight(
    source: String,
    destination: String,
) -> Result<migrasoft_core::snapshot_plan::Preview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::snapshot_plan::preview(&source, &destination))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_folder_snapshot(
    path: String,
    sources: Vec<String>,
    secret: String,
    recovery: bool,
    components: bool,
) -> Result<migrasoft_core::repository::SnapshotBackupPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::repository::preview_snapshot_backup(
                &sources,
                &path,
                secret.as_bytes(),
                recovery,
                components,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn create_folder_snapshot(
    path: String,
    sources: Vec<String>,
    secret: String,
    recovery: bool,
    components: bool,
    approval: String,
    confirmed: bool,
) -> Result<Option<BackupReport>, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::repository::run_snapshot_backup(
                &sources,
                &path,
                secret.as_bytes(),
                recovery,
                components,
                &approval,
                confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
static PEER_DISCOVERY: Mutex<Option<migrasoft_core::discovery::Advertisement>> = Mutex::new(None);

fn stop_discovery() -> std::io::Result<()> {
    *PEER_DISCOVERY
        .lock()
        .map_err(|_| std::io::Error::other("Peer discovery state unavailable"))? = None;
    Ok(())
}

#[tauri::command]
async fn advertise_peer(source_ip: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let source = source_ip
                .parse()
                .map_err(|_| std::io::Error::other("Invalid sender IPv4"))?;
            let mut active = PEER_DISCOVERY
                .lock()
                .map_err(|_| std::io::Error::other("Peer discovery state unavailable"))?;
            *active = None;
            *active = Some(migrasoft_core::discovery::Advertisement::start(source)?);
            Ok(())
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}

#[tauri::command]
async fn stop_peer_discovery() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| run(stop_discovery))
        .await
        .map_err(|_| "Worker failed".to_string())?
}

#[tauri::command]
async fn find_peers(source_ip: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let source = source_ip
                .parse()
                .map_err(|_| std::io::Error::other("Invalid receiver IPv4"))?;
            Ok(migrasoft_core::discovery::scan(source)?
                .into_iter()
                .map(|address| address.to_string())
                .collect())
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}

static PENDING_PEER: Mutex<Option<migrasoft_core::peer::PendingReceive>> = Mutex::new(None);
#[tauri::command]
async fn prepare_peer(
    address: String,
    expected: String,
    destination: String,
    max_bytes: u64,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let mut pending = PENDING_PEER
                .lock()
                .map_err(|_| std::io::Error::other("Peer state unavailable"))?;
            *pending = None;
            let (session, code) = migrasoft_core::peer::PendingReceive::prepare_reconnecting(
                address
                    .parse()
                    .map_err(|_| std::io::Error::other("Invalid local IPv4:port"))?,
                expected
                    .parse()
                    .map_err(|_| std::io::Error::other("Invalid sender IPv4"))?,
                Path::new(&destination),
                max_bytes,
            )?;
            *pending = Some(session);
            Ok(code.to_string())
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn discard_peer() -> Result<(), String> {
    run(|| {
        *PENDING_PEER
            .lock()
            .map_err(|_| std::io::Error::other("Peer state unavailable"))? = None;
        Ok(())
    })
}
#[tauri::command]
async fn receive_peer() -> Result<migrasoft_core::peer::TransferReport, String> {
    tauri::async_runtime::spawn_blocking(|| {
        run(|| {
            let session = PENDING_PEER
                .lock()
                .map_err(|_| std::io::Error::other("Peer state unavailable"))?
                .take()
                .ok_or_else(|| std::io::Error::other("Prepare a fresh invitation first"))?;
            session.receive()
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn send_peer(
    code: String,
    source_ip: String,
    archive: String,
) -> Result<migrasoft_core::peer::TransferReport, String> {
    let code = Zeroizing::new(code);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            stop_discovery()?;
            migrasoft_core::peer::send(
                &code,
                source_ip
                    .parse()
                    .map_err(|_| std::io::Error::other("Invalid source IPv4"))?,
                Path::new(&archive),
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn audit_repository(
    path: String,
    secret: String,
    recovery: bool,
) -> Result<migrasoft_core::repository::AuditReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.audit())
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn restore_capacity(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
    paths: Vec<Vec<String>>,
) -> Result<migrasoft_core::repository::CapacityReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.restore_capacity(
                &id,
                Path::new(&destination),
                &paths,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_selective_restore(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
    paths: Vec<Vec<String>>,
) -> Result<migrasoft_core::repository::RestorePreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.preview_restore(
                &id,
                Path::new(&destination),
                &paths,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn execute_selective_restore(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
    paths: Vec<Vec<String>>,
    approval: String,
    resume: bool,
) -> Result<migrasoft_core::repository::RestoreOutcome, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.restore_selected(
                &id,
                Path::new(&destination),
                &paths,
                &approval,
                resume,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn list_restore_roots(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
) -> Result<Vec<String>, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Ok(
                Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                    .generation(&id)?
                    .entries
                    .into_iter()
                    .filter(|e| e.path.len() == 1)
                    .map(|e| e.path[0].clone())
                    .take(1000)
                    .collect(),
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn capture_preferences(
    path: String,
    secret: String,
    recovery: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let snapshot = migrasoft_core::settings::capture()?;
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .backup_settings(&snapshot)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn compare_preferences(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
) -> Result<Vec<migrasoft_core::settings::Comparison>, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let repo = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            migrasoft_core::preference_restore::compare_for_restore(&repo, &id)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn review_windows_settings(
    path: String,
    secret: String,
    recovery: bool,
    id: Option<String>,
) -> Result<migrasoft_core::settings_catalog::Coverage, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let snapshot = id
                .map(|id| {
                    Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                        .read_settings(&id)
                })
                .transpose()?;
            migrasoft_core::settings_catalog::coverage(snapshot.as_ref())
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn inspect_metadata(
    path: String,
) -> Result<migrasoft_core::metadata::MetadataReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::metadata::probe(Path::new(&path)))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_preferences(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    ids: Vec<String>,
) -> Result<migrasoft_core::preference_restore::Preview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::preference_restore::preview(
                &Repository::open(Path::new(&path), secret.as_bytes(), recovery)?,
                &id,
                &ids,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn apply_preferences(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    ids: Vec<String>,
    approval: String,
) -> Result<migrasoft_core::preference_restore::Outcome, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::preference_restore::execute(
                &Repository::open(Path::new(&path), secret.as_bytes(), recovery)?,
                &id,
                &ids,
                &approval,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn list_preference_checkpoints(
    path: String,
    secret: String,
    recovery: bool,
) -> Result<Vec<migrasoft_core::repository::Summary>, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let repo = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            migrasoft_core::preference_restore::list_checkpoints(&repo)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_preference_recovery(
    path: String,
    secret: String,
    recovery: bool,
    checkpoint: String,
) -> Result<migrasoft_core::preference_restore::RecoveryPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let repo = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            migrasoft_core::preference_restore::preview_recovery(&repo, &checkpoint)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn execute_preference_recovery(
    path: String,
    secret: String,
    recovery: bool,
    checkpoint: String,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::preference_restore::Outcome, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let repo = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            migrasoft_core::preference_restore::execute_recovery(
                &repo,
                &checkpoint,
                &approval,
                confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}

#[tauri::command]
async fn privilege_preflight() -> Result<migrasoft_core::privilege::Report, String> {
    tauri::async_runtime::spawn_blocking(|| run(migrasoft_core::privilege::inspect))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_journal_status(
    drive: String,
) -> Result<migrasoft_core::privilege::JournalPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::privilege::preview_journal(&drive))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn query_journal_status(
    drive: String,
    approval: String,
    confirmed: bool,
) -> Result<Option<migrasoft_core::privilege::JournalStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::privilege::query_journal(&drive, &approval, confirmed))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
fn broker_lab_available() -> bool {
    cfg!(all(windows, feature = "broker-lab"))
}
#[tauri::command]
async fn broker_lab_diagnostic(
    approved: bool,
) -> Result<migrasoft_core::privilege::BrokerReport, String> {
    if !approved {
        return Err("Explicit local consent required".into());
    }
    #[cfg(all(windows, feature = "broker-lab"))]
    {
        tauri::async_runtime::spawn_blocking(|| run(migrasoft_core::privilege::broker_diagnostic))
            .await
            .map_err(|_| "Worker failed".to_string())?
    }
    #[cfg(not(all(windows, feature = "broker-lab")))]
    {
        Err("Broker diagnostic requires an opt-in Windows lab build".into())
    }
}
#[tauri::command]
async fn capture_app_inventory(
    path: String,
    secret: String,
    recovery: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let snapshot = migrasoft_core::app_migration::Snapshot::new(inventory::discover())?;
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .backup_app_inventory(&snapshot)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn compare_app_inventory(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
) -> Result<migrasoft_core::app_migration::Comparison, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let source = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .read_app_inventory(&id)?;
            let current = migrasoft_core::app_migration::Snapshot::new(inventory::discover())?;
            migrasoft_core::app_migration::compare(&source, &current)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_vscode_restore(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    name: String,
) -> Result<migrasoft_core::repository::CodeRestorePreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_vscode_restore(&id, &name)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}

#[tauri::command]
async fn apply_vscode_restore(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    name: String,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::CodeRestorePreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .apply_vscode_restore(&id, &name, &approval, confirmed)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}

#[tauri::command]
async fn capture_vscode(
    path: String,
    secret: String,
    recovery: bool,
    source: String,
    selected: Vec<String>,
    approved: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.backup_vscode(
                Path::new(&source),
                &selected,
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_developer(
    path: String,
    secret: String,
    recovery: bool,
    selections: Vec<migrasoft_core::developer::Selection>,
) -> Result<migrasoft_core::developer::Preview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_developer(&selections)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn capture_developer(
    path: String,
    secret: String,
    recovery: bool,
    selections: Vec<migrasoft_core::developer::Selection>,
    expected: migrasoft_core::developer::Bundle,
    approval: String,
    approved: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.capture_developer(
                &selections,
                &expected,
                &approval,
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn inspect_developer(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
) -> Result<migrasoft_core::developer::Bundle, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.inspect_developer(&id)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn stage_developer(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
    approved: bool,
) -> Result<Summary, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.stage_developer(
                &id,
                Path::new(&destination),
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_retention(
    path: String,
    secret: String,
    recovery: bool,
    keep_latest: usize,
) -> Result<migrasoft_core::repository::RetentionPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_retention(keep_latest)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn change_retention(
    path: String,
    secret: String,
    recovery: bool,
    keep_latest: usize,
    id: String,
    reactivate: bool,
    approval: String,
) -> Result<migrasoft_core::repository::RetentionPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.change_retention(
                keep_latest,
                &id,
                reactivate,
                &approval,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn export_retired(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
) -> Result<Summary, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .export_retired(&id, Path::new(&destination))
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_retired_purge(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
) -> Result<migrasoft_core::repository::RetiredPurgePreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_retired_purge(&id)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn purge_retired(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    approval: String,
    typed_id: String,
) -> Result<migrasoft_core::repository::RetiredPurgeReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .purge_retired(&id, &approval, &typed_id)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_interrupted_stages(
    path: String,
    secret: String,
    recovery: bool,
) -> Result<migrasoft_core::repository::InterruptedPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_interrupted_stages()
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn quarantine_interrupted_stages(
    path: String,
    secret: String,
    recovery: bool,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::InterruptedReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .quarantine_interrupted_stages(&approval, confirmed)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_cleanup(
    path: String,
    secret: String,
    recovery: bool,
) -> Result<migrasoft_core::repository::CleanupPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.preview_cleanup())
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn cleanup_orphans(
    path: String,
    secret: String,
    recovery: bool,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::CleanupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .cleanup_orphans(&approval, confirmed)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn discover_personal_folders() -> Result<Vec<migrasoft_core::known_folders::Folder>, String> {
    tauri::async_runtime::spawn_blocking(migrasoft_core::known_folders::discover)
        .await
        .map_err(|_| "Worker failed".to_string())
}
#[tauri::command]
async fn preview_personal_backup(
    path: String,
    secret: String,
    recovery: bool,
    ids: Vec<String>,
) -> Result<migrasoft_core::known_folders::Preview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.preview_personal(&ids)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn backup_personal_folders(
    path: String,
    secret: String,
    recovery: bool,
    ids: Vec<String>,
    approval: String,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .backup_personal(&ids, &approval)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn capture_permissions(
    path: String,
    secret: String,
    recovery: bool,
    source: String,
    approved: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .backup_permissions(Path::new(&source), approved)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_permissions(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    choices: Vec<migrasoft_core::profile_map::ProfileChoice>,
) -> Result<migrasoft_core::permissions::Preview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let repo = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            migrasoft_core::permissions::preview(&repo.read_permissions(&id)?, &choices)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn backup_acl_tree(
    path: String,
    secret: String,
    recovery: bool,
    source: String,
    approved: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .backup_with_permissions(Path::new(&source), approved)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_entry_permissions(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    entry: Vec<String>,
    choices: Vec<migrasoft_core::profile_map::ProfileChoice>,
) -> Result<migrasoft_core::permissions::Preview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_entry_permissions(&id, &entry, &choices)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn installer_plan(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    candidates: Vec<migrasoft_core::install_plan::Candidate>,
) -> Result<migrasoft_core::install_plan::Plan, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let src = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .read_app_inventory(&id)?;
            let dst = migrasoft_core::app_migration::Snapshot::new(inventory::discover())?;
            migrasoft_core::install_plan::plan(&src, &dst, &candidates)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn capture_installer(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    index: usize,
    source: String,
    expected_sha256: String,
    approved: bool,
) -> Result<BackupReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.capture_installer(
                &id,
                index,
                Path::new(&source),
                &expected_sha256,
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn inspect_installer(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    expected_sha256: String,
) -> Result<migrasoft_core::install_plan::Bundle, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .inspect_installer(&id, &expected_sha256)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn stage_installer(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    expected_sha256: String,
    destination: String,
    approved: bool,
) -> Result<Summary, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.stage_installer(
                &id,
                &expected_sha256,
                Path::new(&destination),
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn archive_page(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    offset: usize,
) -> Result<migrasoft_core::repository::ArchivePage, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .archive_page(&id, offset)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_workflow(
    path: String,
    secret: String,
    recovery: bool,
    destination: String,
    ids: Vec<String>,
) -> Result<migrasoft_core::repository::WorkflowPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_workflow(Path::new(&destination), &ids)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn start_workflow(
    path: String,
    secret: String,
    recovery: bool,
    destination: String,
    ids: Vec<String>,
    approval: String,
) -> Result<migrasoft_core::repository::WorkflowStatus, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.start_workflow(
                Path::new(&destination),
                &ids,
                &approval,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn inspect_workflow(
    path: String,
    secret: String,
    recovery: bool,
    destination: String,
) -> Result<migrasoft_core::repository::WorkflowStatus, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .inspect_workflow(Path::new(&destination))
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn step_workflow(
    path: String,
    secret: String,
    recovery: bool,
    destination: String,
    approval: String,
) -> Result<migrasoft_core::repository::WorkflowStatus, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .step_workflow(Path::new(&destination), &approval)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn abandon_workflow(
    path: String,
    secret: String,
    recovery: bool,
    destination: String,
    approval: String,
) -> Result<migrasoft_core::repository::WorkflowStatus, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .abandon_workflow(Path::new(&destination), &approval)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn review_msi_signature(
    source: String,
    expected_sha256: String,
) -> Result<migrasoft_core::installer_trust::TrustReview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::installer_trust::review(Path::new(&source), &expected_sha256))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn list_wsl() -> Result<Vec<migrasoft_core::wsl::Distro>, String> {
    tauri::async_runtime::spawn_blocking(|| run(migrasoft_core::wsl::list))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn export_wsl(
    name: String,
    directory: String,
    approved: bool,
) -> Result<migrasoft_core::wsl::ExportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::wsl::export(&name, Path::new(&directory), approved))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn import_wsl(
    name: String,
    tar: String,
    directory: String,
    expected_sha256: String,
    approved: bool,
) -> Result<migrasoft_core::wsl::ImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::wsl::import(
                &name,
                Path::new(&tar),
                Path::new(&directory),
                &expected_sha256,
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn install_msi_interactive(
    source: String,
    expected: migrasoft_core::msi_execution::Expected,
    approved: bool,
) -> Result<migrasoft_core::msi_execution::InstallReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::msi_execution::install(Path::new(&source), &expected, approved))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn export_sqlite(
    source: String,
    directory: String,
    approved: bool,
) -> Result<migrasoft_core::sqlite_snapshot::SnapshotReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::sqlite_snapshot::export(
                Path::new(&source),
                Path::new(&directory),
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn current_profile_identity()
-> Result<migrasoft_core::profile_identity::IdentityReport, String> {
    tauri::async_runtime::spawn_blocking(|| run(migrasoft_core::profile_identity::current))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn peer_addresses() -> Result<Vec<migrasoft_core::network::Address>, String> {
    tauri::async_runtime::spawn_blocking(|| run(migrasoft_core::network::addresses))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_repository_repair(
    path: String,
    secret: String,
    recovery: bool,
    donor: String,
) -> Result<migrasoft_core::repository::RepairPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let target = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            let copy = Repository::open(Path::new(&donor), secret.as_bytes(), recovery)?;
            target.preview_repair(&copy)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn execute_repository_repair(
    path: String,
    secret: String,
    recovery: bool,
    donor: String,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::RepairReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let target = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            let copy = Repository::open(Path::new(&donor), secret.as_bytes(), recovery)?;
            target.repair_from(&copy, &approval, confirmed)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn list_manifest_repair_sources(
    path: String,
    secret: String,
    recovery: bool,
    donor: String,
) -> Result<Vec<migrasoft_core::repository::ManifestRepairSource>, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let target = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            let copy = Repository::open(Path::new(&donor), secret.as_bytes(), recovery)?;
            target.list_manifest_repair_sources(&copy)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_manifest_repair(
    path: String,
    secret: String,
    recovery: bool,
    donor: String,
    id: String,
    location: Option<migrasoft_core::repository::ManifestLocation>,
) -> Result<migrasoft_core::repository::ManifestRepairPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let target = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            let copy = Repository::open(Path::new(&donor), secret.as_bytes(), recovery)?;
            target.preview_manifest_repair_to(
                &copy,
                &id,
                location.unwrap_or(migrasoft_core::repository::ManifestLocation::Active),
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn execute_manifest_repair(
    path: String,
    secret: String,
    recovery: bool,
    donor: String,
    id: String,
    location: Option<migrasoft_core::repository::ManifestLocation>,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::ManifestRepairReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let target = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            let copy = Repository::open(Path::new(&donor), secret.as_bytes(), recovery)?;
            target.repair_manifest_to(
                &copy,
                &id,
                location.unwrap_or(migrasoft_core::repository::ManifestLocation::Active),
                &approval,
                confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_offline_catalog(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    root: String,
    catalog: Vec<migrasoft_core::installer_catalog::CatalogEntry>,
) -> Result<migrasoft_core::installer_catalog::Preview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let repo = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            migrasoft_core::installer_catalog::preview(&repo, &id, &root, &catalog)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn install_offline_catalog(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    root: String,
    catalog: Vec<migrasoft_core::installer_catalog::CatalogEntry>,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::batch_install::Report, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            let repo = Repository::open(Path::new(&path), secret.as_bytes(), recovery)?;
            migrasoft_core::installer_catalog::execute(
                &repo, &id, &root, &catalog, &approval, confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_msi_batch(
    packages: Vec<migrasoft_core::batch_install::Package>,
) -> Result<migrasoft_core::batch_install::Preview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::batch_install::preview(&packages))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn execute_msi_batch(
    packages: Vec<migrasoft_core::batch_install::Package>,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::batch_install::Report, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::batch_install::execute(&packages, &approval, confirmed))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn profile_mapping_destinations()
-> Result<Vec<migrasoft_core::repository::MappingDestination>, String> {
    tauri::async_runtime::spawn_blocking(|| run(Repository::mapping_destinations))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_account_mapping(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    sid: String,
) -> Result<migrasoft_core::repository::MappingPreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_account_mapping(&id, &sid)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn save_account_mapping(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    sid: String,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::SavedMapping, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .save_account_mapping(&id, &sid, &approval, confirmed)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn list_account_mappings(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
) -> Result<Vec<migrasoft_core::repository::SavedMapping>, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .list_account_mappings(&id)
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_personal_merge(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    folder: String,
    mapping: Option<String>,
) -> Result<migrasoft_core::repository::MergePreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_personal_merge_mapped(&id, &folder, mapping.as_deref())
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn execute_personal_merge(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    folder: String,
    mapping: Option<String>,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::MergeReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .execute_personal_merge_mapped(
                    &id,
                    &folder,
                    mapping.as_deref(),
                    &approval,
                    confirmed,
                )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn restore_sqlite(
    source: String,
    directory: String,
    expected_sha256: String,
    approved: bool,
) -> Result<migrasoft_core::sqlite_snapshot::SnapshotReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::sqlite_snapshot::restore(
                Path::new(&source),
                Path::new(&directory),
                &expected_sha256,
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_acl_file_restore(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    entry: Vec<String>,
    destination: String,
) -> Result<migrasoft_core::repository::AclFilePreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_acl_file_restore(&id, &entry, Path::new(&destination))
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn restore_acl_file(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    entry: Vec<String>,
    destination: String,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::AclFileReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.restore_acl_file(
                &id,
                &entry,
                Path::new(&destination),
                &approval,
                confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn preview_acl_tree_restore(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
) -> Result<migrasoft_core::repository::AclTreePreview, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?
                .preview_acl_tree_restore(&id, Path::new(&destination))
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn restore_acl_tree(
    path: String,
    secret: String,
    recovery: bool,
    id: String,
    destination: String,
    approval: String,
    confirmed: bool,
) -> Result<migrasoft_core::repository::AclTreeReport, String> {
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            Repository::open(Path::new(&path), secret.as_bytes(), recovery)?.restore_acl_tree(
                &id,
                Path::new(&destination),
                &approval,
                confirmed,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn export_git(
    executable: String,
    source: String,
    directory: String,
    approved: bool,
) -> Result<migrasoft_core::git_migration::ExportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::git_migration::export(
                Path::new(&executable),
                Path::new(&source),
                Path::new(&directory),
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn restore_git(
    executable: String,
    bundle: String,
    directory: String,
    expected_sha256: String,
    approved: bool,
) -> Result<migrasoft_core::git_migration::RestoreReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::git_migration::restore(
                Path::new(&executable),
                Path::new(&bundle),
                Path::new(&directory),
                &expected_sha256,
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn load_docker_image(
    executable: String,
    source: String,
    image_id: String,
    expected_sha256: String,
    directory: String,
    approved: bool,
) -> Result<migrasoft_core::docker_migration::LoadReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::docker_migration::load(
                Path::new(&executable),
                Path::new(&source),
                &image_id,
                &expected_sha256,
                Path::new(&directory),
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn export_docker_image(
    executable: String,
    image_id: String,
    directory: String,
    approved: bool,
) -> Result<migrasoft_core::docker_migration::ExportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::docker_migration::export(
                Path::new(&executable),
                &image_id,
                Path::new(&directory),
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn list_hyperv() -> Result<Vec<migrasoft_core::hyperv::Vm>, String> {
    tauri::async_runtime::spawn_blocking(move || run(migrasoft_core::hyperv::list))
        .await
        .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn review_hyperv(source: String) -> Result<migrasoft_core::hyperv::Review, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::hyperv::review(Path::new(&source)))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn export_hyperv(
    id: String,
    directory: String,
    approved: bool,
) -> Result<migrasoft_core::hyperv::ExportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| migrasoft_core::hyperv::export(&id, Path::new(&directory), approved))
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
#[tauri::command]
async fn import_hyperv(
    source: String,
    directory: String,
    expected_sha256: String,
    approved: bool,
) -> Result<migrasoft_core::hyperv::ImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run(|| {
            migrasoft_core::hyperv::import(
                Path::new(&source),
                Path::new(&directory),
                &expected_sha256,
                approved,
            )
        })
    })
    .await
    .map_err(|_| "Worker failed".to_string())?
}
fn main() {
    // Handle internal mode before WebView initialization. Invalid or disabled mode never opens UI.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    // The snapshot worker: a copy of the app that takes a Windows snapshot for the
    // app that started it. It never opens a window.
    #[cfg(windows)]
    if args.len() == 1 && args[0] == migrasoft_winfs::snapshot::WORKER_ARGUMENT {
        let code = migrasoft_winfs::snapshot::serve(std::io::stdin().lock(), std::io::stdout());
        std::process::exit(code);
    }
    if !args.is_empty() {
        #[cfg(windows)]
        if args.len() == 3 && args[0] == "--internal-broker-folder-snapshot" {
            if let (Some(id), Some(pid)) = (
                args[1].to_str(),
                args[2].to_str().and_then(|value| value.parse::<u32>().ok()),
            ) {
                std::process::exit(
                    if migrasoft_core::repository::snapshot_backup_worker(id, pid).is_ok() {
                        0
                    } else {
                        1
                    },
                );
            }
        }
        #[cfg(windows)]
        if args.len() == 3 && args[0] == "--internal-broker-journal-status" {
            if let (Some(id), Some(pid)) = (
                args[1].to_str(),
                args[2].to_str().and_then(|value| value.parse::<u32>().ok()),
            ) {
                std::process::exit(
                    if migrasoft_core::privilege::journal_worker(id, pid).is_ok() {
                        0
                    } else {
                        1
                    },
                );
            }
        }
        #[cfg(all(windows, feature = "broker-lab"))]
        if args.len() == 3 && args[0] == "--internal-broker-diagnostic" {
            if let (Some(id), Some(pid)) = (
                args[1].to_str(),
                args[2].to_str().and_then(|v| v.parse::<u32>().ok()),
            ) {
                std::process::exit(
                    if migrasoft_core::privilege::broker_worker(id, pid).is_ok() {
                        0
                    } else {
                        1
                    },
                );
            }
        }
        std::process::exit(2);
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            inspect_backup_source,
            compare_generations,
            list_hyperv,
            review_hyperv,
            export_hyperv,
            import_hyperv,
            load_docker_image,
            export_docker_image,
            export_git,
            restore_git,
            snapshot_preflight,
            preview_folder_snapshot,
            create_folder_snapshot,
            preview_acl_tree_restore,
            restore_acl_tree,
            preview_acl_file_restore,
            restore_acl_file,
            list_manifest_repair_sources,
            preview_manifest_repair,
            execute_manifest_repair,
            restore_sqlite,
            profile_mapping_destinations,
            preview_account_mapping,
            save_account_mapping,
            list_account_mappings,
            preview_personal_merge,
            execute_personal_merge,
            preview_repository_repair,
            execute_repository_repair,
            preview_offline_catalog,
            install_offline_catalog,
            preview_msi_batch,
            execute_msi_batch,
            peer_addresses,
            install_msi_interactive,
            export_sqlite,
            current_profile_identity,
            review_msi_signature,
            list_wsl,
            export_wsl,
            import_wsl,
            restore_capacity,
            archive_page,
            preview_workflow,
            start_workflow,
            inspect_workflow,
            step_workflow,
            abandon_workflow,
            create_repository,
            backup_folder,
            backup_folder_incremental,
            list_generations,
            verify_generation,
            restore_folder,
            application_inventory,
            export_archive,
            import_archive,
            system_inventory,
            prepare_peer,
            discard_peer,
            receive_peer,
            send_peer,
            advertise_peer,
            stop_peer_discovery,
            find_peers,
            audit_repository,
            preview_selective_restore,
            execute_selective_restore,
            list_restore_roots,
            capture_preferences,
            compare_preferences,
            review_windows_settings,
            inspect_metadata,
            preview_preferences,
            apply_preferences,
            list_preference_checkpoints,
            preview_preference_recovery,
            execute_preference_recovery,
            privilege_preflight,
            preview_journal_status,
            query_journal_status,
            broker_lab_available,
            broker_lab_diagnostic,
            capture_app_inventory,
            compare_app_inventory,
            capture_vscode,
            preview_vscode_restore,
            apply_vscode_restore,
            preview_retention,
            change_retention,
            export_retired,
            preview_retired_purge,
            purge_retired,
            preview_interrupted_stages,
            quarantine_interrupted_stages,
            preview_cleanup,
            cleanup_orphans,
            discover_personal_folders,
            preview_personal_backup,
            backup_personal_folders,
            capture_permissions,
            preview_permissions,
            backup_acl_tree,
            preview_entry_permissions,
            installer_plan,
            capture_installer,
            inspect_installer,
            stage_installer,
            preview_developer,
            capture_developer,
            inspect_developer,
            stage_developer,
            wizard::wizard_overview,
            wizard::wizard_applications,
            wizard::wizard_settings,
            wizard::wizard_drives,
            wizard::wizard_start_backup,
            wizard::wizard_find_pcs,
            wizard::wizard_start_send,
            wizard::wizard_start_receive,
            wizard::wizard_continue_receive,
            wizard::wizard_status,
            wizard::wizard_cancel,
            wizard::wizard_find_backups,
            wizard::wizard_open_backup,
            wizard::wizard_start_restore,
            wizard::wizard_restart_as_administrator
        ])
        .run(tauri::generate_context!())
        .expect("Migrasoft desktop launch failed");
}
