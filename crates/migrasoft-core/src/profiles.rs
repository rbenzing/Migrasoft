//! The user profiles on this PC, and what a profile backup leaves out.

use crate::applications;
use serde::Serialize;

/// One Windows account that has a profile folder on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Profile {
    pub sid: String,
    /// The profile folder's name, which is what Windows shows under `C:\Users`.
    pub name: String,
    pub path: String,
    /// True for the account running the app. Other profiles need administrator rights.
    pub current: bool,
}

/// The profiles that can be backed up, the signed-in user's first.
#[cfg(windows)]
pub fn list() -> Vec<Profile> {
    let current = migrasoft_winfs::current_identity().ok();
    let mut profiles: Vec<Profile> = registered()
        .into_iter()
        .filter_map(|(sid, folder)| {
            let path = std::path::Path::new(&folder);
            let name = path.file_name()?.to_str()?.to_owned();
            // A registered profile whose folder is gone has nothing to back up.
            if !std::fs::symlink_metadata(path).ok()?.is_dir() {
                return None;
            }
            Some(Profile {
                current: current
                    .as_ref()
                    .is_some_and(|c| c.sid.eq_ignore_ascii_case(&sid)),
                sid,
                name,
                path: folder,
            })
        })
        .collect();
    profiles.sort_by(|a, b| {
        (!a.current, a.name.to_lowercase()).cmp(&(!b.current, b.name.to_lowercase()))
    });
    profiles
}

#[cfg(not(windows))]
pub fn list() -> Vec<Profile> {
    Vec::new()
}

/// True for the SID of a person's account: a local or domain account
/// (`S-1-5-21-…`) or a Microsoft Entra ID work account (`S-1-12-1-…`). The
/// system's own accounts are neither.
#[cfg(windows)]
fn person(sid: &str) -> bool {
    sid.starts_with("S-1-5-21-") || sid.starts_with("S-1-12-1-")
}

/// The accounts Windows has a profile for, as (SID, profile folder). Only
/// people's accounts: the system's own accounts are not listed.
#[cfg(windows)]
fn registered() -> Vec<(String, String)> {
    use winreg::{RegKey, enums::*};
    let Ok(list) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList",
        KEY_READ | KEY_WOW64_64KEY,
    ) else {
        return Vec::new();
    };
    list.enum_keys()
        .flatten()
        // A ".bak" entry is a profile Windows failed to load and set aside.
        .filter(|sid| person(sid) && !sid.ends_with(".bak"))
        .filter_map(|sid| {
            let folder = list
                .open_subkey_with_flags(&sid, KEY_READ | KEY_WOW64_64KEY)
                .and_then(|entry| entry.get_value::<String, _>("ProfileImagePath"))
                .ok()?;
            Some((sid, folder))
        })
        .collect()
}

fn same(a: &[String], b: &[String]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.to_lowercase() == y.to_lowercase())
}

/// True if `path`, which is below `AppData`, is one of the chosen application
/// data folders, leads to one, or is inside one and not in a cache.
fn chosen_application_data(path: &[String], app_data: &[Vec<String>]) -> bool {
    app_data.iter().any(|chosen| {
        if path.len() <= chosen.len() {
            // The chosen folder itself, or a folder on the way to it.
            same(path, &chosen[..path.len()])
        } else {
            let (folder, inside) = path.split_at(chosen.len());
            same(folder, chosen) && !inside.iter().any(|name| applications::is_cache(name))
        }
    })
}

