//! Conservative application inventory comparison. Registry identity is evidence, not an installer authorization.
use crate::inventory::{Application, Inventory};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};
pub const MAX_SNAPSHOT: usize = 2 * 1024 * 1024;
pub const SNAPSHOT_NAME: &str = "migrasoft-app-inventory-v1.json";
fn bad(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub schema: u32,
    pub inventory: Inventory,
}
fn identity(a: &Application) -> (String, String, String) {
    (
        a.scope.clone(),
        a.view.clone(),
        a.registry_id.to_uppercase(),
    )
}
fn label(a: &Application) -> (String, String) {
    (a.name.to_uppercase(), a.publisher.to_uppercase())
}
impl Snapshot {
    pub fn new(inventory: Inventory) -> io::Result<Self> {
        let s = Self {
            schema: 1,
            inventory,
        };
        s.validate()?;
        Ok(s)
    }
    pub fn validate(&self) -> io::Result<()> {
        if self.schema != 1
            || self.inventory.applications.len() > 10_000
            || self.inventory.warnings.len() > 256
        {
            return Err(bad("unsupported or oversized application inventory"));
        }
        for a in &self.inventory.applications {
            if a.name.trim().is_empty()
                || a.registry_id.trim().is_empty()
                || !matches!(a.scope.as_str(), "machine" | "current user")
                || !matches!(a.view.as_str(), "32-bit" | "64-bit")
            {
                return Err(bad("invalid application identity"));
            }
            if [&a.name, &a.version, &a.publisher, &a.registry_id]
                .iter()
                .any(|v| v.len() > 2048 || v.chars().any(char::is_control))
            {
                return Err(bad("invalid inventory text"));
            }
        }
        if self
            .inventory
            .warnings
            .iter()
            .any(|w| w.len() > 2048 || w.chars().any(char::is_control))
        {
            return Err(bad("invalid inventory warning"));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    RegistryMatch,
    VersionDiffers,
    VersionUnknown,
    ReviewIdentity,
    NotObserved,
    IncompleteDestination,
}
#[derive(Debug, Serialize)]
pub struct Row {
    pub source: Application,
    pub destination_versions: Vec<String>,
    pub status: Status,
}
#[derive(Debug, Serialize)]
pub struct Comparison {
    pub rows: Vec<Row>,
    pub source_warnings: Vec<String>,
    pub destination_warnings: Vec<String>,
}
pub fn compare(source: &Snapshot, destination: &Snapshot) -> io::Result<Comparison> {
    source.validate()?;
    destination.validate()?;
    let mut by_id = BTreeMap::<_, Vec<&Application>>::new();
    let mut by_label = BTreeSet::new();
    let mut source_counts = BTreeMap::<_, usize>::new();
    for a in &destination.inventory.applications {
        by_id.entry(identity(a)).or_default().push(a);
        by_label.insert(label(a));
    }
    for a in &source.inventory.applications {
        *source_counts.entry(identity(a)).or_default() += 1;
    }
    let mut rows = Vec::new();
    for a in &source.inventory.applications {
        let key = identity(a);
        let candidates = by_id.get(&key).map(Vec::as_slice).unwrap_or(&[]);
        let status = if source_counts[&key] != 1 || candidates.len() > 1 {
            Status::ReviewIdentity
        } else if let Some(b) = candidates.first() {
            if a.publisher.trim().is_empty() || label(a) != label(b) {
                Status::ReviewIdentity
            } else if a.version.trim().is_empty() || b.version.trim().is_empty() {
                Status::VersionUnknown
            } else if a.version == b.version {
                Status::RegistryMatch
            } else {
                Status::VersionDiffers
            }
        } else if by_label.contains(&label(a)) {
            Status::ReviewIdentity
        } else if !destination.inventory.warnings.is_empty() {
            Status::IncompleteDestination
        } else {
            Status::NotObserved
        };
        rows.push(Row {
            source: a.clone(),
            destination_versions: if candidates.len() == 1 {
                vec![candidates[0].version.clone()]
            } else {
                vec![]
            },
            status,
        });
    }
    Ok(Comparison {
        rows,
        source_warnings: source.inventory.warnings.clone(),
        destination_warnings: destination.inventory.warnings.clone(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn app(id: &str, v: &str) -> Application {
        Application {
            name: "Editor".into(),
            version: v.into(),
            publisher: "Vendor".into(),
            scope: "machine".into(),
            view: "64-bit".into(),
            registry_id: id.into(),
        }
    }
    fn snap(applications: Vec<Application>, warnings: Vec<String>) -> Snapshot {
        Snapshot::new(Inventory {
            applications,
            warnings,
        })
        .unwrap()
    }
    #[test]
    fn match_and_version() {
        let a = snap(vec![app("ID", "1")], vec![]);
        for (v, status) in [
            ("1", Status::RegistryMatch),
            ("2", Status::VersionDiffers),
            ("", Status::VersionUnknown),
        ] {
            assert_eq!(
                compare(&a, &snap(vec![app("id", v)], vec![])).unwrap().rows[0].status,
                status
            );
        }
    }
    #[test]
    fn different_id_is_not_match() {
        let a = snap(vec![app("one", "1")], vec![]);
        assert_eq!(
            compare(&a, &snap(vec![app("two", "1")], vec![]))
                .unwrap()
                .rows[0]
                .status,
            Status::ReviewIdentity
        );
    }
    #[test]
    fn incomplete_is_not_missing() {
        let a = snap(vec![app("one", "1")], vec![]);
        assert_eq!(
            compare(&a, &snap(vec![], vec!["unavailable".into()]))
                .unwrap()
                .rows[0]
                .status,
            Status::IncompleteDestination
        );
        assert_eq!(
            compare(&a, &snap(vec![], vec![])).unwrap().rows[0].status,
            Status::NotObserved
        );
    }
    #[test]
    fn ambiguous_and_publisher_mismatch() {
        let a = snap(vec![app("one", "1")], vec![]);
        let mut b = app("one", "1");
        b.publisher = "Other".into();
        assert_eq!(
            compare(&a, &snap(vec![b], vec![])).unwrap().rows[0].status,
            Status::ReviewIdentity
        );
        assert_eq!(
            compare(&a, &snap(vec![app("one", "1"), app("one", "2")], vec![]))
                .unwrap()
                .rows[0]
                .status,
            Status::ReviewIdentity
        );
    }
    #[test]
    fn invalid_fields_and_schema() {
        let mut a = snap(vec![app("one", "1")], vec![]);
        a.schema = 2;
        assert!(a.validate().is_err());
        a.schema = 1;
        a.inventory.applications[0].scope = "arbitrary".into();
        assert!(a.validate().is_err());
    }
}
