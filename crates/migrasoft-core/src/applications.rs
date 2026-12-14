//! Installed applications, and the data each one keeps in a user profile.
//!
//! An installed program cannot be copied to another PC and be expected to run:
//! it has to be installed there. What can be carried is the application's data,
//! which lives under `AppData` in the profile, and a list of what was installed
//! so the user knows what to put back.
//!
//! Which folder under `AppData` belongs to which application is not recorded
//! anywhere by Windows. This module works it out from the names:
//!
//! - `Roaming\Zoom` belongs to "Zoom Workplace": the folder is named after the
//!   application or one of its distinctive words.
//! - `Local\Google\Chrome` belongs to "Google Chrome": the outer folder is named
//!   after the publisher and the inner one after the product.
//! - `Local\Google` on its own belongs to no single application. A folder named
//!   only after the publisher is taken as an application's own data just when
//!   the application has no other name (Slack, by Slack Technologies) or when
//!   the folder holds files directly, and never when it is one of the large
//!   publishers' shared folders in [`PUBLISHER_FOLDERS`].
//! - Microsoft 365 keeps its data in folders named after its parts (Word,
//!   Templates, Signatures), which no rule can find, so they are listed in
//!   [`KNOWN`].
//!
//! The rules prefer to miss a folder over taking one that belongs to something
//! else. An application whose data is not found is still listed, as something
//! to reinstall, and data folders that no application claims are offered to
//! the user separately by [`unclaimed`].

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// The folder in a profile that holds application data.
pub const APP_DATA: &str = "AppData";
/// The parts of `AppData` that applications keep data in.
const AREAS: [&str; 3] = ["Roaming", "Local", "LocalLow"];
/// Name of the backup document that holds the application list.
pub const DOCUMENT: &str = "applications";

/// A program installed on this PC.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub name: String,
    pub version: String,
    pub publisher: String,
}

/// An installed program together with the data folders found for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Application {
    #[serde(flatten)]
    pub installed: Installed,
    /// Folders below a profile, such as `["AppData", "Roaming", "Mozilla", "Firefox"]`.
    pub data: Vec<Vec<String>>,
    /// The application's keys in the signed-in user's registry, as names below
    /// `HKEY_CURRENT_USER\Software`, such as `["SimonTatham", "PuTTY"]`. Found
    /// by [`crate::application_settings::find`]; a backup made before these were
    /// carried has none.
    #[serde(default)]
    pub registry: Vec<Vec<String>>,
}

/// The application list as it is stored in a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub schema: u32,
    pub applications: Vec<Application>,
}

/// The programs Windows lists under "Installed apps", without the updates and
/// system components it hides there.
#[cfg(windows)]
pub fn installed() -> Vec<Installed> {
    use winreg::{RegKey, enums::*};
    const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut found = BTreeSet::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let Ok(base) = RegKey::predef(hive).open_subkey_with_flags(UNINSTALL, KEY_READ | view)
            else {
                continue;
            };
            for id in base.enum_keys().flatten() {
                let Ok(key) = base.open_subkey_with_flags(&id, KEY_READ | view) else {
                    continue;
                };
                let name: String = key.get_value("DisplayName").unwrap_or_default();
                let system: u32 = key.get_value("SystemComponent").unwrap_or_default();
                let update_of: String = key.get_value("ParentKeyName").unwrap_or_default();
                if name.trim().is_empty() || system == 1 || !update_of.is_empty() {
                    continue;
                }
                found.insert(Installed {
                    name: name.trim().to_owned(),
                    version: key.get_value("DisplayVersion").unwrap_or_default(),
                    publisher: key.get_value("Publisher").unwrap_or_default(),
                });
            }
        }
    }
    one_per_name(found.into_iter().collect())
}

#[cfg(not(windows))]
pub fn installed() -> Vec<Installed> {
    Vec::new()
}

/// One entry per application name, whatever its case. Windows often registers a
/// program twice (for the PC and for the user, or as 32-bit and 64-bit); the
/// entry with the higher version is kept.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn one_per_name(mut found: Vec<Installed>) -> Vec<Installed> {
    found.sort_by_key(|a| {
        (
            a.name.to_lowercase(),
            a.version.clone(),
            a.publisher.clone(),
        )
    });
    found.reverse();
    found.dedup_by_key(|a| a.name.to_lowercase());
    found.reverse();
    found
}

