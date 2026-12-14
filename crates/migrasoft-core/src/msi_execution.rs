//! Explicit, interactive installation of a single independently verified MSI.
//! No archive-triggered execution, automatic elevation, external media or unattended retries.
use serde::{Deserialize, Serialize};
use std::{io, path::Path};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    pub code: String,
    pub version: String,
    pub name: String,
    pub publisher: String,
    pub sha256: String,
}
impl Expected {
    pub fn validate(&self) -> io::Result<()> {
        if !crate::install_plan::product_code(&self.code)
            || !crate::install_plan::valid_sha(&self.sha256)
            || [&self.version, &self.name, &self.publisher]
                .iter()
                .any(|s| {
                    s.is_empty()
                        || s.len() > 2048
                        || s.trim() != s.as_str()
                        || s.chars().any(char::is_control)
                })
        {
            return Err(io::Error::other(
                "Invalid independently reviewed MSI identity",
            ));
        }
        Ok(())
    }
}
#[derive(Debug, Serialize)]
pub struct InstallReport {
    pub exit_code: i32,
    pub reboot_required: bool,
    pub observed_version: Option<String>,
    pub verified_installed: bool,
    pub status: &'static str,
}
pub fn interpret_exit(code: i32, observed: Option<String>, expected: &str) -> InstallReport {
    let verified = matches!(code, 0 | 3010 | 1641) && observed.as_deref() == Some(expected);
    InstallReport {
        exit_code: code,
        reboot_required: matches!(code, 3010 | 1641),
        observed_version: observed,
        verified_installed: verified,
        status: match code {
            0 if verified => "installed_registration_verified",
            0 => "success_unverified",
            3010 | 1641 => "reboot_required_review_after_restart",
            1602 => "cancelled_inspect_before_retry",
            _ => "failed_inspect_before_retry",
        },
    }
}
#[cfg(windows)]
fn review_file(path: &Path, sha256: &str) -> io::Result<(Expected, std::fs::File)> {
    use crate::repository::{check_ancestors, checked_meta};
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{Read, Seek, SeekFrom},
        path::Component,
    };
    let bad = |message: &str| io::Error::other(message);
    if !crate::install_plan::valid_sha(sha256) {
        return Err(bad("An independently trusted SHA-256 is required"));
    }
    if migrasoft_winfs::inspect_current_token()?.elevated {
        return Err(bad("Run Migrasoft as a normal user"));
    }
    if !path.to_str().is_some_and(migrasoft_winfs::local_drive)
        || path.components().any(|p| matches!(p, Component::ParentDir | Component::CurDir))
        || path.components().any(|p| matches!(p, Component::Normal(x) if !x.to_str().is_some_and(crate::adapter::valid_component)))
        || !path.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("msi"))
    { return Err(bad("Trusted ordinary absolute local MSI path required")); }
    check_ancestors(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| bad("Dedicated staging folder required"))?;
    let only_package = || -> io::Result<bool> {
        let mut entries = fs::read_dir(parent)?;
        Ok(entries
            .next()
            .transpose()?
            .is_some_and(|entry| entry.path() == path)
            && entries.next().is_none())
    };
    if !only_package()? {
        return Err(bad(
            "Use a dedicated staging directory containing only this MSI",
        ));
    }
    let mut file = migrasoft_winfs::open_content(path)?;
    let before = file.metadata()?;
    let (identity, streams) = migrasoft_winfs::inspect(&file)?;
    if !before.is_file()
        || identity.links != 1
        || before.len() == 0
        || before.len() > crate::install_plan::MAX_PACKAGE
        || migrasoft_winfs::has_extra_streams(&streams)
    {
        return Err(bad(
            "Ordinary single-link MSI without named streams within package limits required",
        ));
    }
    let mut hash = Sha256::new();
    let mut left = before.len();
    let mut buffer = [0u8; 65536];
    while left > 0 {
        let count = left.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..count])?;
        hash.update(&buffer[..count]);
        left -= count as u64;
    }
    if file.read(&mut [0])? != 0 || hex::encode(hash.finalize()) != sha256 {
        return Err(bad("MSI hash mismatch"));
    }
    file.seek(SeekFrom::Start(0))?;
    if migrasoft_winfs::offline_trust(path, &file)? != 0 {
        return Err(bad("Cached Windows trust policy rejected package"));
    }
    let msi = migrasoft_winfs::inspect_msi(path)?;
    migrasoft_winfs::embedded_media_only(path)?;
    let observed = Expected {
        code: msi.code.to_ascii_uppercase(),
        version: msi.version,
        name: msi.name,
        publisher: msi.manufacturer,
        sha256: sha256.into(),
    };
    observed.validate()?;
    check_ancestors(path)?;
    checked_meta(path)?;
    let reopened = migrasoft_winfs::open_content(path)?;
    if migrasoft_winfs::inspect(&reopened)?.0 != identity
        || file.metadata()?.modified()? != before.modified()?
        || !only_package()?
    {
        return Err(bad("MSI staging path or content changed"));
    }
    Ok((observed, file))
}

