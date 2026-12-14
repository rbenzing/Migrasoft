//! Read-only preflight. A diagnostic report is never an authorization decision.
use serde::Serialize;
use std::io;
#[derive(Debug, Serialize)]
pub struct Privilege {
    pub name: String,
    pub present: bool,
    pub enabled: bool,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub elevated: bool,
    pub elevation_type: String,
    pub session_id: u32,
    pub privileges: Vec<Privilege>,
}
#[cfg(windows)]
pub fn inspect() -> io::Result<Report> {
    let t = migrasoft_winfs::inspect_current_token()?;
    Ok(Report {
        elevated: t.elevated,
        elevation_type: t.elevation_type.into(),
        session_id: t.session_id,
        privileges: t
            .privileges
            .into_iter()
            .map(|p| Privilege {
                name: p.name.into(),
                present: p.present,
                enabled: p.enabled,
            })
            .collect(),
    })
}
#[cfg(not(windows))]
pub fn inspect() -> io::Result<Report> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows token diagnostics require Windows",
    ))
}

/// Experimental diagnostic result, not permission to execute privileged operations.
#[derive(Debug, Serialize)]
pub struct BrokerReport {
    pub worker_pid: u32,
    pub session_id: u32,
}
#[cfg(windows)]
pub fn broker_diagnostic() -> io::Result<BrokerReport> {
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|_| io::Error::other("secure randomness unavailable"))?;
    let r = migrasoft_winfs::broker::diagnostic(&hex::encode(id))?;
    Ok(BrokerReport {
        worker_pid: r.worker_pid,
        session_id: r.session_id,
    })
}
#[cfg(windows)]
pub fn broker_worker(id: &str, parent: u32) -> io::Result<()> {
    migrasoft_winfs::broker::worker(id, parent)
}

#[derive(Debug, Serialize)]
pub struct JournalPreview {
    pub drive: char,
    pub serial: String,
    pub volume: String,
    pub approval: String,
}

#[derive(Debug, Serialize)]
pub struct JournalStatus {
    pub journal_id: String,
    pub first: String,
    pub next: String,
    pub lowest_valid: String,
    pub maximum_size: String,
}

#[cfg(windows)]
fn journal_plan(
    drive: &str,
) -> io::Result<(migrasoft_winfs::broker::JournalScope, JournalPreview)> {
    migrasoft_winfs::broker::snapshot_preflight_token()?;
    let letter = match drive.as_bytes() {
        [value] if value.is_ascii_alphabetic() => char::from(value.to_ascii_uppercase()),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Enter one local drive letter",
            ));
        }
    };
    let scope = migrasoft_winfs::broker::JournalScope::observe(letter)?;
    let volume = scope.volume_guid();
    let serial = format!("{:08X}", scope.serial());
    let binding = serde_json::to_vec(&("NTFS journal status v1", letter, &volume, &serial))
        .map_err(io::Error::other)?;
    let approval = blake3::hash(&binding).to_hex().to_string();
    Ok((
        scope,
        JournalPreview {
            drive: letter,
            serial,
            volume,
            approval,
        },
    ))
}

#[cfg(windows)]
pub fn preview_journal(drive: &str) -> io::Result<JournalPreview> {
    Ok(journal_plan(drive)?.1)
}

#[cfg(windows)]
pub fn query_journal(
    drive: &str,
    approval: &str,
    confirmed: bool,
) -> io::Result<Option<JournalStatus>> {
    if !confirmed {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Explicit journal status approval required",
        ));
    }
    let (scope, preview) = journal_plan(drive)?;
    if preview.approval != approval {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The selected volume changed; preview it again",
        ));
    }
    let mut random = [0u8; 36];
    getrandom::fill(&mut random).map_err(|_| io::Error::other("Secure randomness unavailable"))?;
    let id = hex::encode(&random[..16]);
    let challenge = random[16..]
        .try_into()
        .map_err(|_| io::Error::other("Could not bind the broker request"))?;
    Ok(
        migrasoft_winfs::broker::journal_status(&id, &challenge, &scope)?.map(|journal| {
            JournalStatus {
                journal_id: journal.id.to_string(),
                first: journal.first.to_string(),
                next: journal.next.to_string(),
                lowest_valid: journal.lowest_valid.to_string(),
                maximum_size: journal.maximum_size.to_string(),
            }
        }),
    )
}

#[cfg(windows)]
pub fn journal_worker(id: &str, parent: u32) -> io::Result<()> {
    migrasoft_winfs::broker::worker_journal_status(id, parent)
}

#[cfg(not(windows))]
pub fn preview_journal(_: &str) -> io::Result<JournalPreview> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows NTFS is required",
    ))
}
#[cfg(not(windows))]
pub fn query_journal(_: &str, _: &str, _: bool) -> io::Result<Option<JournalStatus>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows NTFS is required",
    ))
}