/// Words in an application's name that say nothing about which application it is.
const NOISE: &[&str] = &[
    "x64",
    "x86",
    "64",
    "32",
    "bit",
    "amd64",
    "arm64",
    "win64",
    "win32",
    "en",
    "us",
    "gb",
    "user",
    "machine",
    "the",
    "for",
    "and",
    "version",
    "edition",
    "update",
    "setup",
    "installer",
    "inc",
    "llc",
    "ltd",
    "corp",
    "corporation",
    "gmbh",
    "software",
    "app",
    "apps",
    "application",
    "data",
    "tools",
    "tool",
    "client",
    "desktop",
    "windows",
    "system",
    "common",
    "shared",
    "local",
    "temp",
];

/// Folders below `AppData` that are never an application's own data.
const NOT_APPLICATION_DATA: &[&[&str]] = &[
    &["local", "temp"],
    &["local", "packages"],
    &["local", "programs"],
    &["local", "crashdumps"],
    &["local", "d3dscache"],
    &["local", "microsoft", "windows"],
    &["local", "microsoft", "windowsapps"],
    &["roaming", "microsoft", "windows"],
];

/// First-level folders that hold the data of many products, so are never one
/// application's own. Their sub-folders are matched product by product.
const PUBLISHER_FOLDERS: &[&str] = &[
    "microsoft",
    "google",
    "mozilla",
    "adobe",
    "apple",
    "jetbrains",
    "nvidia",
    "intel",
    "amd",
    "oracle",
];

/// Data folders the name rules cannot find, for applications common enough to
/// list. Each entry is the text an application's name must contain, and its
/// folders below `AppData`. Outlook's mailbox cache under `Local` is left out:
/// it is large and Outlook downloads it again.
const KNOWN: &[(&[&str], &[&[&str]])] = &[(
    &["microsoft 365", "microsoft office"],
    &[
        &["Roaming", "Microsoft", "Office"],
        &["Roaming", "Microsoft", "Templates"],
        &["Roaming", "Microsoft", "Signatures"],
        &["Roaming", "Microsoft", "Stationery"],
        &["Roaming", "Microsoft", "Proof"],
        &["Roaming", "Microsoft", "UProof"],
        &["Roaming", "Microsoft", "Word"],
        &["Roaming", "Microsoft", "Excel"],
        &["Roaming", "Microsoft", "PowerPoint"],
        &["Roaming", "Microsoft", "Outlook"],
        &["Roaming", "Microsoft", "OneNote"],
        &["Roaming", "Microsoft", "Document Building Blocks"],
        &["Roaming", "Microsoft", "QuickStyles"],
    ],
)];

/// Folder names that hold only caches and crash reports, which an application
/// rebuilds by itself. They are often most of an application's size.
const CACHES: &[&str] = &[
    "cache",
    "cache2",
    "code cache",
    "gpucache",
    "shadercache",
    "grshadercache",
    "dawncache",
    "cachestorage",
    "cacheddata",
    "crashpad",
    "crashdumps",
];

/// True for a folder name that holds only caches or crash reports.
pub fn is_cache(name: &str) -> bool {
    CACHES.contains(&name.to_lowercase().as_str())
}

/// Letters and digits of `text`, lowercased. `+` and `#` are kept because they
/// tell names apart ("Notepad++", "C#").
fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '+' | '#'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The distinctive words of a name: at least three characters, not a number or
/// version, and not in [`NOISE`].
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '+' | '#')))
        .map(str::to_lowercase)
        .filter(|w| {
            w.chars().count() >= 3
                && !w.chars().all(|c| c.is_ascii_digit())
                && !NOISE.contains(&w.as_str())
        })
        .collect()
}

/// A folder name without a trailing version, so "PyCharm2024.1" reads as "pycharm".
fn without_version(folder: &str) -> String {
    squash(
        folder.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '_' | ' ')),
    )
}

/// A folder that may hold an application's data.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Candidate {
    /// Path below `AppData`, such as `["Roaming", "Mozilla", "Firefox"]`.
    pub path: Vec<String>,
    /// True if the folder holds files directly, not only sub-folders.
    pub has_files: bool,
}

