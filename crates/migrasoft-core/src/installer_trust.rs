//! Local file hash and Windows trust policy review. Not authorization to install.
use serde::Serialize;
use std::{io, path::Path};
#[derive(Debug, Serialize)]
pub struct TrustReview {
    pub sha256: String,
    pub size: u64,
    pub policy_accepted: bool,
    pub policy_status: String,
    pub revocation_mode: &'static str,
    pub note: &'static str,
}
pub fn status_text(code: u32) -> String {
    format!("0x{code:08X}")
}
#[cfg(windows)]
pub fn review(path: &Path, expected: &str) -> io::Result<TrustReview> {
    use crate::repository::{check_ancestors, checked_meta};
    use sha2::{Digest, Sha256};
    use std::io::{Read, Seek, SeekFrom};
    let bad = |s| io::Error::new(io::ErrorKind::InvalidData, s);
    if !crate::install_plan::valid_sha(expected)||!path.to_str().is_some_and(migrasoft_winfs::local_drive)||path.components().any(|p|matches!(p,std::path::Component::ParentDir|std::path::Component::CurDir))||path.components().any(|p|matches!(p,std::path::Component::Normal(x) if !x.to_str().is_some_and(crate::adapter::valid_component)))||!path.extension().and_then(|x|x.to_str()).is_some_and(|x|x.eq_ignore_ascii_case("msi")){return Err(bad("local MSI and independent lowercase SHA-256 required"));}
    check_ancestors(path)?;
    let canonical = std::fs::canonicalize(path)?;
    check_ancestors(&canonical)?;
    let mut f = migrasoft_winfs::open_content(&canonical)?;
    let before = f.metadata()?;
    let (identity, _) = migrasoft_winfs::inspect(&f)?;
    if !before.is_file()
        || identity.links != 1
        || before.len() == 0
        || before.len() > crate::install_plan::MAX_PACKAGE
    {
        return Err(bad(
            "ordinary single-link MSI within package size limit required",
        ));
    }
    let mut hash = Sha256::new();
    let mut remaining = before.len();
    let mut buf = [0u8; 65536];
    while remaining > 0 {
        let n = remaining.min(buf.len() as u64) as usize;
        f.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        remaining -= n as u64;
    }
    if f.read(&mut [0])? != 0 || hex::encode(hash.finalize()) != expected {
        return Err(bad("MSI SHA-256 mismatch"));
    }
    f.seek(SeekFrom::Start(0))?;
    let code = migrasoft_winfs::offline_trust(&canonical, &f)?;
    let after = f.metadata()?;
    let (id_after, _) = migrasoft_winfs::inspect(&f)?;
    let other = migrasoft_winfs::open_content(&canonical)?;
    let (path_id, _) = migrasoft_winfs::inspect(&other)?;
    check_ancestors(&canonical)?;
    checked_meta(&canonical)?;
    if identity != id_after
        || identity != path_id
        || before.len() != after.len()
        || before.modified()? != after.modified()?
    {
        return Err(bad("MSI changed during review"));
    }
    Ok(TrustReview {
        sha256: expected.into(),
        size: before.len(),
        policy_accepted: code == 0,
        policy_status: status_text(code),
        revocation_mode: "cached chain revocation only",
        note: "Point-in-time Windows trust policy observation, not independent publisher provenance or authorization to execute. Offline revocation information may be stale or unavailable.",
    })
}
#[cfg(not(windows))]
pub fn review(_: &Path, _: &str) -> io::Result<TrustReview> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows Authenticode required",
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_is_exact() {
        assert_eq!(status_text(0), "0x00000000");
        assert_eq!(status_text(0x800b0100), "0x800B0100");
    }
    #[cfg(not(windows))]
    #[test]
    fn no_non_windows_trust() {
        assert!(review(Path::new("x.msi"), &"0".repeat(64)).is_err());
    }
}
