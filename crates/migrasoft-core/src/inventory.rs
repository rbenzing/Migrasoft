//! Read-only Win32 uninstall registry inventory. No installer command extraction or execution.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Application {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub scope: String,
    pub view: String,
    pub registry_id: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub applications: Vec<Application>,
    pub warnings: Vec<String>,
}
#[cfg(windows)]
pub fn discover() -> Inventory {
    use winreg::{RegKey, enums::*};
    let mut result = Inventory {
        applications: vec![],
        warnings: vec![],
    };
    for (hive, scope) in [
        (HKEY_LOCAL_MACHINE, "machine"),
        (HKEY_CURRENT_USER, "current user"),
    ] {
        for (flag, view) in [(KEY_WOW64_64KEY, "64-bit"), (KEY_WOW64_32KEY, "32-bit")] {
            let hive = RegKey::predef(hive);
            let base = match hive.open_subkey_with_flags(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
                KEY_READ | flag,
            ) {
                Ok(k) => k,
                Err(e) => {
                    result.warnings.push(format!(
                        "{scope} {view} uninstall view unavailable: {:?}",
                        e.kind()
                    ));
                    continue;
                }
            };
            for id in base.enum_keys() {
                let id = match id {
                    Ok(id) => id,
                    Err(e) => {
                        result
                            .warnings
                            .push(format!("registry enumeration error: {:?}", e.kind()));
                        continue;
                    }
                };
                let key = match base.open_subkey_with_flags(&id, KEY_READ | flag) {
                    Ok(k) => k,
                    Err(e) => {
                        result
                            .warnings
                            .push(format!("registry entry unavailable: {:?}", e.kind()));
                        continue;
                    }
                };
                let name = key
                    .get_value::<String, _>("DisplayName")
                    .unwrap_or_default();
                if name.trim().is_empty() {
                    continue;
                }
                result.applications.push(Application {
                    name,
                    version: key.get_value("DisplayVersion").unwrap_or_default(),
                    publisher: key.get_value("Publisher").unwrap_or_default(),
                    scope: scope.into(),
                    view: view.into(),
                    registry_id: id,
                });
                if result.applications.len() >= 50_000 {
                    result
                        .warnings
                        .push("inventory limit reached; results incomplete".into());
                    return result;
                }
            }
        }
    }
    result.applications.sort_by(|a, b| {
        (&a.name, &a.version, &a.scope, &a.view, &a.registry_id).cmp(&(
            &b.name,
            &b.version,
            &b.scope,
            &b.view,
            &b.registry_id,
        ))
    });
    result.applications.dedup();
    result
}
#[cfg(not(windows))]
pub fn discover() -> Inventory {
    Inventory {
        applications: vec![],
        warnings: vec!["Windows registry inventory requires Windows".into()],
    }
}