/// True if `folder` is `name` as a whole, allowing for what installers add after
/// it: "7-Zip" is "7-Zip 24.08 (x64)", but "Zoom" is not "ZoomIt".
fn is_whole_name(folder: &str, name: &str) -> bool {
    let (folder, name) = (squash(folder), squash(name));
    name.strip_prefix(folder.as_str())
        .is_some_and(|rest| !rest.chars().next().is_some_and(char::is_alphabetic))
}

/// True if `candidate` holds the data of `application`. See the module
/// description for the rules.
pub fn holds_data_of(application: &Installed, candidate: &Candidate) -> bool {
    let name_words = words(&application.name);
    let publisher_words = words(&application.publisher);
    let is_word = |folder: &str, words: &[String]| {
        let (squashed, unversioned) = (squash(folder), without_version(folder));
        words.iter().any(|w| *w == squashed || *w == unversioned)
    };
    let long_enough = |folder: &str| squash(folder).chars().count() >= 3;
    // Words of the name that are not also the publisher's: they name the product.
    let product_words: Vec<String> = name_words
        .iter()
        .filter(|w| !publisher_words.contains(w))
        .cloned()
        .collect();
    let name = application.name.to_lowercase();
    let known = KNOWN.iter().any(|(names, folders)| {
        names.iter().any(|n| name.contains(n))
            && folders.iter().any(|folder| {
                folder.len() == candidate.path.len()
                    && folder
                        .iter()
                        .zip(&candidate.path)
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
            })
    });
    if known {
        return true;
    }
    match candidate.path.as_slice() {
        [_area, own] => {
            long_enough(own)
                && !PUBLISHER_FOLDERS.contains(&squash(own).as_str())
                && (is_whole_name(own, &application.name)
                    || is_word(own, &product_words)
                    // Named after the publisher only: see the module description.
                    || (is_word(own, &name_words)
                        && (product_words.is_empty() || candidate.has_files)))
        }
        [_area, publisher, product] => {
            // Named after one word of the publisher or of the application, or
            // after the publisher in full: "SimonTatham" is Simon Tatham.
            let by_publisher = is_word(publisher, &publisher_words)
                || is_word(publisher, &name_words)
                || (long_enough(publisher) && squash(publisher) == squash(&application.publisher));
            by_publisher
                && long_enough(product)
                && (is_whole_name(product, &application.name) || is_word(product, &name_words))
        }
        _ => false,
    }
}

/// The sub-folders of `folder` by name, and whether it holds any files.
fn contents(folder: &Path) -> (Vec<String>, bool) {
    let Ok(entries) = fs::read_dir(folder) else {
        return (Vec::new(), false);
    };
    let (mut names, mut has_files) = (Vec::new(), false);
    for entry in entries.flatten() {
        // `file_type` does not follow links, so a junction is neither.
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => names.extend(entry.file_name().into_string().ok()),
            Ok(kind) if kind.is_file() => has_files = true,
            _ => {}
        }
    }
    names.sort();
    (names, has_files)
}

fn never_application_data(folder: &[String]) -> bool {
    let lowered: Vec<String> = folder.iter().map(|n| n.to_lowercase()).collect();
    NOT_APPLICATION_DATA.iter().any(|excluded| {
        lowered
            .iter()
            .map(String::as_str)
            .eq(excluded.iter().copied())
    })
}

/// The folders one and two levels below the application-data areas of
/// `profile`. These are the places an application's data can be.
pub fn candidates(profile: &Path) -> Vec<Candidate> {
    let mut found = Vec::new();
    for area in AREAS {
        let area_path = profile.join(APP_DATA).join(area);
        for first in contents(&area_path).0 {
            let one = vec![area.to_owned(), first.clone()];
            if never_application_data(&one) {
                continue;
            }
            let (inner, has_files) = contents(&area_path.join(&first));
            for second in inner {
                let two = vec![area.to_owned(), first.clone(), second];
                if !never_application_data(&two) {
                    found.push(Candidate {
                        path: two,
                        has_files: true,
                    });
                }
            }
            found.push(Candidate {
                path: one,
                has_files,
            });
        }
    }
    found
}

