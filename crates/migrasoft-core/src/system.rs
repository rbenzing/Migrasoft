//! Read-only Windows build and profile registry discovery; paths and SIDs are local metadata.
//! Does not authenticate accounts, map SIDs, or load other users' registry hives.
use serde::Serialize;
#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    pub sid: String,
    pub path: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct System {
    pub edition: String,
    pub build: String,
    pub display_version: String,
    pub architecture: String,
    pub profiles: Vec<Profile>,
    pub warnings: Vec<String>,
}
#[cfg(windows)]
pub fn discover() -> System {
    use winreg::{RegKey, enums::*};
    let h = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut s = System {
        edition: String::new(),
        build: String::new(),
        display_version: String::new(),
        architecture: std::env::consts::ARCH.into(),
        profiles: vec![],
        warnings: vec![],
    };
    match h.open_subkey_with_flags(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        KEY_READ | KEY_WOW64_64KEY,
    ) {
        Ok(k) => {
            s.edition = k.get_value("EditionID").unwrap_or_default();
            s.build = k.get_value("CurrentBuildNumber").unwrap_or_default();
            s.display_version = k.get_value("DisplayVersion").unwrap_or_default();
        }
        Err(_) => s
            .warnings
            .push("Windows release registry metadata unavailable".into()),
    }
    match h.open_subkey_with_flags(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList",
        KEY_READ | KEY_WOW64_64KEY,
    ) {
        Ok(k) => {
            for id in k.enum_keys() {
                let Ok(sid) = id else {
                    s.warnings.push("Profile enumeration incomplete".into());
                    continue;
                };
                if !sid.starts_with("S-1-5-21-") {
                    continue;
                }
                if sid.ends_with(".bak") {
                    s.warnings
                        .push("Backup profile registration detected; omitted".into());
                    continue;
                }
                match k.open_subkey_with_flags(&sid, KEY_READ | KEY_WOW64_64KEY) {
                    Ok(p) => match p.get_value::<String, _>("ProfileImagePath") {
                        Ok(path) => s.profiles.push(Profile { sid, path }),
                        Err(_) => s.warnings.push("Profile path unavailable".into()),
                    },
                    Err(_) => s.warnings.push("Profile registry entry unavailable".into()),
                }
                if s.profiles.len() >= 10_000 {
                    s.warnings.push("Profile inventory limit reached".into());
                    break;
                }
            }
        }
        Err(_) => s
            .warnings
            .push("Profile registry metadata unavailable".into()),
    }
    if s.build.parse::<u32>().unwrap_or_default() < 22621 {
        s.warnings
            .push("Source build below planned Windows 11 22H2 minimum or undetected".into());
    }
    s
}
#[cfg(not(windows))]
pub fn discover() -> System {
    System {
        edition: String::new(),
        build: String::new(),
        display_version: String::new(),
        architecture: std::env::consts::ARCH.into(),
        profiles: vec![],
        warnings: vec!["Windows registry unavailable".into()],
    }
}
