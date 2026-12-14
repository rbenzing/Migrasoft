//! Exact-version, review-only reconstruction planning. Catalog declarations are not trust evidence.
use crate::app_migration::{Snapshot, Status, compare};
use crate::inventory::Application;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};
pub const MAX_CANDIDATES: usize = 256;
pub const MAX_PACKAGE: u64 = 2 * 1024 * 1024 * 1024;
pub(crate) fn bad(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
pub fn valid_sha(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn product_code(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 38
        && b[0] == b'{'
        && b[37] == b'}'
        && (1..37).all(|i| {
            if [9, 14, 19, 24].contains(&i) {
                b[i] == b'-'
            } else {
                b[i].is_ascii_hexdigit()
            }
        })
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub source_index: usize,
    pub expected_sha256: String,
    pub requires: Vec<usize>,
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    PresentRegistryMatch,
    ReviewConflict,
    NoCandidate,
    DependencyBlocked,
    ManualInstallCandidate,
}
#[derive(Debug, Serialize)]
pub struct Step {
    pub source_index: usize,
    pub application: Application,
    pub action: Action,
    pub expected_sha256: Option<String>,
    pub requires: Vec<usize>,
}
#[derive(Debug, Serialize)]
pub struct Plan {
    pub rows: Vec<Step>,
    pub order: Vec<usize>,
    pub warnings: Vec<String>,
}
pub fn plan(
    source: &Snapshot,
    destination: &Snapshot,
    candidates: &[Candidate],
) -> io::Result<Plan> {
    if candidates.len() > MAX_CANDIDATES {
        return Err(bad("candidate limit"));
    }
    let comparison = compare(source, destination)?;
    let n = comparison.rows.len();
    let mut catalog = BTreeMap::new();
    for c in candidates {
        if c.source_index >= n
            || !valid_sha(&c.expected_sha256)
            || c.requires.len() > 64
            || c.requires.iter().any(|&i| i >= n || i == c.source_index)
            || c.requires.iter().collect::<BTreeSet<_>>().len() != c.requires.len()
            || catalog.insert(c.source_index, c).is_some()
        {
            return Err(bad("invalid or duplicate installer declaration"));
        }
    }
    // Validate declared graph even for candidates that would otherwise be skipped.
    let mut pending: BTreeSet<_> = catalog.keys().copied().collect();
    let mut topo = Vec::new();
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .copied()
            .find(|i| catalog[i].requires.iter().all(|d| !pending.contains(d)))
            .ok_or_else(|| bad("cyclic installer dependencies"))?;
        pending.remove(&ready);
        topo.push(ready);
    }
    let mut rows: Vec<_> = comparison
        .rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let c = catalog.get(&i);
            let action = match r.status {
                Status::RegistryMatch => Action::PresentRegistryMatch,
                Status::NotObserved
                    if source.inventory.warnings.is_empty()
                        && destination.inventory.warnings.is_empty()
                        && !r.source.version.trim().is_empty()
                        && !r.source.publisher.trim().is_empty()
                        && product_code(&r.source.registry_id) =>
                {
                    if c.is_some() {
                        Action::ManualInstallCandidate
                    } else {
                        Action::NoCandidate
                    }
                }
                _ => Action::ReviewConflict,
            };
            Step {
                source_index: i,
                application: r.source,
                action,
                expected_sha256: c.map(|x| x.expected_sha256.clone()),
                requires: c.map(|x| x.requires.clone()).unwrap_or_default(),
            }
        })
        .collect();
    let mut order = Vec::new();
    for i in topo {
        if rows[i].action == Action::ManualInstallCandidate {
            if rows[i].requires.iter().all(|&d| {
                matches!(
                    rows[d].action,
                    Action::PresentRegistryMatch | Action::ManualInstallCandidate
                )
            }) {
                order.push(i);
            } else {
                rows[i].action = Action::DependencyBlocked;
            }
        }
    }
    let mut warnings = comparison.source_warnings;
    warnings.extend(comparison.destination_warnings);
    warnings.push("Review only: dependencies are user declarations, registry matches do not prove functionality, hashes require independent provenance. No execution or automatic downloads.".into());
    Ok(Plan {
        rows,
        order,
        warnings,
    })
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub schema: u32,
    pub application: Application,
    pub sha256: String,
    pub size: u64,
    pub filename: String,
}
impl Bundle {
    pub fn validate(&self) -> io::Result<()> {
        Snapshot::new(crate::inventory::Inventory {
            applications: vec![self.application.clone()],
            warnings: vec![],
        })?;
        if self.schema != 1
            || !valid_sha(&self.sha256)
            || self.size == 0
            || self.size > MAX_PACKAGE
            || !product_code(&self.application.registry_id)
            || self.application.version.trim().is_empty()
            || self.application.publisher.trim().is_empty()
            || !crate::adapter::valid_component(&self.filename)
            || !self.filename.to_ascii_lowercase().ends_with(".msi")
            || self.filename.len() > 200
        {
            return Err(bad("invalid MSI bundle metadata"));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Inventory;
    fn snap(ids: &[usize]) -> Snapshot {
        Snapshot::new(Inventory {
            applications: ids
                .iter()
                .map(|i| Application {
                    name: format!("App {i}"),
                    version: "1.0".into(),
                    publisher: "Vendor".into(),
                    scope: "machine".into(),
                    view: "64-bit".into(),
                    registry_id: format!("{{00000000-0000-0000-0000-{i:012x}}}"),
                })
                .collect(),
            warnings: vec![],
        })
        .unwrap()
    }
    fn c(i: usize, requires: Vec<usize>) -> Candidate {
        Candidate {
            source_index: i,
            expected_sha256: "a".repeat(64),
            requires,
        }
    }
    #[test]
    fn ordered_dependencies() {
        let p = plan(
            &snap(&[0, 1, 2]),
            &snap(&[2]),
            &[c(0, vec![1]), c(1, vec![2])],
        )
        .unwrap();
        assert_eq!(p.order, vec![1, 0]);
        assert_eq!(p.rows[2].action, Action::PresentRegistryMatch);
    }
    #[test]
    fn missing_dependency_propagates() {
        let p = plan(
            &snap(&[0, 1, 2]),
            &snap(&[]),
            &[c(0, vec![1]), c(1, vec![2])],
        )
        .unwrap();
        assert!(p.order.is_empty());
        assert_eq!(p.rows[0].action, Action::DependencyBlocked);
        assert_eq!(p.rows[1].action, Action::DependencyBlocked);
    }
    #[test]
    fn cycles_and_duplicates() {
        let s = snap(&[0, 1]);
        for cs in [
            vec![c(0, vec![1]), c(1, vec![0])],
            vec![c(0, vec![]), c(0, vec![])],
            vec![c(0, vec![0])],
            vec![c(0, vec![1, 1])],
            vec![c(2, vec![])],
        ] {
            assert!(plan(&s, &snap(&[]), &cs).is_err());
        }
    }
    #[test]
    fn incomplete_or_conflicting() {
        let s = snap(&[0]);
        let mut d = snap(&[0]);
        d.inventory.applications[0].version = "2".into();
        assert_eq!(
            plan(&s, &d, &[c(0, vec![])]).unwrap().rows[0].action,
            Action::ReviewConflict
        );
        let mut d = snap(&[]);
        d.inventory.warnings.push("incomplete".into());
        assert!(plan(&s, &d, &[c(0, vec![])]).unwrap().order.is_empty());
    }
    #[test]
    fn strict_product_codes_and_hashes() {
        assert!(product_code("{12345678-1234-abcd-1234-123456789abc}"));
        assert!(!product_code("{12345678-1234-abcd-1234-123456789abz}"));
        assert!(!valid_sha(&"A".repeat(64)));
        assert!(!valid_sha("abc"));
    }
}
