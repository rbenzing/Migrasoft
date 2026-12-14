//! Typed, user-created export artifacts. No shell execution, live import, or archive extraction.
use crate::adapter::valid_component;
use serde::{Deserialize, Serialize};
use std::io;

pub const MAX_FILES: usize = 8;
pub const MAX_TOTAL: u64 = 16 * 1024 * 1024 * 1024;
pub const RECORD: &str = "migrasoft-developer-v1.json";
pub const MAX_RECORD: usize = 32 * 1024;
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid developer export selection or record",
    )
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    WslTar,
    WslVhdx,
    DockerImages,
    DockerVolume,
    VmOva,
    PostgresDump,
    SqlDump,
    SqliteSnapshot,
    GitBundle,
    ToolchainManifest,
    IdeSettings,
}
impl Kind {
    pub fn accepts(self, name: &str) -> bool {
        if !valid_component(name) || name.eq_ignore_ascii_case(RECORD) || name.starts_with('.') {
            return false;
        }
        let name = name.to_ascii_lowercase();
        let suffixes: &[&str] = match self {
            Self::WslTar | Self::DockerImages | Self::DockerVolume => &[".tar"],
            Self::WslVhdx => &[".vhdx"],
            Self::VmOva => &[".ova"],
            Self::PostgresDump => &[".dump", ".backup"],
            Self::SqlDump => &[".sql"],
            Self::SqliteSnapshot => &[".sqlite", ".sqlite3", ".db"],
            Self::GitBundle => &[".bundle"],
            Self::ToolchainManifest => {
                &[".json", ".txt", ".toml", ".lock", ".xml", ".yaml", ".yml"]
            }
            Self::IdeSettings => &[".json", ".xml", ".vssettings", ".zip"],
        };
        suffixes
            .iter()
            .any(|s| name.ends_with(s) && name.len() > s.len())
    }
    /// Only a shallow format check. It never proves consistency, authenticity or safety.
    pub fn prefix_ok(self, data: &[u8]) -> bool {
        match self {
            Self::WslVhdx => data.starts_with(b"vhdxfile"),
            Self::PostgresDump => data.starts_with(b"PGDMP"),
            Self::SqliteSnapshot => data.starts_with(b"SQLite format 3\0"),
            Self::GitBundle => {
                data.starts_with(b"# v2 git bundle\n") || data.starts_with(b"# v3 git bundle\n")
            }
            _ => !data.is_empty(), // opaque artifact, not a parser
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub kind: Kind,
    pub source: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub kind: Kind,
    pub filename: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub schema: u32,
    pub artifacts: Vec<Artifact>,
}
impl Bundle {
    pub fn validate(&self) -> io::Result<()> {
        if self.schema != 1 || self.artifacts.is_empty() || self.artifacts.len() > MAX_FILES {
            return Err(invalid());
        }
        let mut names = std::collections::HashSet::new();
        let mut total = 0u64;
        for a in &self.artifacts {
            if !a.kind.accepts(&a.filename)
                || !names.insert(a.filename.to_uppercase())
                || a.size == 0
                || !crate::install_plan::valid_sha(&a.sha256)
            {
                return Err(invalid());
            }
            total = total
                .checked_add(a.size)
                .filter(|v| *v <= MAX_TOTAL)
                .ok_or_else(invalid)?;
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Preview {
    pub bundle: Bundle,
    pub sources: Vec<String>,
    pub approval: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item() -> Artifact {
        Artifact {
            kind: Kind::GitBundle,
            filename: "repo.bundle".into(),
            size: 100,
            sha256: "a".repeat(64),
        }
    }
    #[test]
    fn formats_are_narrow() {
        assert!(Kind::WslTar.accepts("Ubuntu.tar"));
        assert!(!Kind::WslTar.accepts("Ubuntu.tar.exe"));
        assert!(!Kind::SqliteSnapshot.accepts("x.db-wal"));
        assert!(!Kind::IdeSettings.accepts("../a.json"));
        assert!(!Kind::ToolchainManifest.accepts("NUL.txt"));
        assert!(Kind::GitBundle.prefix_ok(b"# v3 git bundle\n"));
        assert!(!Kind::GitBundle.prefix_ok(b"fake"));
    }
    #[test]
    fn rejects_case_collision_and_total() {
        let a = item();
        let mut b = a.clone();
        b.filename = "REPO.bundle".into();
        assert!(
            Bundle {
                schema: 1,
                artifacts: vec![a.clone(), b.clone()]
            }
            .validate()
            .is_err()
        );
        b.filename = "other.bundle".into();
        b.size = MAX_TOTAL;
        assert!(
            Bundle {
                schema: 1,
                artifacts: vec![a, b]
            }
            .validate()
            .is_err()
        );
    }
    #[test]
    fn schema_and_hash_are_checked() {
        let mut a = item();
        assert!(
            Bundle {
                schema: 1,
                artifacts: vec![a.clone()]
            }
            .validate()
            .is_ok()
        );
        a.sha256 = "X".repeat(64);
        assert!(
            Bundle {
                schema: 1,
                artifacts: vec![a]
            }
            .validate()
            .is_err()
        );
        assert!(
            Bundle {
                schema: 2,
                artifacts: vec![item()]
            }
            .validate()
            .is_err()
        );
    }
}