#[cfg(windows)]
pub(crate) fn reviewed_identity(path: &Path, sha256: &str) -> io::Result<Expected> {
    review_file(path, sha256).map(|(identity, _)| identity)
}

#[cfg(windows)]
fn install_checked(
    path: &Path,
    expected: &Expected,
    approved: bool,
    launch: bool,
) -> io::Result<Option<InstallReport>> {
    use std::process::{Command, Stdio};
    let bad = |message: &str| io::Error::other(message);
    expected.validate()?;
    if !approved {
        return Err(bad("Explicit installation approval required"));
    }
    let (observed, file) = review_file(path, &expected.sha256)?;
    if !observed.code.eq_ignore_ascii_case(&expected.code)
        || observed.version != expected.version
        || observed.name != expected.name
        || observed.publisher != expected.publisher
    {
        return Err(bad("MSI identity mismatch"));
    }
    if migrasoft_winfs::product_state(&expected.code) != -1 {
        return Err(bad(
            "MSI product already known to Windows Installer; review manually",
        ));
    }
    if !launch {
        return Ok(None);
    }
    let exe = migrasoft_winfs::msiexec_executable()?;
    let cwd = exe
        .parent()
        .ok_or_else(|| bad("System directory unavailable"))?;
    // Keep read handles denying write/delete open until the interactive vendor process exits.
    // Do not kill the client or retry: MSI service-side work may outlive it.
    let status = Command::new(&exe)
        .arg("/i")
        .arg(path)
        .arg("/norestart")
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    drop(file);
    let observed = if migrasoft_winfs::product_state(&expected.code) == 5 {
        migrasoft_winfs::installed_version(&expected.code).ok()
    } else {
        None
    };
    Ok(Some(interpret_exit(
        status.code().unwrap_or(-1),
        observed,
        &expected.version,
    )))
}
#[cfg(windows)]
pub fn preflight(path: &Path, expected: &Expected) -> io::Result<()> {
    install_checked(path, expected, true, false).map(|_| ())
}
#[cfg(not(windows))]
pub fn preflight(_: &Path, _: &Expected) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows Installer required",
    ))
}
#[cfg(windows)]
pub fn install(path: &Path, expected: &Expected, approved: bool) -> io::Result<InstallReport> {
    install_checked(path, expected, approved, true)?
        .ok_or_else(|| io::Error::other("Installation not launched"))
}
#[cfg(not(windows))]
pub fn install(_: &Path, _: &Expected, _: bool) -> io::Result<InstallReport> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows Installer required",
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn expected() -> Expected {
        Expected {
            code: "{12345678-1234-1234-1234-123456789abc}".into(),
            version: "1.2.3".into(),
            name: "Test".into(),
            publisher: "Vendor".into(),
            sha256: "a".repeat(64),
        }
    }
    #[test]
    fn exact_identity() {
        let mut e = expected();
        assert!(e.validate().is_ok());
        e.publisher = "Vendor\n".into();
        assert!(e.validate().is_err());
    }
    #[test]
    fn success_requires_exact_observation() {
        assert!(interpret_exit(0, Some("1.2.3".into()), "1.2.3").verified_installed);
        assert!(!interpret_exit(0, None, "1.2.3").verified_installed);
        assert!(!interpret_exit(0, Some("2".into()), "1.2.3").verified_installed);
    }
    #[test]
    fn reboot_and_failure_distinct() {
        assert!(interpret_exit(3010, None, "1").reboot_required);
        assert!(interpret_exit(1641, None, "1").reboot_required);
        assert!(!interpret_exit(1602, Some("1".into()), "1").verified_installed);
        assert!(!interpret_exit(1603, Some("1".into()), "1").verified_installed);
    }
}