/// The installed applications with the data folders found for each in `profiles`.
/// An application's folders are given as paths below a profile.
pub fn with_data(installed: Vec<Installed>, profiles: &[PathBuf]) -> Vec<Application> {
    // The same folder in two profiles counts once, with files if either has them.
    let mut candidates: Vec<Candidate> = profiles.iter().flat_map(|p| candidates(p)).collect();
    candidates.sort_by(|a, b| (&a.path, !a.has_files).cmp(&(&b.path, !b.has_files)));
    candidates.dedup_by(|later, first| later.path == first.path);
    installed
        .into_iter()
        .map(|installed| {
            let matched: Vec<&Vec<String>> = candidates
                .iter()
                .filter(|candidate| holds_data_of(&installed, candidate))
                .map(|candidate| &candidate.path)
                .collect();
            let data = matched
                .iter()
                // A folder inside another chosen folder adds nothing.
                .filter(|folder| {
                    !matched
                        .iter()
                        .any(|outer| outer.len() < folder.len() && folder.starts_with(outer))
                })
                .map(|folder| {
                    let mut path = vec![APP_DATA.to_owned()];
                    path.extend(folder.iter().cloned());
                    path
                })
                .collect();
            Application {
                installed,
                data,
                registry: Vec::new(),
            }
        })
        .collect()
}

/// The first-level data folders of `profiles` that none of `applications`
/// claims, in whole or in part, as paths below a profile. They belong to
/// programs Windows does not list as installed, such as portable programs and
/// command-line tools, and the user can choose to carry them too.
pub fn unclaimed(applications: &[Application], profiles: &[PathBuf]) -> Vec<Vec<String>> {
    let claimed: Vec<&Vec<String>> = applications.iter().flat_map(|a| &a.data).collect();
    let folders: BTreeSet<Vec<String>> = profiles
        .iter()
        .flat_map(|p| candidates(p))
        .filter(|c| c.path.len() == 2)
        .filter(|c| !PUBLISHER_FOLDERS.contains(&squash(&c.path[1]).as_str()))
        .map(|c| {
            let mut path = vec![APP_DATA.to_owned()];
            path.extend(c.path);
            path
        })
        .collect();
    folders
        .into_iter()
        .filter(|folder| {
            !claimed
                .iter()
                .any(|c| c.starts_with(folder) || folder.starts_with(c))
        })
        .collect()
}

/// The application list as a backup document.
pub fn to_document(applications: &[Application]) -> Vec<u8> {
    let saved = Saved {
        schema: 1,
        applications: applications.to_vec(),
    };
    serde_json::to_vec(&saved).expect("the application list is plain data")
}

/// Reads the application list from a backup document.
pub fn from_document(bytes: &[u8]) -> Option<Vec<Application>> {
    let saved: Saved = serde_json::from_slice(bytes).ok()?;
    (saved.schema == 1).then_some(saved.applications)
}

