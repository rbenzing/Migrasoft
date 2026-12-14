//! Non-elevated, read-only VSS candidate preflight. Never creates a snapshot or
//! delegates access. Observations must be re-established within future broker authorization.
use serde::Serialize;
use std::io;
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Location {
    pub path: String,
    pub volume: String,
    pub relative: String,
    pub filesystem: String,
    pub serial: u32,
    pub file_index: String,
    pub drive_type: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub source: Location,
    pub destination: Location,
    pub candidate: bool,
    pub note: &'static str,
}
#[cfg(any(windows, test))]
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
#[cfg(any(windows, test))]
fn evaluate(source: Location, destination: Location) -> io::Result<Preview> {
    if source.relative.is_empty()
        || destination.relative.is_empty()
        || !source
            .relative
            .split('\\')
            .all(crate::adapter::valid_component)
        || !destination
            .relative
            .split('\\')
            .all(crate::adapter::valid_component)
    {
        return Err(invalid(
            "Select ordinary directories below their volume roots",
        ));
    }
    // Conservative initial scope: separate volumes, fixed NTFS source and local
    // NTFS destination. Other storage remains available for ordinary backup.
    let candidate = source.drive_type == 3
        && matches!(destination.drive_type, 2 | 3)
        && source.filesystem.eq_ignore_ascii_case("NTFS")
        && destination.filesystem.eq_ignore_ascii_case("NTFS")
        && !source.volume.eq_ignore_ascii_case(&destination.volume)
        && source.serial != destination.serial;
    Ok(Preview {
        source,
        destination,
        candidate,
        note: if candidate {
            "Candidate only: provider support, writer consistency, authorization and native execution are unverified. No snapshot created."
        } else {
            "Initial snapshot candidate requires fixed NTFS source and a separate local NTFS destination volume."
        },
    })
}
#[cfg(windows)]
mod guarded {
    use super::*;
    use crate::{
        profile_map::valid_profile_path,
        repository::{check_ancestors, existing_dir},
    };
    use migrasoft_winfs::{
        FileIdentity,
        broker::{SnapshotPreflightToken, snapshot_preflight_token},
        open_destination_creation_guard, open_directory_list_guard,
        volume::VolumeLocation,
    };
    use std::{
        fs::File,
        path::{Path, PathBuf},
    };

    #[cfg(test)]
    use migrasoft_winfs::open_directory_guard;

    type DirectoryOpen = fn(&Path) -> io::Result<File>;

    struct Guard {
        requested: PathBuf,
        path: PathBuf,
        file: File,
        identity: FileIdentity,
        volume: VolumeLocation,
        open_directory: DirectoryOpen,
    }

    impl Guard {
        fn open(path: &str, open_directory: DirectoryOpen) -> io::Result<Self> {
            if !valid_profile_path(path) || !migrasoft_winfs::local_drive(path) {
                return Err(invalid("Ordinary local absolute directory required"));
            }
            let requested = PathBuf::from(path);
            let canonical = existing_dir(&requested)?;
            let file = open_directory(&canonical)?;
            let identity = migrasoft_winfs::inspect(&file)?.0;
            let volume = migrasoft_winfs::volume::directory_volume(&file)?;
            Ok(Self {
                requested,
                path: canonical,
                file,
                identity,
                volume,
                open_directory,
            })
        }

        fn observe(&self) -> io::Result<Location> {
            check_ancestors(&self.requested)?;
            check_ancestors(&self.path)?;
            // Reopen the requested path with the original access mask so a
            // remapped path or revoked directory access cannot pass via the cached handle.
            let requested = (self.open_directory)(&self.requested)?;
            let canonical = (self.open_directory)(&self.path)?;
            for file in [&self.file, &requested, &canonical] {
                if migrasoft_winfs::inspect(file)?.0 != self.identity
                    || migrasoft_winfs::volume::directory_volume(file)? != self.volume
                {
                    return Err(invalid("Pinned directory or volume changed"));
                }
            }
            if self.identity.volume_serial != self.volume.serial {
                return Err(invalid("Directory volume serial mismatch"));
            }
            Ok(Location {
                path: self
                    .path
                    .to_str()
                    .ok_or_else(|| invalid("Non-Unicode path"))?
                    .to_owned(),
                volume: self.volume.guid_root.clone(),
                relative: self.volume.relative.clone(),
                filesystem: self.volume.filesystem.clone(),
                serial: self.volume.serial,
                file_index: self.identity.file_index.to_string(),
                drive_type: self.volume.drive_type,
            })
        }
    }
    /// Retains both directory handles; cannot create a snapshot or elevate.
    /// Not a handle-relative walker and not sufficient for privileged traversal.
    pub(crate) struct GuardedPlan {
        source: Guard,
        destination: Guard,
        token: SnapshotPreflightToken,
    }
    impl GuardedPlan {
        pub(crate) fn open(source: &str, destination: &str) -> io::Result<Self> {
            let token = snapshot_preflight_token()?;
            let source = Guard::open(source, open_directory_list_guard)?;
            let destination = Guard::open(destination, open_destination_creation_guard)?;
            Ok(Self {
                source,
                destination,
                token,
            })
        }

