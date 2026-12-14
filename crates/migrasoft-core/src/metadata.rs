//! Read-only metadata capability probe. No hydration or security descriptor writes.
use serde::Serialize;
use std::{io, path::Path};
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AttributeReport {
    pub readonly: bool,
    pub hidden: bool,
    pub system: bool,
    pub archive: bool,
    pub sparse: bool,
    pub reparse: bool,
    pub compressed: bool,
    pub offline: bool,
    pub encrypted: bool,
    pub recall_on_open: bool,
    pub recall_on_data_access: bool,
}
impl AttributeReport {
    pub fn from_bits(bits: u32) -> Self {
        let has = |mask| bits & mask != 0;
        Self {
            readonly: has(0x1),
            hidden: has(0x2),
            system: has(0x4),
            archive: has(0x20),
            sparse: has(0x200),
            reparse: has(0x400),
            compressed: has(0x800),
            offline: has(0x1000),
            encrypted: has(0x4000),
            recall_on_open: has(0x40000),
            recall_on_data_access: has(0x400000),
        }
    }
    pub fn requires_special_capture(&self) -> bool {
        self.sparse
            || self.reparse
            || self.compressed
            || self.offline
            || self.encrypted
            || self.recall_on_open
            || self.recall_on_data_access
    }
}
#[derive(Debug, Serialize)]
pub struct StreamReport {
    pub name: String,
    pub size: String,
    pub allocated: String,
}
#[derive(Debug, Serialize)]
pub struct NativeDetails {
    pub volume_serial: String,
    pub file_index: String,
    pub links: u32,
    pub filesystem: String,
    pub local_volume_guid: String,
    pub supports_compression: bool,
    pub supports_sparse_files: bool,
    pub streams: Vec<StreamReport>,
    pub security_sddl: Option<String>,
    pub security_warning: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct MetadataReport {
    pub directory: bool,
    pub bytes: u64,
    pub attributes: AttributeReport,
    pub creation_filetime: String,
    pub modified_filetime: String,
    pub accessed_filetime: String,
    pub special_capture_required: bool,
    pub native: Option<NativeDetails>,
    pub native_warning: Option<String>,
}
#[cfg(windows)]
pub fn probe(path: &Path) -> io::Result<MetadataReport> {
    use std::os::windows::fs::MetadataExt;
    let s = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Unicode path required"))?;
    if !crate::profile_map::valid_profile_path(s) || !migrasoft_winfs::local_drive(s) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ordinary absolute local path required",
        ));
    }
    // Ancestors must be safe; final entry is observed without following a symlink.
    crate::repository::check_ancestors(
        path.parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "parent required"))?,
    )?;
    let mut m = std::fs::symlink_metadata(path)?;
    let mut attributes = AttributeReport::from_bits(m.file_attributes());
    let mut special_capture_required = attributes.requires_special_capture();
    let mut native = None;
    let mut native_warning = None;
    if attributes.reparse
        || attributes.offline
        || attributes.encrypted
        || attributes.recall_on_open
        || attributes.recall_on_data_access
    {
        native_warning =
            Some("Special entry not opened; stream and security details unavailable".into());
    } else {
        match migrasoft_winfs::open_metadata(path, false).and_then(|file| {
            let (identity, streams) = migrasoft_winfs::inspect(&file)?;
            let volume = migrasoft_winfs::volume::entry_volume(&file)?;
            let observed = file.metadata()?;
            if !matches!(volume.drive_type, 2 | 3)
                || volume.serial != identity.volume_serial
                || observed.file_attributes() != identity.attributes
                || observed.is_dir() != m.is_dir()
                || observed.len() != m.len()
                || observed.creation_time() != m.creation_time()
                || observed.last_write_time() != m.last_write_time()
            {
                return Err(io::Error::other(
                    "Entry or volume changed during inspection",
                ));
            }
            // Separate read-control handle may fail on a file that otherwise allows attribute access.
            let security = migrasoft_winfs::open_metadata(path, true).and_then(|secured| {
                let (other, _) = migrasoft_winfs::inspect(&secured)?;
                if other != identity {
                    return Err(io::Error::other("Entry changed during inspection"));
                }
                migrasoft_winfs::security_sddl(&secured)
            });
            if migrasoft_winfs::inspect(&file)?.0 != identity {
                return Err(io::Error::other("Entry identity changed during inspection"));
            }
            m = observed;
            attributes = AttributeReport::from_bits(identity.attributes);
            special_capture_required = attributes.requires_special_capture()
                || (!m.is_dir() && identity.links > 1)
                || migrasoft_winfs::has_extra_streams(&streams);
            let (security_sddl, security_warning) = match security {
                Ok(value) => (Some(value), None),
                Err(e) => (None, Some(format!("Security descriptor unavailable: {e}"))),
            };
            Ok(NativeDetails {
                volume_serial: format!("{:08x}", identity.volume_serial),
                file_index: format!("{:016x}", identity.file_index),
                links: identity.links,
                filesystem: volume.filesystem,
                local_volume_guid: volume.guid_root,
                supports_compression: volume.file_compression_supported,
                supports_sparse_files: volume.sparse_files_supported,
                streams: streams
                    .into_iter()
                    .map(|s| StreamReport {
                        name: s.name,
                        size: s.size.to_string(),
                        allocated: s.allocated.to_string(),
                    })
                    .collect(),
                security_sddl,
                security_warning,
            })
        }) {
            Ok(details) => native = Some(details),
            Err(e) => {
                special_capture_required = true;
                native_warning = Some(format!("Native details unavailable: {e}"));
            }
        }
    }
    Ok(MetadataReport {
        directory: m.is_dir(),
        bytes: m.len(),
        attributes,
        creation_filetime: m.creation_time().to_string(),
        modified_filetime: m.last_write_time().to_string(),
        accessed_filetime: m.last_access_time().to_string(),
        special_capture_required,
        native,
        native_warning,
    })
}
#[cfg(not(windows))]
pub fn probe(_path: &Path) -> io::Result<MetadataReport> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows required",
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_independent() {
        let r = AttributeReport::from_bits(0x1 | 0x2 | 0x20);
        assert!(r.readonly && r.hidden && r.archive);
        assert!(!r.requires_special_capture());
        assert!(!r.system && !r.sparse && !r.reparse);
    }
    #[test]
    fn special_flags() {
        for b in [0x200, 0x400, 0x800, 0x1000, 0x4000, 0x40000, 0x400000] {
            assert!(AttributeReport::from_bits(b).requires_special_capture());
        }
        assert!(!AttributeReport::from_bits(0).requires_special_capture());
    }
    #[cfg(windows)]
    #[test]
    fn native_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("fixture.txt");
        std::fs::write(&p, b"hello").unwrap();
        let r = probe(&p).unwrap();
        assert_eq!(r.bytes, 5);
        assert!(!r.directory);
        assert!(r.modified_filetime.parse::<u64>().unwrap() > 0);
        let native = r.native.unwrap();
        assert!(!native.filesystem.is_empty());
        assert!(native.local_volume_guid.starts_with(r"\\?\Volume{"));
        assert_eq!(native.links, 1);
    }
}
