//! The user profiles on this PC, and what a profile backup leaves out.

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
    let mut profiles: Vec<Profile> = crate::system::discover()
        .profiles
        .into_iter()
        .filter_map(|p| {
            let path = std::path::Path::new(&p.path);
            let name = path.file_name()?.to_str()?.to_owned();
            // A registered profile whose folder is gone has nothing to back up.
            let folder = std::fs::symlink_metadata(path).ok()?;
            if !folder.is_dir() {
                return None;
            }
            Some(Profile {
                current: current
                    .as_ref()
                    .is_some_and(|c| c.sid.eq_ignore_ascii_case(&p.sid)),
                sid: p.sid,
                name,
                path: p.path,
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

/// True for a path below a profile folder that a profile backup does not carry.
///
/// - `AppData` holds application data. It is carried by the applications step,
///   for the applications the user chooses, and not as part of the profile.
/// - `NTUSER.DAT` and the files beside it are the account's registry. Windows
///   keeps them locked, and one account's registry cannot be put onto another.
///   Settings are carried by the settings step instead.
pub fn leave_out(path: &[String]) -> bool {
    let [name] = path else {
        return false;
    };
    let name = name.to_lowercase();
    name == "appdata" || name.starts_with("ntuser.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn application_data_and_the_registry_files_are_left_out_of_a_profile() {
        for left_out in [
            &["AppData"][..],
            &["appdata"],
            &["NTUSER.DAT"],
            &["ntuser.dat.LOG1"],
            &["ntuser.ini"],
            &["NTUSER.DAT{53b39e88-18c4-11ea-a811-000d3aa4692b}.TM.blf"],
        ] {
            assert!(leave_out(&path(left_out)), "{left_out:?}");
        }
    }

    #[test]
    fn the_users_own_files_are_carried_even_when_their_names_look_similar() {
        for carried in [
            &["Documents"][..],
            &["Desktop", "AppData"],
            &["Documents", "NTUSER.DAT"],
            &["AppData Backup"],
            &["ntuser"],
            &["my ntuser.dat notes.txt"],
        ] {
            assert!(!leave_out(&path(carried)), "{carried:?}");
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
