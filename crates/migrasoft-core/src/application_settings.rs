//! The settings that applications keep in the user's part of the registry.
//!
//! Many programs keep their options below `HKEY_CURRENT_USER\Software`, in a
//! key named after the program or its publisher: PuTTY's sessions, WinSCP's
//! sites, 7-Zip's options. This module finds such a key for an installed
//! application by the same name rules that find its data folder (see
//! [`crate::applications`]), saves the key with everything in it as a backup
//! document, and writes it back on the new PC.
//!
//! Some keys are never read into a backup and never written from one, whatever
//! a backup says: see [`NEVER`]. They are Windows' own, or they decide which
//! programs run. Everything a backup holds is checked before the first value is
//! written, because a backup can come from anywhere.
//!
//! Only the signed-in user's registry is read and written. Where a value
//! names the old profile's folder, it is made to name the new one: a list of
//! recent files in `C:\Users\Ann` is of no use to `C:\Users\ann.smith`. Any
//! other folder a value names is left as it is.

use crate::applications::Application;
use serde::{Deserialize, Serialize};
use std::io;

/// Name of the backup document that holds the settings.
pub const DOCUMENT: &str = "application-settings";

/// Keys directly below `Software` that are left alone. `Microsoft` and
/// `Policies` hold Windows' own settings, among them the programs that start
/// when the user signs in; `Classes` and `Clients` decide which program opens
/// what; `Wow6432Node` is a second copy of all of them; `ODBC` is Windows'
/// list of database connections, which no one application owns; and `Python`
/// is where Python's installers record which versions are installed and
/// where, which would be false on a PC that has none yet.
const NEVER: &[&str] = &[
    "microsoft",
    "classes",
    "policies",
    "clients",
    "wow6432node",
    "registeredapplications",
    "odbc",
    "python",
];
/// Keys nested deeper than this are not carried.
const MAX_DEPTH: usize = 32;
/// Windows' own limits on the names of keys and values, in characters.
const MAX_KEY_NAME: usize = 255;
const MAX_VALUE_NAME: usize = 16_383;
/// One application's key is carried only if everything in it is smaller than this.
#[cfg(windows)]
const MAX_APPLICATION: usize = 1024 * 1024;
/// All keys together: a backup document is held in memory, and in it every
/// byte of a value takes two characters.
const MAX_TOTAL: usize = 5 * 1024 * 1024;
/// What a key or a value takes in the document besides its name and bytes.
const OVERHEAD: usize = 48;
/// More applications' keys than this are not carried in one backup.
const MAX_APPLICATIONS: usize = 1024;

/// One value of a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Value {
    pub name: String,
    /// Windows' number for the kind of value: text, number, bytes.
    pub kind: u32,
    /// The value's bytes, as Windows stores them, in hexadecimal.
    pub data: String,
}

/// One key with its values. Its sub-keys are keys of their own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// Names below `Software`, such as `["SimonTatham", "PuTTY", "Sessions"]`.
    pub path: Vec<String>,
    pub values: Vec<Value>,
}

/// The settings as they are stored in a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub schema: u32,
    /// The profile of the user whose settings these are, as its folder on the
    /// old PC. They are put back where that profile is put back.
    pub profile: String,
    /// The applications' own keys. Every key in `keys` is one of these or lies
    /// below one.
    pub applications: Vec<Vec<String>>,
    pub keys: Vec<Key>,
}

/// The settings read for a backup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Captured {
    /// The backup document, or nothing if no key was read.
    pub document: Option<Vec<u8>>,
    /// Keys that were asked for and are not in the document, as paths below
    /// `Software`: they have gone, cannot be read, or no longer fit.
    pub left_out: Vec<String>,
}

/// What putting the settings back did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Carried {
    /// How many applications' keys the backup held.
    pub applications: usize,
    /// Values written.
    pub written: usize,
    /// Values left as they were because this PC already had them.
    pub kept: usize,
    /// Values that could not be written.
    pub failed: usize,
}