        fn check_token(&self) -> io::Result<()> {
            if snapshot_preflight_token()? != self.token {
                return Err(invalid("Snapshot preflight caller token changed"));
            }
            Ok(())
        }

        #[cfg(any(test, feature = "vss-broker-transport-lab"))]
        pub(crate) fn observe_source_access(
            &self,
        ) -> io::Result<crate::snapshot_source::SourceCensus> {
            self.check_token()?;
            let source = self.source.observe()?;
            let census = crate::snapshot_source::observe(&source)?;
            if self.source.observe()? != source {
                return Err(invalid("Source path changed during access census"));
            }
            self.check_token()?;
            Ok(census)
        }

        pub(crate) fn observe(&self) -> io::Result<Preview> {
            self.check_token()?;
            let result = evaluate(self.source.observe()?, self.destination.observe()?)?;
            self.check_token()?;
            Ok(result)
        }
    }

    #[test]
    #[ignore = "requires a listable NTFS source with a descendant that denies content read"]
    fn native_snapshot_source_rejects_denied_descendant() {
        let source = std::env::var("MIGRASOFT_VSS_TEST_DENIED_DESCENDANT").unwrap();
        let destination = std::env::var("MIGRASOFT_VSS_TEST_DESTINATION").unwrap();
        let plan = GuardedPlan::open(&source, &destination).unwrap();
        assert!(plan.observe().unwrap().candidate);
        assert_eq!(
            plan.observe_source_access().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    #[ignore = "requires an NTFS ACL fixture that grants read attributes and denies list directory"]
    fn native_snapshot_source_requires_list_access() {
        let path = std::env::var("MIGRASOFT_VSS_TEST_DENIED_LIST").unwrap();
        let path = Path::new(&path);
        snapshot_preflight_token().unwrap();
        assert!(open_directory_guard(path).is_ok());
        assert_eq!(
            open_directory_list_guard(path).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    #[test]
    #[ignore = "requires two destination ACL fixtures and a readable source on a separate NTFS volume"]
    fn native_snapshot_destination_requires_creation_access() {
        let source = std::env::var("MIGRASOFT_VSS_TEST_SOURCE").unwrap();
        for variable in [
            "MIGRASOFT_VSS_TEST_DENIED_ADD_FILE",
            "MIGRASOFT_VSS_TEST_DENIED_ADD_DIRECTORY",
        ] {
            let destination = std::env::var(variable).unwrap();
            assert!(open_directory_guard(Path::new(&destination)).is_ok());
            assert_eq!(
                preview(&source, &destination).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
        }
    }

    #[test]
    #[ignore = "requires two separate NTFS volumes and an isolated empty writable destination"]
    fn native_snapshot_destination_preflight_leaves_directory_empty() {
        let source = std::env::var("MIGRASOFT_VSS_TEST_SOURCE").unwrap();
        let destination = std::env::var("MIGRASOFT_VSS_TEST_DESTINATION").unwrap();
        assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
        assert!(preview(&source, &destination).unwrap().candidate);
        assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
    }
}
#[cfg(windows)]
pub(crate) use guarded::GuardedPlan;
#[cfg(windows)]
pub fn preview(source: &str, destination: &str) -> io::Result<Preview> {
    GuardedPlan::open(source, destination)?.observe()
}
#[cfg(not(windows))]
pub fn preview(_source: &str, _destination: &str) -> io::Result<Preview> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows required",
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn location(volume: &str) -> Location {
        Location {
            path: r"C:\Data".into(),
            volume: volume.into(),
            relative: "Data".into(),
            filesystem: "NTFS".into(),
            serial: if volume.eq_ignore_ascii_case("a") {
                1
            } else {
                2
            },
            file_index: "2".into(),
            drive_type: 3,
        }
    }
    #[test]
    fn separate_volumes_candidate_only() {
        assert!(evaluate(location("a"), location("b")).unwrap().candidate);
    }
    #[test]
    fn same_volume_alias_is_not_candidate() {
        assert!(!evaluate(location("a"), location("A")).unwrap().candidate);
    }
    #[test]
    fn same_serial_conservative_rejection() {
        let mut b = location("b");
        b.serial = 1;
        assert!(!evaluate(location("a"), b).unwrap().candidate);
    }
    #[test]
    fn non_ntfs_or_removable_source_is_not_candidate() {
        let mut a = location("a");
        a.filesystem = "exFAT".into();
        assert!(!evaluate(a, location("b")).unwrap().candidate);
        let mut a = location("a");
        a.drive_type = 2;
        assert!(!evaluate(a, location("b")).unwrap().candidate);
    }
    #[test]
    fn invalid_relative_paths_rejected() {
        for relative in ["", "..", "A\\..\\B", "A:stream", "NUL"] {
            let mut a = location("a");
            a.relative = relative.into();
            assert!(evaluate(a, location("b")).is_err());
        }
    }
    #[cfg(not(windows))]
    #[test]
    fn no_non_windows_probe() {
        assert!(preview("a", "b").is_err());
    }
}
