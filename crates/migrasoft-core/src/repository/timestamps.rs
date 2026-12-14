//! Optional Windows metadata in authenticated manifests. Legacy entries omit it.
//! Dedicated, trusted restore trees only; not a privileged profile merge.
use super::{Entry, bad};
use serde::{Deserialize, Serialize};
use std::{fs::Metadata, io, path::Path};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BasicTimes {
    pub created: u64,
    pub modified: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attributes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ntfs_compressed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparse_ranges: Option<Vec<[u64; 2]>>,
}
const BASIC_ATTRIBUTE_MASK: u32 = 0x2027;
impl BasicTimes {
    pub(super) fn validate(&self) -> io::Result<()> {
        if ![self.created, self.modified]
            .iter()
            .all(|t| *t > 0 && *t <= i64::MAX as u64)
        {
            return Err(bad("invalid Windows FILETIME"));
        }
        if self
            .attributes
            .is_some_and(|a| a & !BASIC_ATTRIBUTE_MASK != 0)
        {
            return Err(bad("invalid Windows basic attributes"));
        }
        Ok(())
    }
    pub(super) fn validate_for(&self, directory: bool) -> io::Result<()> {
        self.validate()?;
        if self.ntfs_compressed.is_some() && self.attributes.is_none() {
            return Err(bad("invalid compression metadata"));
        }
        if self.sparse_ranges.is_some()
            && (directory || self.attributes.is_none() || self.ntfs_compressed != Some(false))
        {
            return Err(bad("invalid sparse metadata combination"));
        }
        Ok(())
    }
}
#[cfg(windows)]
pub(super) fn capture(m: &Metadata) -> io::Result<Option<BasicTimes>> {
    use std::os::windows::fs::MetadataExt;
    super::check_capture_attributes(m.file_attributes())?;
    let t = BasicTimes {
        created: m.creation_time(),
        modified: m.last_write_time(),
        attributes: Some(m.file_attributes() & BASIC_ATTRIBUTE_MASK),
        ntfs_compressed: if m.is_file() {
            Some(m.file_attributes() & 0x800 != 0)
        } else {
            (m.file_attributes() & 0x800 != 0).then_some(true)
        },
        sparse_ranges: None,
    };
    t.validate()?;
    Ok(Some(t))
}
#[cfg(not(windows))]
pub(super) fn capture(_m: &Metadata) -> io::Result<Option<BasicTimes>> {
    Ok(None)
}