fn bad(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

/// The kinds of value that are carried: text, text with variables, bytes,
/// numbers and lists of text. The rest describe hardware or point elsewhere.
const KINDS: [u32; 7] = [0, 1, 2, 3, 4, 7, 11];

/// True if a value's name is one that is carried: within Windows' limit and
/// without a zero, which a name in the registry can hold and text cannot.
fn value_name_fits(name: &str) -> bool {
    name.chars().count() <= MAX_VALUE_NAME && !name.contains('\0')
}

/// True if `path`, as names below `Software`, is a key this module may read and write.
fn allowed(path: &[String]) -> bool {
    let name = |name: &String| {
        let length = name.chars().count();
        (1..=MAX_KEY_NAME).contains(&length)
            && !name.contains('\\')
            && !name.chars().any(char::is_control)
    };
    !path.is_empty()
        && path.len() <= MAX_DEPTH
        && path.iter().all(name)
        && !NEVER.contains(&path[0].to_lowercase().as_str())
}

// Writing a document is Windows code; the tests use it everywhere.
#[cfg(any(windows, test))]
fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let digit = |byte: u8| (byte as char).to_digit(16).map(|d| d as u8);
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

/// `text` with the folder `from` replaced by `to` wherever it is a whole path
/// or the start of one, whatever its case. Nothing if `text` does not name it.
/// `C:\Users\Ann` is found in `C:\Users\Ann\Documents` and not in
/// `C:\Users\Anna`.
#[cfg(any(windows, test))]
fn moved(text: &str, from: &str, to: &str) -> Option<String> {
    if from.is_empty() || from.eq_ignore_ascii_case(to) {
        return None;
    }
    // Lower case of the same length, so that places found in it are places in `text`.
    let (lowered, from_lowered) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    // What can follow a folder's name and cannot be part of a longer name. A
    // comma, a semicolon and an apostrophe can be: `C:\Users\Ann's files`.
    let ends_path = |c: char| matches!(c, '\\' | '/' | '"' | '|' | '\0');
    let (mut result, mut copied, mut search) = (String::new(), 0, 0);
    while let Some(found) = lowered[search..].find(&from_lowered) {
        let (start, end) = (search + found, search + found + from.len());
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(char::is_alphanumeric) && after.is_none_or(ends_path) {
            result.push_str(&text[copied..start]);
            result.push_str(to);
            copied = end;
        }
        search = end;
    }
    (copied > 0).then(|| {
        result.push_str(&text[copied..]);
        result
    })
}

/// The bytes of a text value, with the old profile's folder made the new one.
/// Nothing if the value is not text or does not name the folder.
#[cfg(any(windows, test))]
fn moved_value(kind: u32, bytes: &[u8], from: &str, to: &str) -> Option<Vec<u8>> {
    // Text, text with variables, and lists of text: all are UTF-16.
    if !matches!(kind, 1 | 2 | 7) || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let text = String::from_utf16(&units).ok()?;
    let text = moved(&text, from, to)?;
    Some(text.encode_utf16().flat_map(u16::to_le_bytes).collect())
}

/// Reads and checks the settings from a backup document: nothing in what it
/// returns names a key this module must not write, or holds more than a
/// backup made by this app could.
pub fn from_document(bytes: &[u8]) -> io::Result<Saved> {
    let saved: Saved = serde_json::from_slice(bytes)
        .map_err(|_| bad("the application settings in the backup cannot be read"))?;
    let refused = || bad("the application settings in the backup are not ones Migrasoft carries");
    if saved.schema != 1
        || saved.applications.len() > MAX_APPLICATIONS
        || !saved.applications.iter().all(|path| allowed(path))
    {
        return Err(refused());
    }
    // Counted as it is when a backup is made, so that a backup cannot hold more
    // keys or values than this app would have put into one.
    let mut size = 0;
    for key in &saved.keys {
        let below = saved
            .applications
            .iter()
            .any(|application| key.path.starts_with(application));
        if !allowed(&key.path) || !below {
            return Err(refused());
        }
        size += OVERHEAD + key.path.iter().map(String::len).sum::<usize>();
        for value in &key.values {
            if !value_name_fits(&value.name)
                || !KINDS.contains(&value.kind)
                || from_hex(&value.data).is_none()
            {
                return Err(refused());
            }
            size += OVERHEAD + value.name.len() + value.data.len() / 2;
        }
        if size > MAX_TOTAL {
            return Err(refused());
        }
    }
    Ok(saved)
}

/// The profile whose settings a backup document holds.
pub fn profile_of(document: &[u8]) -> io::Result<String> {
    Ok(from_document(document)?.profile)
}

#[cfg(windows)]
mod registry {
    use super::*;
    use crate::applications::{self, Candidate};
    use std::collections::BTreeSet;
    use winreg::{RegKey, RegValue, enums::*};

    fn kind_number(kind: &RegType) -> Option<u32> {
        Some(match kind {
            REG_NONE => 0,
            REG_SZ => 1,
            REG_EXPAND_SZ => 2,
            REG_BINARY => 3,
            REG_DWORD => 4,
            REG_MULTI_SZ => 7,
            REG_QWORD => 11,
            _ => return None,
        })
    }

    fn kind(number: u32) -> Option<RegType> {
        Some(match number {
            0 => REG_NONE,
            1 => REG_SZ,
            2 => REG_EXPAND_SZ,
            3 => REG_BINARY,
            4 => REG_DWORD,
            7 => REG_MULTI_SZ,
            11 => REG_QWORD,
            _ => return None,
        })
    }

    /// The signed-in user's `Software` key.
    pub fn software() -> io::Result<RegKey> {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Software", KEY_READ)
    }

    /// The same key, to write application settings into.
    pub fn software_to_write() -> io::Result<RegKey> {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Software", KEY_READ | KEY_WRITE)
    }

    /// The names of the keys in `key`, each once. Windows lists keys by their
    /// place in an order, so when another program adds or removes a key while
    /// the list is being read, a key can come up twice or not at all. The
    /// list is therefore read until two readings agree.
    fn names(key: &RegKey) -> BTreeSet<String> {
        let read = || key.enum_keys().flatten().collect::<BTreeSet<String>>();
        let mut names = read();
        for _ in 0..3 {
            let again = read();
            if again == names {
                break;
            }
            names = again;
        }
        names
    }

    /// The keys one and two levels below `software` that may be an
    /// application's own, in the form the name rules take.
    pub fn candidates(software: &RegKey) -> Vec<Candidate> {
        let mut found = Vec::new();
        for first in names(software) {
            let one = vec![first.clone()];
            if !allowed(&one) {
                continue;
            }
            let Ok(key) = software.open_subkey_with_flags(&first, KEY_READ) else {
                continue;
            };
            for second in names(&key) {
                let two = vec![first.clone(), second];
                if allowed(&two) {
                    found.push(Candidate {
                        path: with_area(&two),
                        has_files: true,
                    });
                }
            }
            // For a folder, holding files of its own is a sign that a folder
            // named after a publisher is one application's. A publisher's key
            // with a stray value in it is no such sign, so it never counts.
            found.push(Candidate {
                path: with_area(&one),
                has_files: false,
            });
        }
        found
    }

    /// The name rules were written for folders below `AppData`, whose paths
    /// start with the part of `AppData` they are in. `Software` stands in for it.
    fn with_area(path: &[String]) -> Vec<String> {
        std::iter::once("Software".to_owned())
            .chain(path.iter().cloned())
            .collect()
    }

    /// Adds the key at `path` and every key below it to `keys`. `room` is how
    /// many more bytes may be read; running out is an error, as is a key that
    /// cannot be opened, so that a key is carried with all its keys or not at
    /// all. A single value that cannot be read or is of a kind that is not
    /// carried is left out: the rest of the key is still worth having.
    fn read(
        software: &RegKey,
        path: &[String],
        room: &mut usize,
        keys: &mut Vec<Key>,
    ) -> io::Result<()> {
        if !allowed(path) {
            return Err(bad("a key that is not carried"));
        }
        let key = software.open_subkey_with_flags(path.join("\\"), KEY_READ)?;
        // The library that lists values gives each name 2,048 characters and
        // does not cope with a longer one. Windows allows 16,383.
        if key.query_info()?.max_value_name_len >= 2000 {
            return Err(bad("a value with a name too long to read"));
        }
        let mut spend = |bytes: usize| {
            *room = room
                .checked_sub(bytes)
                .ok_or_else(|| bad("more settings than a backup can carry"))?;
            Ok::<(), io::Error>(())
        };
        spend(OVERHEAD + path.iter().map(String::len).sum::<usize>())?;
        let mut values = Vec::new();
        for (name, value) in key.enum_values().flatten() {
            let Some(kind) = kind_number(&value.vtype).filter(|_| value_name_fits(&name)) else {
                continue;
            };
            spend(OVERHEAD + name.len() + value.bytes.len())?;
            values.push(Value {
                name,
                kind,
                data: to_hex(&value.bytes),
            });
        }
        values.sort_by(|a, b| a.name.cmp(&b.name));
        keys.push(Key {
            path: path.to_vec(),
            values,
        });
        // In order, and each once. A key that changes while it is read is
        // carried as it was found: its application is running.
        let inner: BTreeSet<String> = key.enum_keys().collect::<io::Result<_>>()?;
        for name in inner {
            let mut below = path.to_vec();
            below.push(name);
            read(software, &below, room, keys)?;
        }
        Ok(())
    }

    /// The keys in `keys` that lie in no other key of `keys`.
    fn outermost(keys: &[Vec<String>]) -> Vec<Vec<String>> {
        keys.iter()
            .filter(|key| {
                !keys
                    .iter()
                    .any(|outer| outer.len() < key.len() && key.starts_with(outer))
            })
            .cloned()
            .collect()
    }

    /// Fills in each application's keys below `software`: the keys the name
    /// rules give it that can be read and are small enough to carry, for as
    /// long as all the applications' keys together fit in a backup. What is
    /// listed for an application is what a backup of it will hold.
    pub fn find(software: &RegKey, applications: &mut [Application]) {
        let candidates = candidates(software);
        let mut room = MAX_TOTAL;
        // A key that two applications share is counted against the room once.
        let mut counted: Vec<Vec<String>> = Vec::new();
        for application in applications {
            // A key that is too large, or cannot be read, is not offered; a key
            // inside it that can be is still looked at on its own.
            let fitting: Vec<(Vec<String>, usize)> = candidates
                .iter()
                .filter(|candidate| applications::holds_data_of(&application.installed, candidate))
                .filter_map(|candidate| {
                    let key = candidate.path[1..].to_vec();
                    let mut left = MAX_APPLICATION;
                    read(software, &key, &mut left, &mut Vec::new()).ok()?;
                    Some((key, MAX_APPLICATION - left))
                })
                .collect();
            let all: Vec<Vec<String>> = fitting.iter().map(|(key, _)| key.clone()).collect();
            application.registry = outermost(&all)
                .into_iter()
                .filter(|key| {
                    if counted.contains(key) {
                        return true;
                    }
                    let size = fitting
                        .iter()
                        .find(|(fitted, _)| fitted == key)
                        .map_or(usize::MAX, |(_, size)| *size);
                    let fits = size <= room;
                    if fits {
                        room -= size;
                        counted.push(key.clone());
                    }
                    fits
                })
                .collect();
        }
    }

    /// The keys of `applications` below `software`, as a backup document, or
    /// nothing if they have none. With it, the keys that were asked for and
    /// are not in it: ones that have gone, cannot be read, or no longer fit
    /// since they were listed.
    pub fn capture(
        software: &RegKey,
        applications: &[Application],
        profile: &str,
    ) -> io::Result<Captured> {
        let mut chosen: Vec<Vec<String>> = applications
            .iter()
            .flat_map(|application| application.registry.iter().cloned())
            .filter(|path| allowed(path))
            .collect();
        chosen.sort();
        chosen.dedup();
        let mut captured = Captured::default();
        let (mut carried, mut keys, mut room) = (Vec::new(), Vec::new(), MAX_TOTAL);
        for path in outermost(&chosen).into_iter().take(MAX_APPLICATIONS) {
            // No more than one application's share, and no more than is left.
            let share = room.min(MAX_APPLICATION);
            let (mut read_keys, mut left) = (Vec::new(), share);
            match read(software, &path, &mut left, &mut read_keys) {
                Ok(()) => {
                    room -= share - left;
                    keys.append(&mut read_keys);
                    carried.push(path);
                }
                Err(_) => captured.left_out.push(path.join("\\")),
            }
        }
        if carried.is_empty() {
            return Ok(captured);
        }
        let saved = Saved {
            schema: 1,
            profile: profile.to_owned(),
            applications: carried,
            keys,
        };
        let document = serde_json::to_vec(&saved).map_err(io::Error::other)?;
        // What is written must be what the new PC will accept: better to find
        // out here than when the old PC is gone.
        from_document(&document)?;
        captured.document = Some(document);
        Ok(captured)
    }

    /// Writes the settings in `document` below `software`. A value this PC
    /// already has is replaced only if `replace` says so. `profile` is the
    /// folder the old profile is being put into, which the values that named
    /// the old one are made to name.
    pub fn carry(
        software: &RegKey,
        document: &[u8],
        replace: bool,
        profile: &str,
    ) -> io::Result<Carried> {
        // Everything is checked here, before the first key is made.
        let saved = from_document(document)?;
        let mut carried = Carried {
            applications: saved.applications.len(),
            ..Carried::default()
        };
        for key in &saved.keys {
            let Ok((made, _)) = software.create_subkey(key.path.join("\\")) else {
                // A key that holds nothing is still something that was not put back.
                carried.failed += key.values.len().max(1);
                continue;
            };
            for value in &key.values {
                // Kept unless it is known not to be there: a value that is
                // there and cannot be read is not replaced unasked.
                let absent = matches!(
                    made.get_raw_value(&value.name),
                    Err(error) if error.kind() == io::ErrorKind::NotFound
                );
                if !replace && !absent {
                    carried.kept += 1;
                    continue;
                }
                // Both were checked by `from_document`.
                let (Some(vtype), Some(bytes)) = (kind(value.kind), from_hex(&value.data)) else {
                    carried.failed += 1;
                    continue;
                };
                let bytes =
                    moved_value(value.kind, &bytes, &saved.profile, profile).unwrap_or(bytes);
                let written = made.set_raw_value(
                    &value.name,
                    &RegValue {
                        bytes: bytes.into(),
                        vtype,
                    },
                );
                match written {
                    Ok(()) => carried.written += 1,
                    Err(_) => carried.failed += 1,
                }
            }
        }
        Ok(carried)
    }
}

/// Fills in the keys that each application has in the signed-in user's registry.
#[cfg(windows)]
pub fn find(applications: &mut [Application]) {
    if let Ok(software) = registry::software() {
        registry::find(&software, applications);
    }
}

#[cfg(not(windows))]
pub fn find(_: &mut [Application]) {}

/// The registry settings of `applications`, read for the signed-in user whose
/// profile folder is `profile`, as a backup document, with the keys that could
/// not be read for it.
#[cfg(windows)]
pub fn capture(applications: &[Application], profile: &str) -> io::Result<Captured> {
    registry::capture(&registry::software()?, applications, profile)
}

#[cfg(not(windows))]
pub fn capture(_: &[Application], _: &str) -> io::Result<Captured> {
    Ok(Captured::default())
}

/// Puts the settings from a backup document into the signed-in user's
/// registry. A value this PC already has is replaced only if `replace` says
/// so. `profile` is the signed-in user's profile folder, which values that
/// named the old profile's folder are made to name.
#[cfg(windows)]
pub fn carry(document: &[u8], replace: bool, profile: &str) -> io::Result<Carried> {
    registry::carry(&registry::software_to_write()?, document, replace, profile)
}

#[cfg(not(windows))]
pub fn carry(document: &[u8], _: bool, _: &str) -> io::Result<Carried> {
    from_document(document)?;
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "application settings can only be put back on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    /// A value as its name, Windows' number for its kind, and its bytes in hexadecimal.
    type TestValue<'a> = (&'a str, u32, &'a str);

    fn document(applications: &[&[&str]], keys: &[(&[&str], &[TestValue])]) -> Vec<u8> {
        let saved = Saved {
            schema: 1,
            profile: r"C:\Users\Ann".into(),
            applications: applications.iter().map(|names| path(names)).collect(),
            keys: keys
                .iter()
                .map(|(names, values)| Key {
                    path: path(names),
                    values: values
                        .iter()
                        .map(|(name, kind, data)| Value {
                            name: (*name).into(),
                            kind: *kind,
                            data: (*data).into(),
                        })
                        .collect(),
                })
                .collect(),
        };
        serde_json::to_vec(&saved).unwrap()
    }

    #[test]
    fn windows_own_keys_and_malformed_names_are_never_allowed() {
        assert!(allowed(&path(&["SimonTatham", "PuTTY", "Sessions"])));
        assert!(allowed(&path(&["7-Zip"])));
        for refused in [
            &["Microsoft", "Windows", "CurrentVersion", "Run"][..],
            &["microsoft"],
            &["MICROSOFT", "Office"],
            &["Classes", ".txt"],
            &["Policies", "Anything"],
            &["Clients", "Mail"],
            &["Wow6432Node", "Vendor"],
            &["RegisteredApplications"],
            &["ODBC", "ODBC.INI"],
            &[],
            &[""],
            &["Vendor", ""],
            &["Vendor\\..\\Microsoft"],
            &["Vendor", "a\0b"],
        ] {
            assert!(!allowed(&path(refused)), "{refused:?}");
        }
        assert!(!allowed(&vec!["a".to_owned(); MAX_DEPTH + 1]));
        assert!(!allowed(&path(&[&"n".repeat(MAX_KEY_NAME + 1)])));
    }

    #[test]
    fn the_old_profiles_folder_becomes_the_new_one_and_nothing_else_does() {
        let (old, new) = (r"C:\Users\Ann", r"C:\Users\ann.smith");
        let to_new = |text: &str| moved(text, old, new);
        assert_eq!(to_new(r"C:\Users\Ann").as_deref(), Some(new));
        assert_eq!(
            to_new(r"c:\users\ANN\Documents\keys.ppk").as_deref(),
            Some(r"C:\Users\ann.smith\Documents\keys.ppk")
        );
        assert_eq!(
            to_new(r#""C:\Users\Ann\a.exe" --log="C:\Users\Ann"|C:\Users\Ann/x"#).as_deref(),
            Some(r#""C:\Users\ann.smith\a.exe" --log="C:\Users\ann.smith"|C:\Users\ann.smith/x"#)
        );
        // A folder whose name only begins the same way: these can all be in a name.
        for other in [
            r"C:\Users\Ann's files\x",
            r"C:\Users\Ann,old\x",
            r"C:\Users\Ann;x",
        ] {
            assert_eq!(to_new(other), None, "{other}");
        }
        // Text that is not all ASCII keeps every other character as it was.
        assert_eq!(
            to_new(r"Résumé de C:\Users\Ann\café").as_deref(),
            Some(r"Résumé de C:\Users\ann.smith\café")
        );
        // Another person's folder, however it begins; and a longer drive name.
        assert_eq!(to_new(r"C:\Users\Anna\Documents"), None);
        assert_eq!(to_new(r"C:\Users\Ann Marie\Documents"), None);
        assert_eq!(to_new(r"ABC:\Users\Ann"), None);
        assert_eq!(to_new(r"D:\Projects"), None);
        assert_eq!(to_new(""), None);
        // The same folder on both PCs, or a backup that names none: nothing to do.
        assert_eq!(moved(r"C:\Users\Ann\x", old, r"c:\users\ann"), None);
        assert_eq!(moved(r"C:\Users\Ann\x", "", new), None);

        let text =
            |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        // A list of text, as Windows stores one: each ended by a zero.
        let list = text("C:\\Users\\Ann\\a\0D:\\b\0C:\\Users\\Ann\0\0");
        assert_eq!(
            moved_value(7, &list, old, new),
            Some(text(
                "C:\\Users\\ann.smith\\a\0D:\\b\0C:\\Users\\ann.smith\0\0"
            ))
        );
        // Bytes and numbers are never taken for text, whatever they hold.
        assert_eq!(moved_value(3, &text(r"C:\Users\Ann"), old, new), None);
        assert_eq!(moved_value(4, &text("C:"), old, new), None);
        assert_eq!(moved_value(1, &[0x43], old, new), None, "half a character");
    }

    #[test]
    fn bytes_round_trip_through_hexadecimal() {
        let bytes: Vec<u8> = (0..=255).collect();
        assert_eq!(from_hex(&to_hex(&bytes)).unwrap(), bytes);
        assert_eq!(to_hex(&[0, 0x0f, 0xa0]), "000fa0");
        assert_eq!(from_hex(""), Some(Vec::new()));
        assert_eq!(from_hex("0"), None);
        assert_eq!(from_hex("zz"), None);
    }

    #[test]
    fn a_document_is_read_back_and_a_forged_one_is_refused_whole() {
        let good = document(
            &[&["Vendor", "Product"]],
            &[
                (&["Vendor", "Product"], &[("Theme", 1, "640061")]),
                (&["Vendor", "Product", "Recent"], &[]),
            ],
        );
        let saved = from_document(&good).unwrap();
        assert_eq!(saved.keys.len(), 2);
        assert_eq!(profile_of(&good).unwrap(), r"C:\Users\Ann");

        let run = &["Microsoft", "Windows", "CurrentVersion", "Run"][..];
        for (why, forged) in [
            (
                "a key that starts programs",
                document(&[run], &[(run, &[("evil", 1, "00")])]),
            ),
            (
                "a key outside the applications' own",
                document(&[&["Vendor"]], &[(&["Other"], &[])]),
            ),
            (
                "a key that climbs out of its application's",
                document(&[&["Vendor"]], &[(run, &[])]),
            ),
            (
                "a kind of value that is not carried",
                document(&[&["Vendor"]], &[(&["Vendor"], &[("link", 6, "00")])]),
            ),
            (
                "bytes that are not hexadecimal",
                document(&[&["Vendor"]], &[(&["Vendor"], &[("v", 3, "xyz")])]),
            ),
            (
                "a value whose name holds a zero",
                document(&[&["Vendor"]], &[(&["Vendor"], &[("a\0b", 1, "00")])]),
            ),
            (
                "more than a backup made here could hold",
                document(
                    &[&["Vendor"]],
                    &[(&["Vendor"], &[("v", 3, &"00".repeat(MAX_TOTAL + 1))])],
                ),
            ),
        ] {
            assert!(from_document(&forged).is_err(), "{why}");
        }
        // Keys and values that hold nothing still take room, as they do when a backup is made.
        let empty_keys: Vec<Vec<String>> = (0..MAX_TOTAL / OVERHEAD + 1)
            .map(|n| vec!["Vendor".to_owned(), n.to_string()])
            .collect();
        let many = Saved {
            schema: 1,
            profile: String::new(),
            applications: vec![path(&["Vendor"])],
            keys: empty_keys
                .into_iter()
                .map(|path| Key {
                    path,
                    values: Vec::new(),
                })
                .collect(),
        };
        assert!(from_document(&serde_json::to_vec(&many).unwrap()).is_err());
        let crowd = Saved {
            applications: (0..=MAX_APPLICATIONS)
                .map(|n| vec![format!("Vendor{n}")])
                .collect(),
            keys: Vec::new(),
            ..many
        };
        assert!(from_document(&serde_json::to_vec(&crowd).unwrap()).is_err());
        assert!(from_document(b"not json").is_err());
        let other_schema = String::from_utf8(good)
            .unwrap()
            .replace("\"schema\":1", "\"schema\":2");
        assert!(from_document(other_schema.as_bytes()).is_err());
    }

    #[cfg(windows)]
    mod on_windows {
        use super::super::registry::{candidates, capture, carry, find, software};
        use super::*;
        use crate::applications::Installed;
        use winreg::{RegKey, RegValue, enums::*};

        /// A key of this test's own in the user's registry, standing in for
        /// `Software`. Removed afterwards.
        struct Scratch {
            name: String,
            key: RegKey,
        }
        impl Scratch {
            fn new(test: &str) -> Self {
                let name = format!(r"Software\Migrasoft test {test} {}", std::process::id());
                let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                    .create_subkey(&name)
                    .unwrap();
                Self { name, key }
            }
            fn set(&self, key: &str, name: &str, vtype: RegType, bytes: &[u8]) {
                let (key, _) = self.key.create_subkey(key).unwrap();
                key.set_raw_value(
                    name,
                    &RegValue {
                        bytes: bytes.to_vec().into(),
                        vtype,
                    },
                )
                .unwrap();
            }
            fn get(&self, key: &str, name: &str) -> Option<(RegType, Vec<u8>)> {
                let value = self.key.open_subkey(key).ok()?.get_raw_value(name).ok()?;
                Some((value.vtype, value.bytes.into_owned()))
            }
        }
        impl Drop for Scratch {
            fn drop(&mut self) {
                let removed = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.name);
                // A key left behind is litter in the user's registry, so the
                // test fails for it, unless it is failing already.
                if !std::thread::panicking() {
                    removed.expect("the test's own key could not be removed");
                }
            }
        }

        fn application(name: &str, publisher: &str) -> Application {
            Application {
                installed: Installed {
                    name: name.into(),
                    version: "1.0".into(),
                    publisher: publisher.into(),
                },
                data: Vec::new(),
                registry: Vec::new(),
            }
        }

        fn text(text: &str) -> Vec<u8> {
            text.encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes)
                .collect()
        }

        #[test]
        fn an_applications_key_is_found_carried_and_put_back_as_it_was() {
            let old_pc = Scratch::new("old");
            // PuTTY's key is named after its publisher in full, then the product.
            old_pc.set(
                r"SimonTatham\PuTTY\Sessions\work",
                "HostName",
                REG_SZ,
                &text("example.org"),
            );
            old_pc.set(
                r"SimonTatham\PuTTY\Sessions\work",
                "PortNumber",
                REG_DWORD,
                &22u32.to_le_bytes(),
            );
            old_pc.set(r"SimonTatham\PuTTY", "Empty", REG_BINARY, &[]);
            old_pc.set(
                r"SimonTatham\PuTTY",
                "LogFile",
                REG_SZ,
                &text(r"C:\Users\Ann\putty.log"),
            );
            old_pc.set(r"SimonTatham\PuTTY", "Paths", REG_MULTI_SZ, &text("a\0b\0"));
            // 7-Zip's is named after the product alone.
            old_pc.set(r"7-Zip\FM", "ShowDots", REG_DWORD, &1u32.to_le_bytes());
            // Another program's key, and Windows' own, which stay behind.
            old_pc.set(r"Other Vendor\Other", "Secret", REG_SZ, &text("x"));
            old_pc.set(
                r"Microsoft\Windows\CurrentVersion\Run",
                "Start",
                REG_SZ,
                &text("x"),
            );

            let mut applications = [
                application("PuTTY release 0.81 (64-bit)", "Simon Tatham"),
                application("7-Zip 24.08 (x64)", "Igor Pavlov"),
                application("Nothing In The Registry", "Nobody"),
            ];
            find(&old_pc.key, &mut applications);
            assert_eq!(applications[0].registry, [path(&["SimonTatham", "PuTTY"])]);
            assert_eq!(applications[1].registry, [path(&["7-Zip"])]);
            assert!(applications[2].registry.is_empty());

            let captured = capture(&old_pc.key, &applications, r"C:\Users\Ann").unwrap();
            assert!(captured.left_out.is_empty());
            let document = captured.document.expect("two applications have keys");
            let saved = from_document(&document).unwrap();
            assert_eq!(saved.applications.len(), 2);
            let carried_keys: Vec<String> = saved.keys.iter().map(|k| k.path.join("\\")).collect();
            assert_eq!(
                carried_keys,
                [
                    "7-Zip",
                    r"7-Zip\FM",
                    r"SimonTatham\PuTTY",
                    r"SimonTatham\PuTTY\Sessions",
                    r"SimonTatham\PuTTY\Sessions\work",
                ]
            );

            // The new PC already has one of PuTTY's values, set by its installer.
            let new_pc = Scratch::new("new");
            new_pc.set(
                r"SimonTatham\PuTTY\Sessions\work",
                "PortNumber",
                REG_DWORD,
                &2222u32.to_le_bytes(),
            );

            // Ann is ann.smith on the new PC.
            let mine = r"C:\Users\ann.smith";
            let kept = carry(&new_pc.key, &document, false, mine).unwrap();
            assert_eq!(
                kept,
                Carried {
                    applications: 2,
                    written: 5,
                    kept: 1,
                    failed: 0
                }
            );
            assert_eq!(
                new_pc.get(r"SimonTatham\PuTTY", "LogFile"),
                Some((REG_SZ, text(r"C:\Users\ann.smith\putty.log"))),
                "a value that named the old profile's folder names the new one"
            );
            let work = r"SimonTatham\PuTTY\Sessions\work";
            assert_eq!(
                new_pc.get(work, "HostName"),
                Some((REG_SZ, text("example.org")))
            );
            assert_eq!(
                new_pc.get(work, "PortNumber"),
                Some((REG_DWORD, 2222u32.to_le_bytes().to_vec())),
                "what this PC had is kept"
            );
            assert_eq!(
                new_pc.get(r"SimonTatham\PuTTY", "Empty"),
                Some((REG_BINARY, Vec::new()))
            );
            assert_eq!(
                new_pc.get(r"SimonTatham\PuTTY", "Paths"),
                Some((REG_MULTI_SZ, text("a\0b\0")))
            );
            assert_eq!(
                new_pc.get(r"7-Zip\FM", "ShowDots"),
                Some((REG_DWORD, 1u32.to_le_bytes().to_vec()))
            );
            assert!(new_pc.key.open_subkey("Other Vendor").is_err());
            assert!(new_pc.key.open_subkey("Microsoft").is_err());

            let replaced = carry(&new_pc.key, &document, true, mine).unwrap();
            assert_eq!(
                (replaced.written, replaced.kept, replaced.failed),
                (6, 0, 0)
            );
            assert_eq!(
                new_pc.get(work, "PortNumber"),
                Some((REG_DWORD, 22u32.to_le_bytes().to_vec()))
            );
        }

        #[test]
        fn a_forged_document_writes_nothing_at_all() {
            let new_pc = Scratch::new("forged");
            let run = &["Microsoft", "Windows", "CurrentVersion", "Run"][..];
            // One honest key first, then one that would start a program.
            let forged = document(
                &[&["Vendor"], run],
                &[
                    (&["Vendor"], &[("Theme", 1, "640000")]),
                    (run, &[("evil", 1, "6500")]),
                ],
            );
            assert!(carry(&new_pc.key, &forged, true, "").is_err());
            assert!(
                new_pc.key.open_subkey("Vendor").is_err(),
                "the honest key is not written either"
            );
            assert!(new_pc.key.open_subkey("Microsoft").is_err());
        }

        #[test]
        fn a_key_too_large_to_carry_is_not_offered_and_a_smaller_one_inside_it_is() {
            let old_pc = Scratch::new("large");
            let blob = vec![7u8; MAX_APPLICATION + 1];
            old_pc.set("BigApp", "Blob", REG_BINARY, &blob);
            old_pc.set("SmallApp", "Option", REG_DWORD, &1u32.to_le_bytes());
            // A publisher's key that is too large as a whole, with one product's small key in it.
            old_pc.set(r"Contoso\Other", "Blob", REG_BINARY, &blob);
            old_pc.set(r"Contoso\Ledger", "Theme", REG_DWORD, &1u32.to_le_bytes());
            let mut applications = [
                application("BigApp", "Big"),
                application("SmallApp", "Small"),
                application("Contoso Ledger", "Contoso"),
            ];
            find(&old_pc.key, &mut applications);
            assert!(applications[0].registry.is_empty());
            assert_eq!(applications[1].registry, [path(&["SmallApp"])]);
            assert_eq!(applications[2].registry, [path(&["Contoso", "Ledger"])]);

            // Asked for all the same, as a changed request might: the backup is
            // made without it, and says which key it is without.
            applications[0].registry = vec![path(&["BigApp"]), path(&["Gone"])];
            let captured = capture(&old_pc.key, &applications, "").unwrap();
            assert_eq!(captured.left_out, ["BigApp", "Gone"]);
            let saved = from_document(&captured.document.unwrap()).unwrap();
            assert_eq!(
                saved.applications,
                [path(&["Contoso", "Ledger"]), path(&["SmallApp"])]
            );
        }

        #[test]
        fn what_is_offered_for_all_the_applications_together_fits_in_a_backup() {
            let old_pc = Scratch::new("total");
            // Each is small enough alone; all eight together are more than a backup holds.
            let mut applications: Vec<Application> = (0..8)
                .map(|n| {
                    let name = format!("Part{n}");
                    old_pc.set(
                        &name,
                        "Blob",
                        REG_BINARY,
                        &vec![7u8; MAX_APPLICATION - 4096],
                    );
                    application(&name, "Nobody")
                })
                .collect();
            find(&old_pc.key, &mut applications);
            let offered = applications
                .iter()
                .filter(|a| !a.registry.is_empty())
                .count();
            assert!((1..8).contains(&offered), "{offered} were offered");
            // So choosing every application never stops a backup from being made.
            let captured = capture(&old_pc.key, &applications, "").unwrap();
            assert!(captured.left_out.is_empty());
            let document = captured.document.unwrap();
            assert!(document.len() <= crate::backup::MAX_DOCUMENT);
            assert_eq!(
                from_document(&document).unwrap().applications.len(),
                offered
            );
        }

        #[test]
        fn a_value_of_a_kind_that_is_not_carried_is_left_out_and_the_rest_is_kept() {
            let old_pc = Scratch::new("kinds");
            old_pc.set("OddApp", "Theme", REG_SZ, &text("dark"));
            // A description of hardware, which says nothing to another PC.
            old_pc.set("OddApp", "Hardware", REG_RESOURCE_LIST, &[0; 16]);
            let mut applications = [application("OddApp", "Nobody")];
            find(&old_pc.key, &mut applications);
            assert_eq!(applications[0].registry, [path(&["OddApp"])]);
            let captured = capture(&old_pc.key, &applications, "").unwrap();
            let saved = from_document(&captured.document.unwrap()).unwrap();
            let names: Vec<&str> = saved.keys[0]
                .values
                .iter()
                .map(|v| v.name.as_str())
                .collect();
            assert_eq!(names, ["Theme"]);
        }

        #[test]
        fn a_publishers_key_is_not_one_applications_because_it_holds_a_value() {
            let old_pc = Scratch::new("publisher");
            // Logitech's key holds a stray value and two products' keys.
            old_pc.set("Logitech", "InstallId", REG_SZ, &text("x"));
            old_pc.set(r"Logitech\Options", "Speed", REG_DWORD, &3u32.to_le_bytes());
            old_pc.set(r"Logitech\Camera", "Zoom", REG_DWORD, &1u32.to_le_bytes());
            // Python's key records what is installed and where: never carried.
            old_pc.set(
                r"Python\PythonCore\3.12\InstallPath",
                "",
                REG_SZ,
                &text(r"C:\Python312"),
            );
            let mut applications = [
                application("Logitech Options", "Logitech"),
                application("Python 3.12.1 (64-bit)", "Python Software Foundation"),
            ];
            find(&old_pc.key, &mut applications);
            assert_eq!(applications[0].registry, [path(&["Logitech", "Options"])]);
            assert!(applications[1].registry.is_empty());
        }

        #[test]
        fn a_key_that_cannot_be_made_counts_as_not_put_back() {
            let new_pc = Scratch::new("failed");
            // A key that lasts cannot be made inside one that is gone at the next
            // sign-out, which is what the vendor's key is made here.
            new_pc
                .key
                .create_subkey_with_options_flags("Vendor", REG_OPTION_VOLATILE, KEY_ALL_ACCESS)
                .unwrap();
            let document = document(
                &[&["Vendor"]],
                &[
                    (&["Vendor"], &[("Theme", 1, "6400")]),
                    (&["Vendor", "Empty"], &[]),
                    (&["Vendor", "Recent"], &[("a", 1, "6400"), ("b", 1, "6400")]),
                ],
            );
            let carried = carry(&new_pc.key, &document, true, "").unwrap();
            // The value in the key that is there; one key with nothing in it; two values.
            assert_eq!((carried.written, carried.kept, carried.failed), (1, 0, 3));
        }

        #[test]
        fn applications_without_keys_make_no_document() {
            let old_pc = Scratch::new("none");
            let applications = [application("Nothing", "Nobody")];
            assert_eq!(
                capture(&old_pc.key, &applications, "").unwrap(),
                Captured::default()
            );
            // A key Windows owns is ignored even when a request names it.
            let mut asked = application("Windows", "Microsoft");
            asked.registry = vec![path(&["Microsoft", "Windows"])];
            assert_eq!(
                capture(&old_pc.key, &[asked], "").unwrap(),
                Captured::default()
            );
        }

        /// The functions the app calls, on the user's real `Software` key: a key
        /// of this test's own is found, carried, removed and put back.
        #[test]
        fn a_key_goes_through_the_real_registry_and_comes_back() {
            struct Own(String);
            impl Drop for Own {
                fn drop(&mut self) {
                    let removed = RegKey::predef(HKEY_CURRENT_USER)
                        .delete_subkey_all(format!(r"Software\{}", self.0));
                    if !std::thread::panicking() {
                        removed.expect("the test's own key could not be removed");
                    }
                }
            }
            let own = Own(format!("MigrasoftTestVendor{}", std::process::id()));
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(format!(r"Software\{}\Options", own.0))
                .unwrap();
            key.set_value("Theme", &"dark").unwrap();
            key.set_value("Recent", &r"C:\Users\Ann\notes.txt").unwrap();

            let mut applications = [application(&own.0, "Nobody")];
            crate::application_settings::find(&mut applications);
            assert_eq!(applications[0].registry, [path(&[&own.0])]);
            let document = crate::application_settings::capture(&applications, r"C:\Users\Ann")
                .unwrap()
                .document
                .expect("the application has a key");

            RegKey::predef(HKEY_CURRENT_USER)
                .delete_subkey_all(format!(r"Software\{}", own.0))
                .unwrap();
            let carried =
                crate::application_settings::carry(&document, false, r"C:\Users\ann.smith")
                    .unwrap();
            assert_eq!(
                (carried.applications, carried.written, carried.failed),
                (1, 2, 0)
            );
            let back = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(format!(r"Software\{}\Options", own.0))
                .unwrap();
            assert_eq!(back.get_value::<String, _>("Theme").unwrap(), "dark");
            assert_eq!(
                back.get_value::<String, _>("Recent").unwrap(),
                r"C:\Users\ann.smith\notes.txt"
            );
        }

        /// The applications installed on this PC, with the keys found for them.
        fn this_pcs_applications(software: &RegKey) -> Vec<Application> {
            let mut applications: Vec<Application> = crate::applications::installed()
                .into_iter()
                .map(|installed| Application {
                    installed,
                    data: Vec::new(),
                    registry: Vec::new(),
                })
                .collect();
            find(software, &mut applications);
            applications
        }

        /// Reads this PC's registry; writes nothing.
        #[test]
        fn this_pcs_applications_and_their_keys_are_read() {
            let software = software().unwrap();
            for candidate in candidates(&software) {
                assert!(allowed(&candidate.path[1..]), "{:?}", candidate.path);
            }
            for application in this_pcs_applications(&software) {
                let mut once = application.registry.clone();
                once.sort();
                once.dedup();
                assert_eq!(once.len(), application.registry.len(), "a key twice");
                for key in &application.registry {
                    assert!(allowed(key), "{key:?}");
                    println!("{} -> {}", application.installed.name, key.join("\\"));
                }
            }
        }

        /// What real applications keep in their keys, rather than what a test
        /// thought to put there: this PC's own keys are read, written into a
        /// key of the test's own, and read from there again. Nothing of this
        /// PC's is changed.
        #[test]
        fn this_pcs_own_keys_are_the_same_after_being_carried_into_a_key_of_the_tests() {
            let software = software().unwrap();
            let applications = this_pcs_applications(&software);
            // A folder no value names, so that nothing is moved to it.
            let profile = r"C:\Users\Nobody of that name";
            let Some(document) = capture(&software, &applications, profile).unwrap().document
            else {
                return; // No application here keeps anything in the registry.
            };
            let read = from_document(&document).unwrap();
            let values: usize = read.keys.iter().map(|key| key.values.len()).sum();

            let new_pc = Scratch::new("this pc");
            let carried = carry(&new_pc.key, &document, false, profile).unwrap();
            assert_eq!(
                (carried.written, carried.kept, carried.failed),
                (values, 0, 0)
            );
            let again = capture(&new_pc.key, &applications, profile)
                .unwrap()
                .document
                .expect("the keys are there now");
            let again = from_document(&again).unwrap();
            assert_eq!(again.keys.len(), read.keys.len());
            for (after, before) in again.keys.iter().zip(&read.keys) {
                assert_eq!(after, before, "{}", before.path.join("\\"));
            }
            println!("{} keys, {values} values", read.keys.len());
        }
    }
}
