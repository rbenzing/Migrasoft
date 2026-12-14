//! Read-only proof of the currently logged-in profile identity. No account writes.
use serde::Serialize;
use std::io;
#[derive(Debug, Serialize)]
pub struct IdentityReport {
    pub sid: String,
    pub token_profile: String,
    pub registry_profile: Option<String>,
    pub path_matches: bool,
    pub eligible: bool,
    pub elevated: bool,
}
#[cfg(windows)]
pub fn current() -> io::Result<IdentityReport> {
    use crate::{
        profile_map::{valid_account_sid, valid_profile_path},
        repository::existing_dir,
    };
    use std::path::Path;
    let t = migrasoft_winfs::current_identity()?;
    let inventory = crate::system::discover();
    let matching: Vec<_> = inventory
        .profiles
        .iter()
        .filter(|p| p.sid == t.sid)
        .collect();
    let registry_profile = if matching.len() == 1 {
        Some(matching[0].path.clone())
    } else {
        None
    };
    let path_matches = if let Some(p) = &registry_profile {
        if valid_profile_path(p)
            && valid_profile_path(&t.profile_path)
            && migrasoft_winfs::local_drive(p)
            && migrasoft_winfs::local_drive(&t.profile_path)
        {
            match (
                existing_dir(Path::new(p)),
                existing_dir(Path::new(&t.profile_path)),
            ) {
                (Ok(a), Ok(b)) => {
                    let a = migrasoft_winfs::open_metadata(&a, false)?;
                    let b = migrasoft_winfs::open_metadata(&b, false)?;
                    let x = migrasoft_winfs::inspect(&a)?.0;
                    let y = migrasoft_winfs::inspect(&b)?.0;
                    x.volume_serial == y.volume_serial && x.file_index == y.file_index
                }
                _ => false,
            }
        } else {
            false
        }
    } else {
        false
    };
    let eligible = valid_account_sid(&t.sid) && path_matches && !t.elevated;
    Ok(IdentityReport {
        sid: t.sid,
        token_profile: t.profile_path,
        registry_profile,
        path_matches,
        eligible,
        elevated: t.elevated,
    })
}
#[cfg(not(windows))]
pub fn current() -> io::Result<IdentityReport> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows process token required",
    ))
}
#[cfg(all(test, not(windows)))]
mod tests {
    #[test]
    fn unsupported() {
        assert!(super::current().is_err());
    }
}