pub(super) fn preflight<'a>(entries: impl Iterator<Item = &'a Entry>) -> io::Result<()> {
    for e in entries {
        if e.permissions.is_some() {
            return Err(bad(
                "ACL-bearing backup: permission-preserving restoration is not available yet",
            ));
        }
        if !e.named_streams.is_empty() && !cfg!(windows) {
            return Err(bad("named stream restoration requires Windows"));
        }
        if let Some(t) = &e.times {
            t.validate_for(e.directory)?;
            if !cfg!(windows) {
                return Err(bad("Windows timestamp restoration requires Windows"));
            }
        }
    }
    Ok(())
}
/// Check actual destination volume capabilities before fresh recovery or resume.
/// This is a read-only compatibility observation, not a reservation or a proof
/// that a later FSCTL will succeed (cluster size and filesystem policies matter).
pub(super) fn check_storage_destination<'a>(
    parent: &Path,
    entries: impl Iterator<Item = &'a Entry>,
) -> io::Result<()> {
    let mut compressed = false;
    let mut sparse = false;
    for e in entries {
        if let Some(t) = &e.times {
            compressed |= t.ntfs_compressed == Some(true);
            sparse |= t.sparse_ranges.is_some();
        }
    }
    if !compressed && !sparse {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let f = migrasoft_winfs::open_metadata(parent, false)?;
        let volume = migrasoft_winfs::volume::directory_volume(&f)?;
        if !volume.filesystem.eq_ignore_ascii_case("NTFS")
            || !matches!(volume.drive_type, 2 | 3)
            || (compressed && !volume.file_compression_supported)
            || (sparse && !volume.sparse_files_supported)
        {
            return Err(bad(
                "Storage-preserving recovery requires a compatible local NTFS destination",
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = parent;
        Err(bad("NTFS storage recovery requires Windows"))
    }
}
/// Set a captured directory's default before creating its children. Legacy
/// directory entries had no compressed flag and were captured uncompressed.
pub(super) fn prepare_directory(path: &Path, entry: &Entry, verify_only: bool) -> io::Result<()> {
    #[cfg(windows)]
    if let Some(times) = &entry.times {
        let handle = migrasoft_winfs::open_metadata(path, false)?;
        let (identity, listed) = migrasoft_winfs::inspect(&handle)?;
        if !handle.metadata()?.is_dir()
            || identity.attributes & 0x200 != 0
            || migrasoft_winfs::has_extra_streams(&listed)
        {
            return Err(bad("Unsupported directory storage or streams"));
        }
        let wanted = times.ntfs_compressed.unwrap_or(false);
        drop(handle);
        if wanted != (identity.attributes & 0x800 != 0) {
            if verify_only {
                return Err(bad(
                    "Restored directory compression differs; leave untouched",
                ));
            }
            migrasoft_winfs::set_directory_compression_owned(path, wanted, &identity)?;
        }
    }
    #[cfg(not(windows))]
    let _ = (path, entry, verify_only);
    Ok(())
}

/// Establish the inode's storage layout while the new file has only one name.
/// Native storage setters continue to reject files with more than one link.
pub(super) fn prepare_file_storage(path: &Path, entry: &Entry) -> io::Result<()> {
    #[cfg(windows)]
    {
        let Some(times) = &entry.times else {
            return Ok(());
        };
        let file = migrasoft_winfs::open_content(path)?;
        let (mut id, _) = migrasoft_winfs::inspect(&file)?;
        drop(file);
        if id.links != 1 {
            return Err(bad("Link appeared before storage preparation"));
        }
        if id.attributes & 0x200 != 0 && times.sparse_ranges.is_none() {
            return Err(bad("Unexpected sparse state on new file"));
        }
        if let Some(compressed) = times.ntfs_compressed
            && compressed != (id.attributes & 0x800 != 0)
        {
            migrasoft_winfs::set_file_compression_owned(path, compressed, &id)?;
            let (current, _) = migrasoft_winfs::inspect(&migrasoft_winfs::open_content(path)?)?;
            if (current.volume_serial, current.file_index, current.links)
                != (id.volume_serial, id.file_index, id.links)
            {
                return Err(bad("File changed during storage preparation"));
            }
            id = current;
        }
        if let Some(ranges) = &times.sparse_ranges {
            migrasoft_winfs::restore_sparse_ranges_owned(path, entry.size, ranges, &id)?;
        }
    }
    #[cfg(not(windows))]
    let _ = (path, entry);
    Ok(())
}

/// Reverse parent-first manifest order, so directory times are written after all
/// descendants. Existing completed trees are verified, never rewritten.
#[cfg(windows)]
pub(super) fn finish<'a>(
    root: &Path,
    entries: impl DoubleEndedIterator<Item = &'a Entry>,
    verify_only: bool,
) -> io::Result<()> {
    finish_with_links(
        root,
        entries,
        verify_only,
        &super::hard_links::Groups::new(),
        &super::hard_links::OutputLinks::default(),
    )
}

pub(super) fn finish_with_links<'a>(
    root: &Path,
    entries: impl DoubleEndedIterator<Item = &'a Entry>,
    verify_only: bool,
    groups: &super::hard_links::Groups<'_>,
    outputs: &super::hard_links::OutputLinks,
) -> io::Result<()> {
    for e in entries.rev() {
        let Some(t) = &e.times else { continue };
        t.validate_for(e.directory)?;
        #[cfg(windows)]
        {
            let mut p = root.to_path_buf();
            for component in &e.path {
                p.push(component);
            }
            super::check_ancestors(&p)?;
            if let Some(group) = groups.get(e.path.as_slice()) {
                let identity = outputs
                    .expected(*group)
                    .ok_or_else(|| bad("Unverified hard-link metadata target"))?;
                super::hard_links::finish_metadata(&p, t, e, identity, verify_only)?;
                continue;
            }
            if e.directory {
                prepare_directory(&p, e, true)?;
            }
            // Compression is a separate filesystem operation, not a DOS attribute write.
            // Legacy manifests have no assertion about compression and do not authorize a change.
            let storage_changed = {
                use std::os::windows::fs::MetadataExt;
                let observed = migrasoft_winfs::open_metadata(&p, false)?;
                let compressed = observed.metadata()?.file_attributes() & 0x800 != 0;
                drop(observed);
                match t.ntfs_compressed {
                    Some(wanted) if wanted != compressed => {
                        if verify_only || !e.named_streams.is_empty() {
                            return Err(bad("compression state differs; leave untouched"));
                        }
                        migrasoft_winfs::set_file_compression(&p, wanted)?;
                        true
                    }
                    None if compressed => {
                        return Err(bad(
                            "compressed destination unsupported for legacy or directory metadata",
                        ));
                    }
                    _ => false,
                }
            };
            // The normal restore writes logical bytes first. Apply sparseness
            // only after content verification, and never during receipt verification.
            let sparse_changed = {
                use std::os::windows::fs::MetadataExt;
                let f = if e.directory {
                    migrasoft_winfs::open_metadata(&p, false)?
                } else {
                    migrasoft_winfs::open_content(&p)?
                };
                let observed = f.metadata()?.file_attributes() & 0x200 != 0;
                let matches = if observed {
                    if let Some(r) = &t.sparse_ranges {
                        migrasoft_winfs::sparse_ranges(&f)?.as_slice() == r.as_slice()
                    } else {
                        false
                    }
                } else {
                    t.sparse_ranges.is_none()
                };
                drop(f);
                if !matches {
                    if verify_only {
                        return Err(bad("sparse allocation differs; leave untouched"));
                    }
                    let wanted = t
                        .sparse_ranges
                        .as_ref()
                        .ok_or_else(|| bad("unexpected sparse destination"))?;
                    super::selective::file_matches(&p, e)?;
                    migrasoft_winfs::restore_sparse_ranges(&p, e.size, wanted)?;
                    true
                } else {
                    false
                }
            };
            if !verify_only {
                let expected = super::streams::expected(e);
                if let Some(a) = t.attributes {
                    migrasoft_winfs::set_basic_metadata_with_streams(
                        &p,
                        t.created,
                        t.modified,
                        a,
                        e.directory,
                        &expected,
                    )?;
                } else {
                    migrasoft_winfs::set_basic_times_with_streams(
                        &p,
                        t.created,
                        t.modified,
                        e.directory,
                        &expected,
                    )?;
                }
            }
            let f = migrasoft_winfs::open_metadata(&p, false)?;
            let observed = f.metadata()?;
            let (identity, listed) = migrasoft_winfs::inspect(&f)?;
            if (!e.directory && identity.links != 1)
                || !migrasoft_winfs::match_named_streams(&listed, &super::streams::expected(e))
            {
                return Err(bad("unexpected links or streams in timestamp target"));
            }
            super::streams::verify(&p, e)?;
            let actual = capture(&observed)?.ok_or_else(|| bad("missing Windows metadata"))?;
            if observed.is_dir() != e.directory
                || actual.created != t.created
                || actual.modified != t.modified
                || t.attributes.is_some_and(|a| actual.attributes != Some(a))
                || t.ntfs_compressed
                    .is_some_and(|c| actual.ntfs_compressed.unwrap_or(false) != c)
            {
                return Err(bad("restored basic metadata differs"));
            }
            drop(f);
            if let Some(wanted) = &t.sparse_ranges {
                let f = migrasoft_winfs::open_content(&p)?;
                if migrasoft_winfs::sparse_ranges(&f)?.as_slice() != wanted.as_slice() {
                    return Err(bad("restored sparse allocation differs"));
                }
            }
            if !e.directory
                && (storage_changed
                    || sparse_changed
                    || t.ntfs_compressed == Some(true)
                    || t.sparse_ranges.is_some())
            {
                super::selective::file_matches(&p, e)?;
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (root, verify_only, groups, outputs);
            return Err(bad("Windows timestamp restoration requires Windows"));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_manifest_entry_serialization_is_unchanged() {
        let old = r#"{"path":["a"],"directory":true,"size":0,"chunks":[],"digest":""}"#;
        let e: Entry = serde_json::from_str(old).unwrap();
        assert_eq!(e.times, None);
        assert_eq!(serde_json::to_string(&e).unwrap(), old);
    }
    #[test]
    fn filetime_sentinels_rejected() {
        for t in [0, u64::MAX, 1u64 << 63] {
            assert!(
                BasicTimes {
                    created: t,
                    modified: 1,
                    attributes: None,
                    ntfs_compressed: None,
                    sparse_ranges: None
                }
                .validate()
                .is_err()
            );
            assert!(
                BasicTimes {
                    created: 1,
                    modified: t,
                    attributes: None,
                    ntfs_compressed: None,
                    sparse_ranges: None
                }
                .validate()
                .is_err()
            );
        }
        assert!(
            BasicTimes {
                created: 1,
                modified: i64::MAX as u64,
                attributes: None,
                ntfs_compressed: None,
                sparse_ranges: None
            }
            .validate()
            .is_ok()
        );
    }
    #[test]
    fn legacy_times_remain_identical() {
        let raw = r#"{"created":1,"modified":2}"#;
        let t: BasicTimes = serde_json::from_str(raw).unwrap();
        assert_eq!(t.attributes, None);
        assert_eq!(serde_json::to_string(&t).unwrap(), raw);
    }
    #[test]
    fn attribute_allowlist() {
        for a in [0, 1, 2, 4, 0x20, 0x2000, 0x2027] {
            assert!(
                BasicTimes {
                    created: 1,
                    modified: 2,
                    attributes: Some(a),
                    ntfs_compressed: None,
                    sparse_ranges: None
                }
                .validate()
                .is_ok()
            );
        }
        for a in [0x10, 0x80, 0x400, 0x800, 0x4000, u32::MAX] {
            assert!(
                BasicTimes {
                    created: 1,
                    modified: 2,
                    attributes: Some(a),
                    ntfs_compressed: None,
                    sparse_ranges: None
                }
                .validate()
                .is_err()
            );
        }
    }
    #[test]
    fn compression_metadata_is_explicit_and_file_only() {
        let raw = r#"{"created":1,"modified":2,"attributes":0,"ntfs_compressed":true}"#;
        let mut t: BasicTimes = serde_json::from_str(raw).unwrap();
        assert_eq!(t.ntfs_compressed, Some(true));
        assert!(t.validate_for(false).is_ok());
        assert!(t.validate_for(true).is_ok());
        assert_eq!(serde_json::to_string(&t).unwrap(), raw);
        t.ntfs_compressed = Some(false);
        assert!(t.validate_for(false).is_ok());
        t.attributes = None;
        assert!(t.validate_for(false).is_err());
    }
    #[test]
    fn sparse_metadata_is_explicit_file_only_and_uncompressed() {
        let raw = r#"{"created":1,"modified":2,"attributes":0,"ntfs_compressed":false,"sparse_ranges":[]}"#;
        let mut t: BasicTimes = serde_json::from_str(raw).unwrap();
        assert_eq!(serde_json::to_string(&t).unwrap(), raw);
        assert!(t.validate_for(false).is_ok());
        assert!(t.validate_for(true).is_err());
        t.ntfs_compressed = Some(true);
        assert!(t.validate_for(false).is_err());
    }
    #[test]
    fn exact_integer_roundtrip() {
        let t = BasicTimes {
            created: 133_900_000_000_000_001,
            modified: 133_900_000_000_000_009,
            attributes: Some(0x2027),
            ntfs_compressed: None,
            sparse_ranges: None,
        };
        assert_eq!(
            serde_json::from_str::<BasicTimes>(&serde_json::to_string(&t).unwrap()).unwrap(),
            t
        );
    }
}
