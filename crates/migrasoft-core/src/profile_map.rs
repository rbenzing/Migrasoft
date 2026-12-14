//! Explicit profile identity mapping contract. Does not create accounts or change ACLs.
use crate::system::Profile;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProfileChoice {
    pub source_sid: String,
    pub destination_sid: String,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MappedProfile {
    pub source_sid: String,
    pub source_path: String,
    pub destination_sid: String,
    pub destination_path: String,
}
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
/// Only canonical NT account SIDs (S-1-5-21-a-b-c-rid). Does not authenticate account ownership.
pub fn valid_account_sid(s: &str) -> bool {
    if s.len() > 52 {
        return false;
    }
    let Some(tail) = s.strip_prefix("S-1-5-21-") else {
        return false;
    };
    let parts: Vec<_> = tail.split('-').collect();
    parts.len() == 4
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 10
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
                && p.parse::<u32>().is_ok()
        })
        && parts[3].parse::<u32>().is_ok_and(|rid| rid >= 1000)
}
/// Only ordinary absolute drive paths. Reject UNC, device names, environment variables,
/// dot segments, ADS, drive roots and ambiguous trailing separators. Lexical only.
pub fn valid_profile_path(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 4
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || b[2] != b'\\'
        || path.encode_utf16().count() > 32767
    {
        return false;
    }
    path[3..].split('\\').all(crate::adapter::valid_component) && !path.contains('%')
}
fn index(profiles: &[Profile]) -> io::Result<BTreeMap<&str, &Profile>> {
    if profiles.len() > 10_000 {
        return Err(invalid("profile inventory limit"));
    }
    let mut result = BTreeMap::new();
    let mut paths = BTreeSet::new();
    for p in profiles {
        if !valid_account_sid(&p.sid)
            || !valid_profile_path(&p.path)
            || result.insert(p.sid.as_str(), p).is_some()
            || !paths.insert(
                p.path
                    .replace('/', "\\")
                    .trim_end_matches('\\')
                    .to_uppercase(),
            )
        {
            return Err(invalid("invalid or ambiguous profile inventory"));
        }
    }
    Ok(result)
}
/// An explicit one-to-one mapping of already registered profiles. No auto-match by name.
pub fn map_profiles(
    source: &[Profile],
    destination: &[Profile],
    choices: &[ProfileChoice],
) -> io::Result<Vec<MappedProfile>> {
    let s = index(source)?;
    let d = index(destination)?;
    if choices.is_empty() || choices.len() > 10_000 {
        return Err(invalid("explicit mapping required"));
    }
    let mut seen_source = BTreeSet::new();
    let mut seen_dest = BTreeSet::new();
    let mut out = Vec::new();
    for c in choices {
        if !seen_source.insert(&c.source_sid) || !seen_dest.insert(&c.destination_sid) {
            return Err(invalid("duplicate source or destination mapping"));
        }
        let a = s
            .get(c.source_sid.as_str())
            .ok_or_else(|| invalid("source profile not in inventory"))?;
        let b = d
            .get(c.destination_sid.as_str())
            .ok_or_else(|| invalid("destination profile not in inventory"))?;
        out.push(MappedProfile {
            source_sid: a.sid.clone(),
            source_path: a.path.clone(),
            destination_sid: b.sid.clone(),
            destination_path: b.path.clone(),
        });
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn profile(n: u32, rid: u32, path: &str) -> Profile {
        Profile {
            sid: format!("S-1-5-21-{n}-2-3-{rid}"),
            path: path.into(),
        }
    }
    fn choice(a: &Profile, b: &Profile) -> ProfileChoice {
        ProfileChoice {
            source_sid: a.sid.clone(),
            destination_sid: b.sid.clone(),
        }
    }
    #[test]
    fn rejects_unsafe_profile_paths() {
        for p in [
            r"C:\",
            r"C:\Users\..\Windows",
            r"\\server\share",
            r"\\?\C:\Users\A",
            r"C:\Users\NUL",
            r"C:\Users\A:stream",
            r"%SystemDrive%\Users\A",
            r"C:relative",
            r"C:\Users\A\",
        ] {
            assert!(!valid_profile_path(p), "{p}");
        }
        assert!(valid_profile_path(r"D:\Users\Alice"));
    }
    #[test]
    fn explicit_cross_machine_mapping() {
        let a = profile(1, 1001, r"C:\Users\Alice");
        let b = profile(2, 1002, r"D:\Users\Alice2");
        let result = map_profiles(
            std::slice::from_ref(&a),
            std::slice::from_ref(&b),
            &[choice(&a, &b)],
        )
        .unwrap();
        assert_eq!(result[0].destination_sid, b.sid);
        assert_eq!(result[0].destination_path, b.path);
    }
    #[test]
    fn rejects_implicit_and_unknown_mapping() {
        let a = profile(1, 1001, r"C:\Users\A");
        let b = profile(2, 1001, r"C:\Users\A");
        assert!(map_profiles(std::slice::from_ref(&a), std::slice::from_ref(&b), &[]).is_err());
        assert!(map_profiles(std::slice::from_ref(&a), &[b], &[choice(&a, &a)]).is_err());
    }
    #[test]
    fn rejects_many_to_one() {
        let a = profile(1, 1001, r"C:\Users\A");
        let b = profile(1, 1002, r"C:\Users\B");
        let c = profile(2, 1001, r"C:\Users\C");
        assert!(
            map_profiles(
                &[a.clone(), b.clone()],
                std::slice::from_ref(&c),
                &[choice(&a, &c), choice(&b, &c)]
            )
            .is_err()
        );
    }
    #[test]
    fn rejects_duplicate_paths_and_noncanonical_sid() {
        let a = profile(1, 1001, r"C:\Users\A");
        let b = profile(1, 1002, r"c:\users\a");
        assert!(index(&[a, b]).is_err());
        for s in [
            "S-1-5-18",
            "S-1-5-21-01-2-3-1001",
            "S-1-5-21-1-2-3-999",
            "S-1-5-21-4294967296-2-3-1001",
            "S-1-5-21-1-2-3-1001.bak",
        ] {
            assert!(!valid_account_sid(s));
        }
    }
}
