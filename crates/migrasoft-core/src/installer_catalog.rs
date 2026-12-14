//! Exact offline application reconstruction from a locally approved MSI catalog.
use crate::{
    batch_install::{Package, Report},
    install_plan::Plan,
    repository::Repository,
};
use serde::{Deserialize, Serialize};
use std::io;

#[cfg(any(windows, test))]
use crate::{
    app_migration::Snapshot,
    install_plan::{self, Action, Candidate},
    inventory::Application,
    msi_execution::Expected,
};
#[cfg(any(windows, test))]
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogEntry {
    pub folder: String,
    pub file: String,
    pub sha256: String,
    pub requires: Vec<String>,
    #[serde(default)]
    pub approved_upgrade_from: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Preview {
    pub plan: Plan,
    pub packages: Vec<Package>,
    pub approval: String,
}

#[cfg(any(windows, test))]
#[derive(Debug)]
struct Reviewed {
    path: String,
    identity: Expected,
    requires: Vec<String>,
    upgrade_from: Option<String>,
}

#[cfg(windows)]
struct UsePlan {
    preview: Preview,
    targets: Vec<Application>,
    existing: Vec<Vec<Application>>,
    batch_approval: String,
}

#[cfg(any(windows, test))]
fn bad(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(any(windows, test))]
fn declarations(catalog: &[CatalogEntry]) -> io::Result<()> {
    if catalog.is_empty() || catalog.len() > 32 {
        return Err(bad("Provide 1–32 independently reviewed catalog packages"));
    }
    let mut paths = BTreeSet::new();
    let mut hashes = BTreeSet::new();
    for entry in catalog {
        if !crate::adapter::valid_component(&entry.folder)
            || !crate::adapter::valid_component(&entry.file)
            || !entry.file.to_ascii_lowercase().ends_with(".msi")
            || !install_plan::valid_sha(&entry.sha256)
            || !paths.insert((entry.folder.to_uppercase(), entry.file.to_uppercase()))
            || !hashes.insert(&entry.sha256)
            || entry.requires.len() > 31
            || entry
                .approved_upgrade_from
                .as_ref()
                .is_some_and(|code| !install_plan::product_code(code))
        {
            return Err(bad("Invalid or duplicate catalog package or digest"));
        }
        let mut seen = BTreeSet::new();
        if entry.requires.iter().any(|code| {
            !install_plan::product_code(code) || !seen.insert(code.to_ascii_uppercase())
        }) {
            return Err(bad("Specify distinct MSI product codes as prerequisites"));
        }
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn matches(app: &Application, expected: &Expected) -> bool {
    app.registry_id.eq_ignore_ascii_case(&expected.code)
        && app.version == expected.version
        && app.name == expected.name
        && app.publisher == expected.publisher
}

#[cfg(any(windows, test))]
fn newer_msi_version(previous: &str, next: &str) -> bool {
    let version = |text: &str| {
        let mut parts = [0u16; 3];
        for (index, component) in text.split('.').enumerate() {
            if !component.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            *parts.get_mut(index)? = component.parse().ok()?;
        }
        (parts[0] <= 255 && parts[1] <= 255).then_some(parts)
    };
    version(previous)
        .zip(version(next))
        .is_some_and(|(previous, next)| next > previous)
}

#[cfg(any(windows, test))]
fn build(
    source: &Snapshot,
    destination: &Snapshot,
    mut reviewed: Vec<Reviewed>,
) -> io::Result<(Plan, Vec<Package>)> {
    let mut source_codes = BTreeMap::<String, Vec<usize>>::new();
    for (index, app) in source.inventory.applications.iter().enumerate() {
        if install_plan::product_code(&app.registry_id) {
            source_codes
                .entry(app.registry_id.to_ascii_uppercase())
                .or_default()
                .push(index);
        }
    }
    let mut candidates = Vec::new();
    let mut packages = BTreeMap::new();
    let mut warnings = Vec::new();
    // Prefer a verified original when both an original and an approved upgrade exist.
    reviewed.sort_by_key(|package| package.upgrade_from.is_some());
    for package in reviewed {
        let code = package
            .upgrade_from
            .as_deref()
            .unwrap_or(&package.identity.code)
            .to_ascii_uppercase();
        let Some([index]) = source_codes.get(&code).map(Vec::as_slice) else {
            warnings.push(format!(
                "No unique inventory match for {}",
                package.identity.name
            ));
            continue;
        };
        let app = &source.inventory.applications[*index];
        let is_upgrade = package.upgrade_from.is_some();
        let compatible = if is_upgrade {
            app.name == package.identity.name
                && app.publisher == package.identity.publisher
                && newer_msi_version(&app.version, &package.identity.version)
        } else {
            matches(app, &package.identity)
        };
        if !compatible {
            warnings.push(format!(
                "Package does not meet the identity or upgrade rules for {}",
                app.name
            ));
            continue;
        }
        if let Some(previous) = packages.get(index) {
            let previous: &Reviewed = previous;
            if is_upgrade && previous.upgrade_from.is_none() {
                continue;
            }
            return Err(bad(
                "Ambiguous catalog: multiple eligible packages for one source product",
            ));
        }
        let requires = package
            .requires
            .iter()
            .map(|code| {
                match source_codes
                    .get(&code.to_ascii_uppercase())
                    .map(Vec::as_slice)
                {
                    Some([index]) => Some(*index),
                    _ => None,
                }
            })
            .collect::<Option<Vec<_>>>();
        let Some(requires) = requires else {
            warnings.push(format!(
                "{} requires a unique prerequisite in the source inventory",
                package.identity.name
            ));
            continue;
        };
        if is_upgrade {
            warnings.push(format!(
                "{} will use the explicitly selected upgrade from {} to {}",
                app.name, app.version, package.identity.version
            ));
        }
        candidates.push(Candidate {
            source_index: *index,
            expected_sha256: package.identity.sha256.clone(),
            requires,
        });
        packages.insert(*index, package);
    }
    let mut plan = install_plan::plan(source, destination, &candidates)?;
    plan.warnings.pop(); // Replace the manual planner's final workflow description.
    plan.warnings.extend(warnings);
    let position: BTreeMap<_, _> = plan
        .order
        .iter()
        .enumerate()
        .map(|(position, &source)| (source, position))
        .collect();
    let ordered = plan
        .order
        .iter()
        .map(|index| {
            let package = packages
                .remove(index)
                .ok_or_else(|| bad("Missing ordered package"))?;
            Ok(Package {
                path: package.path,
                expected: package.identity,
                requires: plan.rows[*index]
                    .requires
                    .iter()
                    .filter_map(|dependency| position.get(dependency).copied())
                    .collect(),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok((plan, ordered))
}

#[cfg(windows)]
fn verify_registered(app: &Application) -> io::Result<()> {
    if migrasoft_winfs::product_state(&app.registry_id) != 5
        || migrasoft_winfs::installed_version(&app.registry_id)? != app.version
    {
        return Err(bad(
            "Expected prerequisite or installed product registration changed",
        ));
    }
    let inventory = crate::inventory::discover();
    let matching: Vec<_> = inventory
        .applications
        .iter()
        .filter(|other| {
            other.registry_id.eq_ignore_ascii_case(&app.registry_id)
                && other.scope == app.scope
                && other.view == app.view
        })
        .collect();
    if !inventory.warnings.is_empty()
        || matching.len() != 1
        || matching[0].version != app.version
        || matching[0].name != app.name
        || matching[0].publisher != app.publisher
    {
        return Err(bad(
            "Application registration does not match the approved inventory",
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn prepare(
    repo: &Repository,
    generation: &str,
    root: &str,
    catalog: &[CatalogEntry],
) -> io::Result<UsePlan> {
    use crate::{batch_install, msi_execution};
    use std::path::Path;
    declarations(catalog)?;
    if !crate::profile_map::valid_profile_path(root) || !migrasoft_winfs::local_drive(root) {
        return Err(bad("Select an ordinary absolute local catalog directory"));
    }
    crate::repository::existing_dir(Path::new(root))?;
    let source = repo.read_app_inventory(generation)?;
    let destination = Snapshot::new(crate::inventory::discover())?;
    let mut reviewed = Vec::with_capacity(catalog.len());
    for entry in catalog {
        let path = Path::new(root).join(&entry.folder).join(&entry.file);
        let identity = msi_execution::reviewed_identity(&path, &entry.sha256)?;
        reviewed.push(Reviewed {
            path: path
                .to_str()
                .ok_or_else(|| bad("Unicode package path required"))?
                .into(),
            identity,
            requires: entry.requires.clone(),
            upgrade_from: entry.approved_upgrade_from.clone(),
        });
    }
    let (plan, packages) = build(&source, &destination, reviewed)?;
    let source_indices = plan.order.clone();
    let existing = source_indices
        .iter()
        .map(|&index| {
            plan.rows[index]
                .requires
                .iter()
                .filter(|&&dependency| plan.rows[dependency].action == Action::PresentRegistryMatch)
                .map(|&dependency| plan.rows[dependency].application.clone())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let targets: Vec<_> = source_indices
        .iter()
        .zip(&packages)
        .map(|(&index, package)| {
            let mut target = plan.rows[index].application.clone();
            target.registry_id.clone_from(&package.expected.code);
            target.version.clone_from(&package.expected.version);
            target
        })
        .collect();
    for dependencies in &existing {
        for app in dependencies {
            verify_registered(app)?;
        }
    }
    let (approval, batch_approval) = if packages.is_empty() {
        (String::new(), String::new())
    } else {
        for package in &packages {
            if migrasoft_winfs::product_state(&package.expected.code) != -1 {
                return Err(bad(
                    "Catalog target already known to Windows Installer; review manually",
                ));
            }
        }
        let batch = batch_install::plan(&packages)?;
        let material = serde_json::to_vec(&(
            "offline MSI catalog v1",
            generation,
            root,
            &source,
            &packages,
            &source_indices,
            &existing,
            &targets,
            &batch.approval,
        ))
        .map_err(io::Error::other)?;
        (repo.catalog_approval(&material)?, batch.approval)
    };
    Ok(UsePlan {
        preview: Preview {
            plan,
            packages,
            approval,
        },
        targets,
        existing,
        batch_approval,
    })
}

#[cfg(windows)]
pub fn preview(
    repo: &Repository,
    generation: &str,
    root: &str,
    catalog: &[CatalogEntry],
) -> io::Result<Preview> {
    Ok(prepare(repo, generation, root, catalog)?.preview)
}

#[cfg(windows)]
pub fn execute(
    repo: &Repository,
    generation: &str,
    root: &str,
    catalog: &[CatalogEntry],
    approval: &str,
    confirmed: bool,
) -> io::Result<Report> {
    use crate::batch_install;
    if !confirmed || approval.is_empty() {
        return Err(bad("Explicit approval of the exact catalog plan required"));
    }
    let UsePlan {
        preview,
        targets,
        existing,
        batch_approval,
    } = prepare(repo, generation, root, catalog)?;
    if approval != preview.approval {
        return Err(bad(
            "Installer catalog or destination changed; preview again",
        ));
    }
    batch_install::execute_with(
        &preview.packages,
        &batch_approval,
        true,
        |index| {
            for prerequisite in &existing[index] {
                verify_registered(prerequisite)?;
            }
            for &dependency in &preview.packages[index].requires {
                verify_registered(&targets[dependency])?;
            }
            Ok(())
        },
        |index| verify_registered(&targets[index]),
    )
}

#[cfg(not(windows))]
pub fn preview(_: &Repository, _: &str, _: &str, _: &[CatalogEntry]) -> io::Result<Preview> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows Installer required",
    ))
}

#[cfg(not(windows))]
pub fn execute(
    _: &Repository,
    _: &str,
    _: &str,
    _: &[CatalogEntry],
    _: &str,
    _: bool,
) -> io::Result<Report> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows Installer required",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(index: usize) -> Application {
        Application {
            name: format!("Fixture {index}"),
            version: "1.0".into(),
            publisher: "Publisher".into(),
            scope: "machine".into(),
            view: "64-bit".into(),
            registry_id: format!("{{00000000-0000-0000-0000-{index:012x}}}"),
        }
    }
    fn snapshot(apps: Vec<Application>) -> Snapshot {
        Snapshot::new(crate::inventory::Inventory {
            applications: apps,
            warnings: vec![],
        })
        .unwrap()
    }
    fn package(index: usize, requires: &[usize]) -> Reviewed {
        let app = app(index);
        Reviewed {
            path: format!(r"C:\Catalog\P{index}\app.msi"),
            identity: Expected {
                code: app.registry_id,
                version: app.version,
                name: app.name,
                publisher: app.publisher,
                sha256: format!("{index:064x}"),
            },
            requires: requires.iter().map(|&i| app_code(i)).collect(),
            upgrade_from: None,
        }
    }
    fn app_code(index: usize) -> String {
        app(index).registry_id
    }

    #[test]
    fn exact_catalog_orders_runtime_then_application_and_skips_present_registration() {
        let source = snapshot(vec![app(0), app(1), app(2)]);
        let destination = snapshot(vec![app(2)]);
        let (plan, packages) = build(
            &source,
            &destination,
            vec![package(0, &[1, 2]), package(1, &[2]), package(2, &[])],
        )
        .unwrap();
        assert_eq!(plan.order, [1, 0]);
        assert_eq!(packages[0].expected.code, app_code(1));
        assert_eq!(packages[1].requires, [0]);
        assert_eq!(plan.rows[2].action, Action::PresentRegistryMatch);
    }

    #[test]
    fn refuses_duplicate_candidates_cycles_and_untrusted_paths_and_blocks_unavailable_runtimes() {
        let source = snapshot(vec![app(0), app(1)]);
        let destination = snapshot(vec![]);
        assert!(
            build(
                &source,
                &destination,
                vec![package(0, &[]), package(0, &[])]
            )
            .is_err()
        );
        assert!(
            build(
                &source,
                &destination,
                vec![package(0, &[1]), package(1, &[0])]
            )
            .is_err()
        );
        let (plan, packages) = build(&source, &destination, vec![package(0, &[1])]).unwrap();
        assert!(packages.is_empty());
        assert_eq!(plan.rows[0].action, Action::DependencyBlocked);
        let mut changed = package(0, &[]);
        changed.identity.publisher = "Other".into();
        assert!(
            build(&source, &destination, vec![changed])
                .unwrap()
                .1
                .is_empty()
        );

        let valid = CatalogEntry {
            folder: "Vendor".into(),
            file: "editor.msi".into(),
            sha256: "1".repeat(64),
            requires: vec![],
            approved_upgrade_from: None,
        };
        declarations(std::slice::from_ref(&valid)).unwrap();
        assert!(declarations(&[valid.clone(), valid.clone()]).is_err());
        assert!(
            declarations(&[CatalogEntry {
                folder: "..".into(),
                ..valid
            }])
            .is_err()
        );
    }

    #[test]
    fn catalog_prefers_original_and_requires_an_explicit_strictly_newer_replacement() {
        let source = snapshot(vec![app(0)]);
        let destination = snapshot(vec![]);
        let replacement = |version: &str| {
            let mut candidate = package(0, &[]);
            candidate.identity.code = app_code(2);
            candidate.identity.version = version.into();
            candidate.upgrade_from = Some(app_code(0));
            candidate
        };
        let (_, upgraded) = build(&source, &destination, vec![replacement("2.0")]).unwrap();
        assert_eq!(upgraded[0].expected.code, app_code(2));
        let (_, original) = build(
            &source,
            &destination,
            vec![replacement("2.0"), package(0, &[])],
        )
        .unwrap();
        assert_eq!(original[0].expected.version, "1.0");
        assert!(
            build(&source, &destination, vec![replacement("1.0")])
                .unwrap()
                .1
                .is_empty()
        );
        assert!(
            build(&source, &destination, vec![replacement("2.0.0.1")])
                .unwrap()
                .1
                .is_empty()
        );
    }
}