/// True for a path below a profile folder that a profile backup does not carry.
///
/// - `AppData` holds application data. Only the folders in `app_data` are
///   carried, which are the ones the user chose in the applications step, and
///   within them not the caches that applications rebuild by themselves.
/// - `NTUSER.DAT` and the files beside it are the account's registry. Windows
///   keeps them locked, and one account's registry cannot be put onto another.
///   Settings are carried by the settings step instead.
///
/// `app_data` holds paths below the profile, each starting with `AppData`.
pub fn leave_out(path: &[String], app_data: &[Vec<String>]) -> bool {
    match path {
        [name] if name.to_lowercase().starts_with("ntuser.") => true,
        [first, ..] if first.eq_ignore_ascii_case(applications::APP_DATA) => {
            !chosen_application_data(path, app_data)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn local_domain_and_work_accounts_are_people_and_system_accounts_are_not() {
        assert!(person("S-1-5-21-1004336348-1177238915-682003330-1001"));
        assert!(person(
            "S-1-12-1-1234567890-1234567890-1234567890-1234567890"
        ));
        for system in ["S-1-5-18", "S-1-5-19", "S-1-5-20", "S-1-5-80-1"] {
            assert!(!person(system), "{system}");
        }
    }

    fn path(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn application_data_and_the_registry_files_are_left_out_of_a_profile() {
        for left_out in [
            &["AppData"][..],
            &["appdata"],
            &["AppData", "Roaming", "Mozilla"],
            &["NTUSER.DAT"],
            &["ntuser.dat.LOG1"],
            &["ntuser.ini"],
            &["NTUSER.DAT{53b39e88-18c4-11ea-a811-000d3aa4692b}.TM.blf"],
        ] {
            assert!(leave_out(&path(left_out), &[]), "{left_out:?}");
        }
    }

    #[test]
    fn the_users_own_files_are_carried_even_when_their_names_look_similar() {
        for carried in [
            &["Documents"][..],
            &["Desktop", "AppData"],
            &["Documents", "NTUSER.DAT"],
            &["Documents", "Cache"],
            &["AppData Backup"],
            &["ntuser"],
            &["my ntuser.dat notes.txt"],
        ] {
            assert!(!leave_out(&path(carried), &[]), "{carried:?}");
        }
    }

    #[test]
    fn only_the_chosen_application_data_is_carried_and_not_its_caches() {
        let chosen = [
            path(&["AppData", "Roaming", "Mozilla", "Firefox"]),
            path(&["AppData", "Local", "Google", "Chrome"]),
        ];
        for carried in [
            // The way down to a chosen folder.
            &["AppData"][..],
            &["appdata", "roaming"],
            &["AppData", "Roaming", "Mozilla"],
            // The folder and what is in it.
            &["AppData", "Roaming", "Mozilla", "Firefox"],
            &[
                "AppData",
                "Roaming",
                "mozilla",
                "firefox",
                "Profiles",
                "abc",
                "places.sqlite",
            ],
            &[
                "AppData",
                "Local",
                "Google",
                "Chrome",
                "User Data",
                "Default",
                "Bookmarks",
            ],
        ] {
            assert!(!leave_out(&path(carried), &chosen), "{carried:?}");
        }
        for left_out in [
            // Other areas, publishers and products.
            &["AppData", "LocalLow"][..],
            &["AppData", "Roaming", "Slack"],
            &["AppData", "Roaming", "Mozilla", "Thunderbird"],
            &["AppData", "Local", "Google", "DriveFS"],
            &["AppData", "Roaming", "Mozilla", "Firefox Backup"],
            // Caches inside a chosen folder, and everything in them.
            &[
                "AppData",
                "Local",
                "Google",
                "Chrome",
                "User Data",
                "Default",
                "Cache",
            ],
            &[
                "AppData",
                "Local",
                "Google",
                "Chrome",
                "User Data",
                "Default",
                "Code Cache",
                "js",
                "x",
            ],
            &[
                "AppData", "Roaming", "Mozilla", "Firefox", "Profiles", "abc", "cache2",
            ],
        ] {
            assert!(leave_out(&path(left_out), &chosen), "{left_out:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_signed_in_user_is_listed_first_with_an_existing_folder() {
        let profiles = list();
        let first = profiles
            .first()
            .expect("the test runs as a user with a profile");
        assert!(first.current, "{profiles:?}");
        assert!(std::path::Path::new(&first.path).is_dir());
        assert_eq!(profiles.iter().filter(|p| p.current).count(), 1);
    }
}
