//! Interactive dependency-ordered installation from explicitly reviewed local MSI
//! packages. No archive-driven execution or automatic retries. Stop on any uncertain
//! outcome, including reboot. No general MSI rollback or persistent batch journal.
use crate::msi_execution::{self, Expected, InstallReport};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io, path::Path};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub path: String,
    pub expected: Expected,
    pub requires: Vec<usize>,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Preview {
    pub order: Vec<usize>,
    pub approval: String,
}
#[derive(Debug, Serialize)]
pub struct Step {
    pub index: usize,
    pub result: Option<InstallReport>,
    pub error: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub steps: Vec<Step>,
    pub completed: bool,
    pub pending: Vec<usize>,
}
fn bad(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
pub fn order(packages: &[Package]) -> io::Result<Vec<usize>> {
    if packages.is_empty() || packages.len() > 32 {
        return Err(bad("Select 1–32 independently reviewed MSI packages"));
    }
    let mut codes = BTreeSet::new();
    let mut paths = BTreeSet::new();
    for (i, p) in packages.iter().enumerate() {
        p.expected.validate()?;
        if p.path.len() > 32767
            || !crate::profile_map::valid_profile_path(&p.path)
            || !p.path.to_ascii_lowercase().ends_with(".msi")
            || !codes.insert(p.expected.code.to_ascii_uppercase())
            || !paths.insert(p.path.to_uppercase())
            || p.requires.len() > 31
            || p.requires.iter().any(|&d| d >= packages.len() || d == i)
            || p.requires.iter().collect::<BTreeSet<_>>().len() != p.requires.len()
        {
            return Err(bad("Invalid or duplicate MSI path, product or dependency"));
        }
    }
    let mut pending: BTreeSet<_> = (0..packages.len()).collect();
    let mut out = Vec::new();
    while !pending.is_empty() {
        let next = pending
            .iter()
            .copied()
            .find(|&i| packages[i].requires.iter().all(|d| !pending.contains(d)))
            .ok_or_else(|| bad("Dependency cycle"))?;
        pending.remove(&next);
        out.push(next);
    }
    Ok(out)
}
pub(crate) fn plan(packages: &[Package]) -> io::Result<Preview> {
    let order = order(packages)?;
    let data = serde_json::to_vec(&("interactive-msi-batch-v1", packages, &order))
        .map_err(|_| bad("Batch encoding failed"))?;
    Ok(Preview {
        order,
        approval: blake3::hash(&data).to_hex().to_string(),
    })
}
pub fn preview(packages: &[Package]) -> io::Result<Preview> {
    let p = plan(packages)?;
    for &i in &p.order {
        let x = &packages[i];
        msi_execution::preflight(Path::new(&x.path), &x.expected)?;
    }
    Ok(p)
}
#[cfg(windows)]
fn dependencies_ready(packages: &[Package], i: usize) -> io::Result<()> {
    for &d in &packages[i].requires {
        let e = &packages[d].expected;
        if migrasoft_winfs::product_state(&e.code) != 5
            || migrasoft_winfs::installed_version(&e.code)? != e.version
        {
            return Err(bad(
                "Prerequisite registration changed; inspect before continuing",
            ));
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn dependencies_ready(_packages: &[Package], _i: usize) -> io::Result<()> {
    Err(bad("Windows Installer required"))
}
/// Batch consent binds exact paths, identities, expected hashes and dependency graph.
/// Revalidate every package before the first mutation and again before each launch.
pub fn execute(packages: &[Package], approval: &str, confirmed: bool) -> io::Result<Report> {
    execute_with(packages, approval, confirmed, |_| Ok(()), |_| Ok(()))
}

pub(crate) fn execute_with(
    packages: &[Package],
    approval: &str,
    confirmed: bool,
    mut verify_prerequisites: impl FnMut(usize) -> io::Result<()>,
    mut verify_installed: impl FnMut(usize) -> io::Result<()>,
) -> io::Result<Report> {
    if !confirmed {
        return Err(bad("Explicit batch consent required"));
    }
    let p = plan(packages)?;
    if p.approval != approval {
        return Err(bad("Batch changed; preview again"));
    }
    let verified = preview(packages)?;
    if verified != p {
        return Err(bad("Batch preflight changed"));
    }
    let mut report = Report {
        steps: vec![],
        completed: false,
        pending: p.order.clone(),
    };
    for &i in &p.order {
        let x = &packages[i];
        let result = verify_prerequisites(i)
            .and_then(|()| dependencies_ready(packages, i))
            .and_then(|()| msi_execution::install(Path::new(&x.path), &x.expected, true));
        match result {
            Ok(result) => {
                let success =
                    result.exit_code == 0 && result.verified_installed && !result.reboot_required;
                let error = if success {
                    verify_installed(i).err().map(|err| err.to_string())
                } else {
                    None
                };
                let proceed = success && error.is_none();
                report.steps.push(Step {
                    index: i,
                    result: Some(result),
                    error,
                });
                if !proceed {
                    return Ok(report);
                }
                report.pending.remove(0);
            }
            Err(e) => {
                report.steps.push(Step {
                    index: i,
                    result: None,
                    error: Some(e.to_string()),
                });
                return Ok(report);
            }
        }
    }
    report.completed = true;
    Ok(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pkg(i: usize, requires: Vec<usize>) -> Package {
        Package {
            path: format!(r"C:\Test\P{i}\p.msi"),
            expected: Expected {
                code: format!("{{12345678-1234-1234-1234-{i:012x}}}"),
                version: "1".into(),
                name: format!("App {i}"),
                publisher: "Vendor".into(),
                sha256: "a".repeat(64),
            },
            requires,
        }
    }
    #[test]
    fn topological_order() {
        assert_eq!(
            order(&[pkg(0, vec![2]), pkg(1, vec![0]), pkg(2, vec![])]).unwrap(),
            vec![2, 0, 1]
        );
    }
    #[test]
    fn rejects_duplicate_or_cyclic() {
        assert!(order(&[pkg(0, vec![1]), pkg(1, vec![0])]).is_err());
        assert!(order(&[pkg(0, vec![]), pkg(0, vec![])]).is_err());
        assert!(order(&[pkg(0, vec![1])]).is_err());
    }
    #[test]
    fn exact_approval_binding() {
        let mut x = vec![pkg(0, vec![]), pkg(1, vec![0])];
        let p = plan(&x).unwrap();
        x[1].expected.sha256 = "b".repeat(64);
        assert_ne!(p, plan(&x).unwrap());
        assert!(execute(&x, &p.approval, true).is_err());
        assert!(execute(&x, &plan(&x).unwrap().approval, false).is_err());
    }
}
