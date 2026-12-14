//! Explicit, current-user WSL vendor operations. Never unregister, start, or stop a distro.
use serde::Serialize;
use std::{io, path::Path};
#[derive(Debug, Serialize)]
pub struct Distro {
    pub name: String,
    pub version: u32,
}
#[derive(Debug, Serialize)]
pub struct ExportReport {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}
#[derive(Debug, Serialize)]
pub struct ImportReport {
    pub name: String,
    pub directory: String,
    pub sha256: String,
    pub registered: bool,
}
/// Conservative subset of WSL names. Prevent switches and ambiguous display strings.
pub fn valid_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(*c, b'-' | b'_' | b'.'))
        && !s.ends_with('.')
}
#[cfg(not(windows))]
fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "Windows WSL required")
}
#[cfg(windows)]
mod native {
    use super::*;
    use crate::repository::{check_ancestors, checked_meta, existing_dir};
    use sha2::{Digest, Sha256};
    use std::{
        fs::{self, File},
        io::Read,
        os::windows::process::CommandExt,
        path::PathBuf,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    fn bad(s: &str) -> io::Error {
        io::Error::other(s)
    }
    fn normal_user() -> io::Result<()> {
        if migrasoft_winfs::inspect_current_token()?.elevated {
            return Err(bad("Reopen Migrasoft without elevation for WSL operations"));
        }
        Ok(())
    }
    // Registry is a conservative preflight observation, not a supported WSL management contract.
    // The actual vendor command independently rejects duplicate or missing names.
    pub fn list() -> io::Result<Vec<Distro>> {
        use winreg::{RegKey, enums::*};
        normal_user()?;
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        let root = match hk.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss") {
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e),
        };
        let mut out = vec![];
        let mut names = std::collections::HashSet::new();
        for k in root.enum_keys() {
            let k = k?;
            if !k.starts_with('{') || !k.ends_with('}') {
                continue;
            }
            let entry = root.open_subkey(k)?;
            let name: String = entry.get_value("DistributionName")?;
            let version: u32 = entry.get_value("Version")?;
            if name.is_empty()
                || name.len() > 1024
                || name.chars().any(char::is_control)
                || !names.insert(name.to_ascii_lowercase())
                || out.len() >= 256
            {
                return Err(bad("invalid or ambiguous WSL registrations"));
            }
            out.push(Distro { name, version });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
    fn local(path: &Path) -> io::Result<()> {
        if !path.to_str().is_some_and(migrasoft_winfs::local_drive)
            || path.components().any(|p| {
                matches!(
                    p,
                    std::path::Component::ParentDir | std::path::Component::CurDir
                )
            })
            || path
                .components()
                .filter_map(|p| {
                    if let std::path::Component::Normal(x) = p {
                        x.to_str()
                    } else {
                        None
                    }
                })
                .any(|x| !crate::adapter::valid_component(x))
        {
            return Err(bad("ordinary absolute local drive path required"));
        }
        Ok(())
    }
    fn fresh_dir(path: &Path) -> io::Result<PathBuf> {
        local(path)?;
        let parent = path
            .parent()
            .ok_or_else(|| bad("destination parent required"))?;
        existing_dir(parent)?;
        let name = path
            .file_name()
            .and_then(|x| x.to_str())
            .filter(|x| crate::adapter::valid_component(x))
            .ok_or_else(|| bad("invalid destination directory"))?;
        let p = parent.join(name);
        fs::create_dir(&p)?;
        check_ancestors(&p)?;
        Ok(p)
    }
    fn vendor(args: &[&std::ffi::OsStr]) -> io::Result<()> {
        let exe = migrasoft_winfs::wsl_executable()?;
        let parent = exe
            .parent()
            .ok_or_else(|| bad("system directory unavailable"))?;
        let mut child = Command::new(&exe)
            .args(args)
            .current_dir(parent)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => {
                    return Err(io::Error::other(format!(
                        "WSL returned {status}; output or registration may be incomplete. Inspect manually."
                    )));
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
            }
            if start.elapsed() >= Duration::from_secs(4 * 60 * 60) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(bad(
                    "WSL client timed out; server-side operation may continue. Inspect manually; do not retry blindly.",
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    fn open_tar(path: &Path) -> io::Result<File> {
        local(path)?;
        check_ancestors(path)?;
        if !path
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("tar"))
        {
            return Err(bad("WSL TAR export required"));
        }
        let m = checked_meta(path)?;
        let f = migrasoft_winfs::open_content(path)?;
        let (id, _) = migrasoft_winfs::inspect(&f)?;
        if !m.is_file()
            || id.links != 1
            || m.len() != f.metadata()?.len()
            || m.len() == 0
            || m.len() > crate::developer::MAX_TOTAL
        {
            return Err(bad("ordinary single-link TAR within 16 GiB limit required"));
        }
        Ok(f)
    }
    fn hash(f: &mut File) -> io::Result<(u64, String)> {
        let before = f.metadata()?;
        let mut h = Sha256::new();
        let mut left = before.len();
        let mut buf = [0u8; 65536];
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            f.read_exact(&mut buf[..n])?;
            h.update(&buf[..n]);
            left -= n as u64;
        }
        let after = f.metadata()?;
        if f.read(&mut [0])? != 0
            || after.len() != before.len()
            || after.modified()? != before.modified()?
        {
            return Err(bad("WSL TAR changed while hashing"));
        }
        Ok((before.len(), hex::encode(h.finalize())))
    }
    pub fn export(name: &str, directory: &Path, approved: bool) -> io::Result<ExportReport> {
        normal_user()?;
        if !approved
            || !valid_name(name)
            || !list()?
                .iter()
                .any(|d| d.name == name && matches!(d.version, 1 | 2))
        {
            return Err(bad(
                "explicit approval and exact observed supported WSL distribution required",
            ));
        }
        let dest = fresh_dir(directory)?;
        let output = dest.join("distribution.tar");
        vendor(&["--export".as_ref(), name.as_ref(), output.as_os_str()])?;
        let mut f = open_tar(&output)?;
        let (size, sha256) = hash(&mut f)?;
        Ok(ExportReport {
            path: output
                .to_str()
                .ok_or_else(|| bad("invalid output path"))?
                .into(),
            sha256,
            size,
        })
    }
    pub fn import(
        name: &str,
        tar: &Path,
        directory: &Path,
        expected: &str,
        approved: bool,
    ) -> io::Result<ImportReport> {
        normal_user()?;
        if !approved || !valid_name(name) || !crate::install_plan::valid_sha(expected) {
            return Err(bad(
                "explicit approval, safe new WSL name and independently reviewed hash required",
            ));
        }
        if list()?.iter().any(|d| d.name.eq_ignore_ascii_case(name)) {
            return Err(bad("WSL name already registered"));
        }
        let mut f = open_tar(tar)?;
        let (_, digest) = hash(&mut f)?;
        if digest != expected {
            return Err(bad("WSL TAR hash mismatch"));
        }
        let dest = fresh_dir(directory)?;
        if list()?.iter().any(|d| d.name.eq_ignore_ascii_case(name)) {
            return Err(bad(
                "WSL name registered during preflight; directory retained",
            ));
        }
        // Keep the deny-write/delete sharing handle open until WSL exits. Parent paths must remain trusted and quiescent.
        vendor(&[
            "--import".as_ref(),
            name.as_ref(),
            dest.as_os_str(),
            tar.as_os_str(),
            "--version".as_ref(),
            "2".as_ref(),
        ])?;
        drop(f);
        let registered = list()?.iter().any(|d| d.name == name && d.version == 2);
        if !registered {
            return Err(bad(
                "WSL exited successfully but registration not confirmed. Inspect manually.",
            ));
        }
        Ok(ImportReport {
            name: name.into(),
            directory: dest
                .to_str()
                .ok_or_else(|| bad("invalid destination path"))?
                .into(),
            sha256: digest,
            registered,
        })
    }
}
#[cfg(windows)]
pub use native::{export, import, list};
#[cfg(not(windows))]
pub fn list() -> io::Result<Vec<Distro>> {
    Err(unsupported())
}
#[cfg(not(windows))]
pub fn export(_: &str, _: &Path, _: bool) -> io::Result<ExportReport> {
    Err(unsupported())
}
#[cfg(not(windows))]
pub fn import(_: &str, _: &Path, _: &Path, _: &str, _: bool) -> io::Result<ImportReport> {
    Err(unsupported())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricted_names() {
        for name in ["Ubuntu", "Ubuntu-24.04", "dev_2"] {
            assert!(valid_name(name));
        }
        for name in [
            "", "--import", "-x", "x y", "x\n", "x.", "../x", "a/b", "a\\b", "a\"b", ".hidden", "é",
        ] {
            assert!(!valid_name(name));
        }
        assert!(!valid_name(&"x".repeat(65)));
    }
    #[cfg(not(windows))]
    #[test]
    fn unsupported_platform() {
        assert!(list().is_err());
        assert!(export("Ubuntu", Path::new("x"), true).is_err());
        assert!(
            import(
                "Ubuntu",
                Path::new("x.tar"),
                Path::new("x"),
                &"0".repeat(64),
                true
            )
            .is_err()
        );
    }
}