/// An application's name without the version numbers some put in it, in lower
/// case: "7-Zip 24.08 (x64)" and "7-Zip 25.01 (x64)" are the same product.
fn product(name: &str) -> String {
    let version = |word: &str| {
        let word = word.trim_start_matches(['v', 'V']);
        word.contains('.') && word.chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    name.split_whitespace()
        .filter(|word| !version(word))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The applications from a backup that are not installed here. A newer or
/// older version of the same product counts as installed.
pub fn to_reinstall<'a>(saved: &'a [Application], here: &[Installed]) -> Vec<&'a Application> {
    let present: BTreeSet<String> = here.iter().map(|i| product(&i.name)).collect();
    saved
        .iter()
        .filter(|a| !present.contains(&product(&a.installed.name)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, publisher: &str) -> Installed {
        Installed {
            name: name.into(),
            version: "1.0".into(),
            publisher: publisher.into(),
        }
    }

    fn path(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    /// A folder as a candidate. Only a first-level folder can lack files of its own.
    fn folder(names: &[&str], has_files: bool) -> Candidate {
        Candidate {
            path: path(names),
            has_files,
        }
    }

    #[test]
    fn data_folders_are_found_for_well_known_applications() {
        let cases: &[(&str, &str, &[&str])] = &[
            (
                "Mozilla Firefox (x64 en-US)",
                "Mozilla",
                &["Roaming", "Mozilla", "Firefox"],
            ),
            (
                "Google Chrome",
                "Google LLC",
                &["Local", "Google", "Chrome"],
            ),
            (
                "Microsoft Edge",
                "Microsoft Corporation",
                &["Local", "Microsoft", "Edge"],
            ),
            (
                "Microsoft Visual Studio Code (User)",
                "Microsoft Corporation",
                &["Roaming", "Code"],
            ),
            (
                "Notepad++ (64-bit x64)",
                "Notepad++ Team",
                &["Roaming", "Notepad++"],
            ),
            ("7-Zip 24.08 (x64)", "Igor Pavlov", &["Roaming", "7-Zip"]),
            ("Slack", "Slack Technologies Inc.", &["Roaming", "Slack"]),
            (
                "PyCharm 2024.1",
                "JetBrains s.r.o.",
                &["Roaming", "JetBrains", "PyCharm2024.1"],
            ),
            (
                "Mozilla Thunderbird (x64 en-US)",
                "Mozilla",
                &["Roaming", "Thunderbird"],
            ),
            ("VLC media player", "VideoLAN", &["Roaming", "vlc"]),
            ("Git", "The Git Development Community", &["Local", "Git"]),
        ];
        for (name, publisher, names) in cases {
            // Found whether or not the folder holds files directly.
            for has_files in [false, true] {
                let candidate = folder(names, has_files);
                assert!(
                    holds_data_of(&app(name, publisher), &candidate),
                    "{name} and {names:?}"
                );
            }
        }
    }

    #[test]
    fn a_folder_named_after_the_publisher_is_the_applications_own_only_if_it_holds_files() {
        // "Zoom Workplace" by Zoom keeps its data in a folder called Zoom, with files in it.
        let zoom = app("Zoom Workplace", "Zoom Video Communications, Inc.");
        assert!(holds_data_of(&zoom, &folder(&["Roaming", "Zoom"], true)));
        // A publisher's folder holds one sub-folder per product and no files of its own.
        let contoso = app("Contoso Ledger", "Contoso Ltd");
        assert!(!holds_data_of(
            &contoso,
            &folder(&["Roaming", "Contoso"], false)
        ));
        assert!(holds_data_of(
            &contoso,
            &folder(&["Roaming", "Contoso", "Ledger"], true)
        ));
    }

    /// Found on a real PC: `AppData\Local\Microsoft` does hold files directly, so
    /// "Microsoft 365 Apps for enterprise" was given the whole folder, with Edge,
    /// Teams and Windows data in it.
    #[test]
    fn the_large_publishers_shared_folders_are_never_one_applications_own() {
        for (name, publisher, names) in [
            ("Google Chrome", "Google LLC", ["Local", "Google"]),
            ("Mozilla Firefox", "Mozilla", ["Roaming", "Mozilla"]),
            ("Mozilla Thunderbird", "Mozilla", ["Roaming", "Mozilla"]),
            (
                "Microsoft Edge",
                "Microsoft Corporation",
                ["Local", "Microsoft"],
            ),
            (
                "Microsoft 365 Apps for enterprise - en-us",
                "Microsoft Corporation",
                ["Local", "Microsoft"],
            ),
            (
                "Microsoft 365 Apps for enterprise - en-us",
                "Microsoft Corporation",
                ["Roaming", "Microsoft"],
            ),
            (
                "Microsoft",
                "Microsoft Corporation",
                ["Roaming", "Microsoft"],
            ),
            ("Adobe Acrobat", "Adobe Inc.", ["Roaming", "Adobe"]),
        ] {
            for has_files in [false, true] {
                let candidate = folder(&names, has_files);
                assert!(!holds_data_of(&app(name, publisher), &candidate), "{name}");
            }
        }
    }

    #[test]
    fn microsoft_365_gets_its_listed_folders_and_nothing_else_of_microsofts() {
        for name in [
            "Microsoft 365 Apps for enterprise - en-us",
            "Microsoft Office Professional Plus 2021",
        ] {
            let office = app(name, "Microsoft Corporation");
            for carried in ["Templates", "Signatures", "Word", "outlook", "UProof"] {
                let candidate = folder(&["Roaming", "Microsoft", carried], true);
                assert!(holds_data_of(&office, &candidate), "{name} and {carried}");
            }
            for other in [
                &["Roaming", "Microsoft", "Windows"][..],
                &["Roaming", "Microsoft", "Teams"],
                &["Local", "Microsoft", "Edge"],
                // The mailbox cache, which Outlook downloads again.
                &["Local", "Microsoft", "Outlook"],
                &["Roaming", "Templates"],
            ] {
                assert!(
                    !holds_data_of(&office, &folder(other, true)),
                    "{name} and {other:?}"
                );
            }
        }
        // Another Microsoft product does not get Office's folders.
        let edge = app("Microsoft Edge", "Microsoft Corporation");
        assert!(!holds_data_of(
            &edge,
            &folder(&["Roaming", "Microsoft", "Templates"], true)
        ));
    }

    #[test]
    fn an_application_registered_twice_is_listed_once_with_its_higher_version() {
        let entry = |name: &str, version: &str| Installed {
            name: name.into(),
            version: version.into(),
            publisher: "Docker Inc.".into(),
        };
        let listed = one_per_name(vec![
            entry("Docker Desktop", "4.30.0"),
            entry("Slack", "4.1"),
            entry("docker desktop", "4.41.2"),
            entry("Docker Desktop", "4.41.2"),
        ]);
        let shown: Vec<_> = listed
            .iter()
            .map(|a| (a.name.to_lowercase(), a.version.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("docker desktop".to_owned(), "4.41.2"),
                ("slack".to_owned(), "4.1")
            ]
        );
    }

    #[test]
    fn data_folders_that_no_application_claims_are_offered_separately() {
        let dir = tempfile::tempdir().unwrap();
        let alice = profile(
            dir.path(),
            &[
                "AppData/Roaming/Mozilla/Firefox",
                "AppData/Roaming/Zoom/data",
                "AppData/Roaming/NuGet",
                "AppData/Roaming/Blender Foundation/Blender",
                "AppData/Roaming/Microsoft/Word",
                "AppData/Local/Temp/junk",
                "AppData/Local/Google/DriveFS",
            ],
        );
        fs::write(alice.join("AppData/Roaming/Zoom/Zoom.us.ini"), b"").unwrap();
        let installed = vec![
            app("Mozilla Firefox", "Mozilla"),
            app("Zoom Workplace", "Zoom Video Communications"),
        ];
        let profiles = [alice];
        let applications = with_data(installed, &profiles);
        let offered: Vec<String> = unclaimed(&applications, &profiles)
            .iter()
            .map(|f| f.join("/"))
            .collect();
        // Not Zoom (claimed), not the shared publisher folders, not Temp.
        assert_eq!(
            offered,
            [
                "AppData/Roaming/Blender Foundation",
                "AppData/Roaming/NuGet"
            ]
        );
    }

    #[test]
    fn a_folder_is_not_given_to_an_application_it_only_resembles() {
        let cases: &[(&str, &str, &[&str])] = &[
            // Another product of the same publisher.
            (
                "Google Chrome",
                "Google LLC",
                &["Local", "Google", "DriveFS"],
            ),
            (
                "Microsoft Edge",
                "Microsoft Corporation",
                &["Local", "Microsoft", "Teams"],
            ),
            (
                "Mozilla Firefox",
                "Mozilla",
                &["Roaming", "Mozilla", "Thunderbird"],
            ),
            (
                "Microsoft Visual Studio Code",
                "Microsoft Corporation",
                &["Roaming", "Microsoft", "VisualStudio"],
            ),
            // The right product name under someone else's folder.
            (
                "Google Chrome",
                "Google LLC",
                &["Local", "Contoso", "Chrome"],
            ),
            // Words that say nothing about which application it is.
            (
                "Contoso Desktop Client (x64)",
                "Contoso",
                &["Roaming", "Desktop"],
            ),
            ("Fabrikam Tools 64 bit", "Fabrikam", &["Local", "Tools"]),
            ("Fabrikam Update", "Fabrikam", &["Local", "Temp"]),
            // Short folder names match too easily.
            ("Go Programming Language", "Go Authors", &["Roaming", "go"]),
            // A different application whose name merely starts with this one.
            ("Slack", "Slack Technologies", &["Roaming", "Slackware"]),
            ("Zoom", "Zoom", &["Roaming", "ZoomIt"]),
            ("Zoom", "Zoom", &["Roaming", "Zo"]),
            // Deeper or shallower than an application's folder.
            (
                "Mozilla Firefox",
                "Mozilla",
                &["Roaming", "Mozilla", "Firefox", "Profiles"],
            ),
            ("Mozilla Firefox", "Mozilla", &["Roaming"]),
        ];
        for (name, publisher, names) in cases {
            for has_files in [false, true] {
                let candidate = folder(names, has_files);
                assert!(
                    !holds_data_of(&app(name, publisher), &candidate),
                    "{name} and {names:?}"
                );
            }
        }
    }

    /// Known limit: the folder is named after neither the application nor a word in
    /// its name, so the data is not found and the application is reinstall-only.
    #[test]
    fn an_application_whose_folder_has_another_name_is_not_matched() {
        let brave = app("Brave", "Brave Software Inc");
        assert!(!holds_data_of(
            &brave,
            &folder(&["Local", "BraveSoftware", "Brave-Browser"], true)
        ));
    }

    fn profile(root: &Path, folders: &[&str]) -> PathBuf {
        let profile = root.join("alice");
        for folder in folders {
            fs::create_dir_all(profile.join(folder)).unwrap();
        }
        profile
    }

    #[test]
    fn candidates_are_the_first_two_levels_without_system_and_installed_program_folders() {
        let dir = tempfile::tempdir().unwrap();
        let profile = profile(
            dir.path(),
            &[
                "AppData/Roaming/Mozilla/Firefox/Profiles/abc",
                "AppData/Roaming/Microsoft/Windows/Start Menu",
                "AppData/Roaming/Microsoft/Word",
                "AppData/Roaming/Zoom/data",
                "AppData/Local/Temp/junk",
                "AppData/Local/Packages/Some.App",
                "AppData/Local/Programs/Some App",
                "AppData/Local/Google/Chrome/User Data",
                "AppData/LocalLow/Sun/Java",
                "Documents/Roaming/NotAppData",
            ],
        );
        fs::write(profile.join("AppData/Roaming/a-file.txt"), b"").unwrap();
        fs::write(profile.join("AppData/Roaming/Zoom/Zoom.us.ini"), b"").unwrap();
        let found: BTreeSet<(String, bool)> = candidates(&profile)
            .into_iter()
            .filter(|c| c.path.len() == 2)
            .map(|c| (c.path.join("/"), c.has_files))
            .collect();
        let expected = [
            ("Local/Google", false),
            ("LocalLow/Sun", false),
            ("Roaming/Microsoft", false),
            ("Roaming/Mozilla", false),
            ("Roaming/Zoom", true),
        ];
        assert_eq!(
            found,
            expected
                .iter()
                .map(|(p, f)| ((*p).to_owned(), *f))
                .collect()
        );
        let inner: BTreeSet<String> = candidates(&profile)
            .into_iter()
            .filter(|c| c.path.len() == 3)
            .map(|c| c.path.join("/"))
            .collect();
        let expected = [
            "Local/Google/Chrome",
            "LocalLow/Sun/Java",
            "Roaming/Microsoft/Word",
            "Roaming/Mozilla/Firefox",
            "Roaming/Zoom/data",
        ];
        assert_eq!(inner, expected.iter().map(|e| (*e).to_owned()).collect());
    }

    #[test]
    fn applications_get_their_data_folders_and_the_rest_are_reinstall_only() {
        let dir = tempfile::tempdir().unwrap();
        let alice = profile(
            dir.path(),
            &[
                "AppData/Roaming/Mozilla/Firefox",
                "AppData/Roaming/Mozilla/Extensions",
                "AppData/Local/Mozilla/Firefox",
                "AppData/Roaming/Zoom/data",
                "AppData/Roaming/Slack/Slack",
            ],
        );
        fs::write(alice.join("AppData/Roaming/Zoom/Zoom.us.ini"), b"").unwrap();
        let bob = dir.path().join("bob");
        fs::create_dir_all(bob.join("AppData/Roaming/Thunderbird")).unwrap();
        let installed = vec![
            app("Mozilla Firefox (x64 en-US)", "Mozilla"),
            app("Slack", "Slack Technologies"),
            app("Zoom Workplace", "Zoom Video Communications"),
            app("Mozilla Thunderbird", "Mozilla"),
            app("Contoso Accounting", "Contoso"),
        ];
        let listed = with_data(installed, &[alice, bob]);
        let data = |index: usize| -> Vec<String> {
            listed[index].data.iter().map(|d| d.join("/")).collect()
        };
        // The product's folders, not the publisher's folder around them.
        assert_eq!(
            data(0),
            [
                "AppData/Local/Mozilla/Firefox",
                "AppData/Roaming/Mozilla/Firefox"
            ]
        );
        // "Slack/Slack" is inside "Slack", so only the outer folder is listed.
        assert_eq!(data(1), ["AppData/Roaming/Slack"]);
        assert_eq!(data(2), ["AppData/Roaming/Zoom"]);
        // Found in another profile, and Firefox's publisher folder is not taken with it.
        assert_eq!(data(3), ["AppData/Roaming/Thunderbird"]);
        assert!(data(4).is_empty());
    }

    #[test]
    fn another_version_of_the_same_product_is_not_listed_to_install_again() {
        let saved: Vec<Application> = [
            "7-Zip 24.08 (x64)",
            "Python 3.12.1 (64-bit)",
            "Microsoft 365",
            "Notepad++ v8.6.2",
            "Blender",
        ]
        .iter()
        .map(|name| Application {
            installed: app(name, ""),
            data: Vec::new(),
            registry: Vec::new(),
        })
        .collect();
        let here = [
            app("7-Zip 25.01 (x64)", ""),
            app("python 3.13.0 (64-bit)", ""),
            app("Notepad++ 8.7", ""),
            // A different product, however close the name.
            app("Microsoft 365 Copilot", ""),
        ];
        let missing: Vec<&str> = to_reinstall(&saved, &here)
            .iter()
            .map(|a| a.installed.name.as_str())
            .collect();
        assert_eq!(missing, ["Microsoft 365", "Blender"]);
    }

    #[test]
    fn the_application_list_survives_a_backup_and_says_what_to_reinstall() {
        let saved = vec![
            Application {
                installed: app("Mozilla Firefox", "Mozilla"),
                data: vec![path(&["AppData", "Roaming", "Mozilla", "Firefox"])],
                registry: vec![path(&["Mozilla", "Firefox"])],
            },
            Application {
                installed: app("Contoso Accounting", "Contoso"),
                data: vec![],
                registry: vec![],
            },
        ];
        let read = from_document(&to_document(&saved)).unwrap();
        assert_eq!(read, saved);
        // A list made before registry keys were carried has none, and is still read.
        let earlier = br#"{"schema":1,"applications":[{"name":"Blender","version":"4.1","publisher":"Blender Foundation","data":[]}]}"#;
        let old = from_document(earlier).expect("a list without registry keys");
        assert!(old[0].registry.is_empty());

        let here = [app("MOZILLA FIREFOX", "Mozilla")];
        let missing = to_reinstall(&read, &here);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].installed.name, "Contoso Accounting");

        assert!(from_document(b"not json").is_none());
        assert!(from_document(br#"{"schema":2,"applications":[]}"#).is_none());
    }

    #[test]
    fn cache_folders_are_recognised_whatever_their_case() {
        for name in ["Cache", "Code Cache", "GPUCache", "cache2", "Crashpad"] {
            assert!(is_cache(name), "{name}");
        }
        for name in ["Caches of mine", "Profiles", "Cached Photos", "User Data"] {
            assert!(!is_cache(name), "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn this_pc_lists_named_applications_without_duplicates() {
        let found = installed();
        assert!(!found.is_empty());
        assert!(found.iter().all(|a| !a.name.trim().is_empty()));
        let unique: BTreeSet<_> = found.iter().collect();
        assert_eq!(unique.len(), found.len());
    }
}
