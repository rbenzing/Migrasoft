//! Strict read-only subset of self-relative Windows security descriptors.
//! No OS writes and no claim of effective access or verified account ownership.
use crate::profile_map::{ProfileChoice, valid_account_sid};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};
pub(crate) const MAX_DESCRIPTOR: usize = 65536;
pub(crate) const SNAPSHOT_NAME: &str = "migrasoft-permissions-v1.json";
pub(crate) const MAX_SNAPSHOT: usize = 160000;
fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or unsupported security descriptor or SID mapping",
    )
}
fn word(b: &[u8], at: usize) -> io::Result<u16> {
    Ok(u16::from_le_bytes(
        b.get(at..at + 2)
            .ok_or_else(bad)?
            .try_into()
            .map_err(|_| bad())?,
    ))
}
fn dword(b: &[u8], at: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(at..at + 4)
            .ok_or_else(bad)?
            .try_into()
            .map_err(|_| bad())?,
    ))
}
fn sid(b: &[u8]) -> io::Result<(String, usize)> {
    if b.len() < 8 || b[0] != 1 || b[1] > 15 {
        return Err(bad());
    }
    let size = 8 + usize::from(b[1]) * 4;
    if b.len() < size {
        return Err(bad());
    }
    let authority = b[2..8].iter().fold(0u64, |n, &x| (n << 8) | u64::from(x));
    let authority = if authority > u32::MAX as u64 {
        format!("0x{authority:012x}")
    } else {
        authority.to_string()
    };
    let mut text = format!("S-1-{authority}");
    for at in (8..size).step_by(4) {
        text.push_str(&format!("-{}", dword(b, at)?));
    }
    Ok((text, size))
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ace {
    pub kind: &'static str,
    pub flags: u8,
    pub mask: String,
    pub trustee: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Descriptor {
    pub owner: String,
    pub group: String,
    pub control: String,
    pub protected: bool,
    pub entries: Vec<Ace>,
}
fn offset(b: &[u8], at: usize) -> io::Result<usize> {
    let o = dword(b, at)? as usize;
    if o < 20 || !o.is_multiple_of(4) || o >= b.len() {
        return Err(bad());
    }
    Ok(o)
}
/// Basic access-allowed/denied ACEs only. Null/absent DACL, SACL, unsupported
/// control bits, object/callback ACEs and malformed layouts fail closed.
/// Unused ACL capacity is permitted by the Win32 ACL layout, never interpreted.
pub fn parse_descriptor(b: &[u8]) -> io::Result<Descriptor> {
    if b.len() < 20 || b.len() > MAX_DESCRIPTOR || b[0] != 1 || b[1] != 0 {
        return Err(bad());
    }
    let control = word(b, 2)?;
    if control & 0x8004 != 0x8004 || control & !0x950f != 0 || dword(b, 12)? != 0 {
        return Err(bad());
    }
    let o = offset(b, 4)?;
    let g = offset(b, 8)?;
    let a = offset(b, 16)?;
    let (owner, os) = sid(&b[o..])?;
    let (group, gs) = sid(&b[g..])?;
    let acl = b.get(a..).ok_or_else(bad)?;
    if acl.len() < 8 || !matches!(acl[0], 2 | 4) || acl[1] != 0 || word(acl, 6)? != 0 {
        return Err(bad());
    }
    let size = usize::from(word(acl, 2)?);
    let count = usize::from(word(acl, 4)?);
    if size < 8 || size % 4 != 0 || size > acl.len() || count > 1024 {
        return Err(bad());
    }
    let overlap = |x: usize, xn: usize, y: usize, yn: usize| x < y + yn && y < x + xn;
    if overlap(o, os, a, size)
        || overlap(g, gs, a, size)
        || (overlap(o, os, g, gs) && !(o == g && os == gs))
    {
        return Err(bad());
    }
    let acl = &acl[..size];
    let mut pos = 8;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let ace = acl.get(pos..).ok_or_else(bad)?;
        if ace.len() < 8 {
            return Err(bad());
        }
        let kind = match ace[0] {
            0 => "allow",
            1 => "deny",
            _ => return Err(bad()),
        };
        let flags = ace[1];
        if flags & !0x1f != 0 {
            return Err(bad());
        }
        let n = usize::from(word(ace, 2)?);
        if n < 16 || n % 4 != 0 || n > ace.len() {
            return Err(bad());
        }
        let (trustee, sn) = sid(&ace[8..n])?;
        if sn + 8 != n {
            return Err(bad());
        }
        entries.push(Ace {
            kind,
            flags,
            mask: format!("0x{:08x}", dword(ace, 4)?),
            trustee,
        });
        pos += n;
    }
    Ok(Descriptor {
        owner,
        group,
        control: format!("0x{control:04x}"),
        protected: control & 0x1000 != 0,
        entries,
    })
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub version: u32,
    pub source_path: String,
    pub directory: bool,
    pub descriptor_hex: String,
}
pub(crate) fn decode_descriptor(s: &str) -> io::Result<Descriptor> {
    if s.len() > MAX_DESCRIPTOR * 2
        || !s.len().is_multiple_of(2)
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(bad());
    }
    parse_descriptor(&hex::decode(s).map_err(|_| bad())?)
}
impl Snapshot {
    pub fn validate(&self) -> io::Result<Descriptor> {
        if self.version != 1 || !crate::profile_map::valid_profile_path(&self.source_path) {
            return Err(bad());
        }
        decode_descriptor(&self.descriptor_hex)
    }
}
#[cfg(windows)]
pub fn capture(path: &Path) -> io::Result<Snapshot> {
    let source_path = path.to_str().ok_or_else(bad)?;
    if !crate::profile_map::valid_profile_path(source_path)
        || !migrasoft_winfs::local_drive(source_path)
    {
        return Err(bad());
    }
    crate::repository::check_ancestors(path)?;
    let file = migrasoft_winfs::open_metadata(path, true)?;
    let before = migrasoft_winfs::security_descriptor(&file)?;
    let directory = file.metadata()?.is_dir();
    let other = migrasoft_winfs::open_metadata(path, true)?;
    let (a, _) = migrasoft_winfs::inspect(&file)?;
    let (b, _) = migrasoft_winfs::inspect(&other)?;
    if a != b || before != migrasoft_winfs::security_descriptor(&other)? {
        return Err(io::Error::other(
            "entry or permissions changed during inspection",
        ));
    }
    let snapshot = Snapshot {
        version: 1,
        source_path: source_path.into(),
        directory,
        descriptor_hex: hex::encode(before),
    };
    snapshot.validate()?;
    Ok(snapshot)
}
#[cfg(not(windows))]
pub fn capture(_path: &Path) -> io::Result<Snapshot> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows required",
    ))
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Identity {
    pub source: String,
    pub destination: Option<String>,
    pub status: &'static str,
}
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub source_path: String,
    pub directory: bool,
    pub descriptor: Descriptor,
    pub identities: Vec<Identity>,
    pub unresolved: usize,
    pub warnings: Vec<&'static str>,
    pub translated: Option<Descriptor>,
    pub translated_hex: Option<String>,
}
// Conservative list of fixed, non-machine account SIDs. This does not establish
// equivalent group membership, and no principal is silently substituted.
fn fixed(s: &str) -> bool {
    matches!(
        s,
        "S-1-1-0"
            | "S-1-3-0"
            | "S-1-3-1"
            | "S-1-3-4"
            | "S-1-5-11"
            | "S-1-5-18"
            | "S-1-5-19"
            | "S-1-5-20"
            | "S-1-5-32-544"
            | "S-1-5-32-545"
            | "S-1-5-32-546"
    )
}
pub fn preview(snapshot: &Snapshot, choices: &[ProfileChoice]) -> io::Result<Preview> {
    let descriptor = snapshot.validate()?;
    preview_descriptor(
        snapshot.source_path.clone(),
        snapshot.directory,
        descriptor,
        choices,
    )
}
pub(crate) fn preview_descriptor(
    source_path: String,
    directory: bool,
    descriptor: Descriptor,
    choices: &[ProfileChoice],
) -> io::Result<Preview> {
    let mut principals = BTreeSet::new();
    principals.insert(descriptor.owner.as_str());
    principals.insert(descriptor.group.as_str());
    principals.extend(descriptor.entries.iter().map(|a| a.trustee.as_str()));
    if choices.len() > 1024 {
        return Err(bad());
    }
    let mut map = BTreeMap::new();
    let mut targets = BTreeSet::new();
    for c in choices {
        if !valid_account_sid(&c.source_sid)
            || !valid_account_sid(&c.destination_sid)
            || !principals.contains(c.source_sid.as_str())
            || map
                .insert(c.source_sid.as_str(), c.destination_sid.as_str())
                .is_some()
            || !targets.insert(c.destination_sid.as_str())
        {
            return Err(bad());
        }
    }
    let identities: Vec<_> = principals
        .into_iter()
        .map(|s| {
            let (dest, status) = if let Some(&d) = map.get(s) {
                (Some(d.to_owned()), "explicit_unverified_mapping")
            } else if fixed(s) {
                (Some(s.to_owned()), "fixed_sid_review_required")
            } else {
                (None, "unresolved")
            };
            Identity {
                source: s.into(),
                destination: dest,
                status,
            }
        })
        .collect();
    let unresolved = identities
        .iter()
        .filter(|i| i.destination.is_none())
        .count();
    let mut warnings = vec![
        "Preview only. Destination identity, group membership, inherited access, privileges and effective permissions are not verified.",
        "SACL, integrity labels and advanced ACE types are not included. No ACL write is available.",
    ];
    if descriptor.entries.is_empty() {
        warnings.push("Empty DACL: do not apply; would deny ordinary access.");
    }
    if descriptor.entries.iter().any(|a| a.flags & 0x10 != 0) {
        warnings.push("Inherited entries require destination parent and inheritance analysis.");
    }
    let (translated, translated_hex) = if unresolved == 0 {
        let bytes = translated_descriptor(&descriptor, &identities)?;
        let checked = parse_descriptor(&bytes)?;
        (Some(checked), Some(hex::encode(bytes)))
    } else {
        (None, None)
    };
    Ok(Preview {
        source_path,
        directory,
        descriptor,
        identities,
        unresolved,
        warnings,
        translated,
        translated_hex,
    })
}
/// Serialize only the validated basic SID subset; use no source offsets or slack.
fn encode_sid(text: &str) -> io::Result<Vec<u8>> {
    if !fixed(text) && !valid_account_sid(text) {
        return Err(bad());
    }
    let mut parts = text.strip_prefix("S-1-").ok_or_else(bad)?.split('-');
    let authority = parts
        .next()
        .ok_or_else(bad)?
        .parse::<u64>()
        .map_err(|_| bad())?;
    if authority > 0xffff_ffff_ffff {
        return Err(bad());
    }
    let sub: Vec<u32> = parts
        .map(|p| p.parse::<u32>().map_err(|_| bad()))
        .collect::<io::Result<_>>()?;
    if sub.len() > 15 {
        return Err(bad());
    }
    let mut out = vec![1, sub.len() as u8];
    out.extend(&authority.to_be_bytes()[2..]);
    for p in sub {
        out.extend(p.to_le_bytes());
    }
    Ok(out)
}
/// Construct a canonical self-relative owner/group/basic-DACL descriptor using
/// explicit SID mappings. Preserve ACE order, flags, mask and control bits.
/// This is a representation for review, NOT authorization to apply permissions.
fn translated_descriptor(source: &Descriptor, identities: &[Identity]) -> io::Result<Vec<u8>> {
    let mut map = BTreeMap::new();
    for i in identities {
        let destination = i.destination.as_deref().ok_or_else(bad)?;
        if map.insert(i.source.as_str(), destination).is_some() {
            return Err(bad());
        }
    }
    let mapped = |sid: &str| map.get(sid).copied().ok_or_else(bad).and_then(encode_sid);
    let owner = mapped(&source.owner)?;
    let group = mapped(&source.group)?;
    let mut acl = vec![2, 0, 0, 0, 0, 0, 0, 0];
    let count = u16::try_from(source.entries.len()).map_err(|_| bad())?;
    for a in &source.entries {
        let trustee = mapped(&a.trustee)?;
        let kind = match a.kind {
            "allow" => 0,
            "deny" => 1,
            _ => return Err(bad()),
        };
        let mask = u32::from_str_radix(a.mask.strip_prefix("0x").ok_or_else(bad)?, 16)
            .map_err(|_| bad())?;
        let size = u16::try_from(8 + trustee.len()).map_err(|_| bad())?;
        acl.extend([kind, a.flags]);
        acl.extend(size.to_le_bytes());
        acl.extend(mask.to_le_bytes());
        acl.extend(trustee);
    }
    let size = u16::try_from(acl.len()).map_err(|_| bad())?;
    acl[2..4].copy_from_slice(&size.to_le_bytes());
    acl[4..6].copy_from_slice(&count.to_le_bytes());
    let control = u16::from_str_radix(source.control.strip_prefix("0x").ok_or_else(bad)?, 16)
        .map_err(|_| bad())?;
    let mut out = vec![1, 0];
    out.extend(control.to_le_bytes());
    out.extend(20u32.to_le_bytes());
    out.extend(((20 + owner.len()) as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(((20 + owner.len() + group.len()) as u32).to_le_bytes());
    out.extend(owner);
    out.extend(group);
    out.extend(acl);
    parse_descriptor(&out)?;
    Ok(out)
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    fn sid_bytes(parts: &[u32]) -> Vec<u8> {
        let mut b = vec![1, parts.len() as u8, 0, 0, 0, 0, 0, 5];
        for p in parts {
            b.extend(p.to_le_bytes());
        }
        b
    }
    pub(crate) fn fixture() -> Vec<u8> {
        let owner = sid_bytes(&[21, 1, 2, 3, 1001]);
        let group = sid_bytes(&[32, 545]);
        let mut acl = vec![2, 0, 0, 0, 2, 0, 0, 0];
        for (kind, flags, s) in [(1, 0, owner.clone()), (0, 0x10, group.clone())] {
            acl.push(kind);
            acl.push(flags);
            acl.extend(((8 + s.len()) as u16).to_le_bytes());
            acl.extend(0x00120089u32.to_le_bytes());
            acl.extend(s);
        }
        let n = acl.len() as u16;
        acl[2..4].copy_from_slice(&n.to_le_bytes());
        let mut b = vec![1, 0, 4, 128];
        b.extend(20u32.to_le_bytes());
        b.extend(((20 + owner.len()) as u32).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(((20 + owner.len() + group.len()) as u32).to_le_bytes());
        b.extend(owner);
        b.extend(group);
        b.extend(acl);
        b
    }
    pub(crate) fn snapshot() -> Snapshot {
        Snapshot {
            version: 1,
            source_path: r"C:\Test\example".into(),
            directory: false,
            descriptor_hex: hex::encode(fixture()),
        }
    }
    #[test]
    fn ordered_allow_deny() {
        let p = parse_descriptor(&fixture()).unwrap();
        assert_eq!(p.owner, "S-1-5-21-1-2-3-1001");
        assert_eq!(p.entries[0].kind, "deny");
        assert_eq!(p.entries[1].flags, 16);
        assert_eq!(p.entries[0].mask, "0x00120089");
    }
    #[test]
    fn arbitrary_and_mutated_descriptors_never_panic() {
        let mut rng = migrasoft_winfs::fuzz::Rng::new(0xdac1);
        let valid = fixture();
        let (mut accepted, mut rejected) = (0, 0);
        for i in 0..40_000 {
            let input = if i % 5 == 0 {
                let n = rng.below(160);
                rng.bytes(n)
            } else {
                rng.mutate(&valid)
            };
            match parse_descriptor(&input) {
                Ok(d) => {
                    accepted += 1;
                    assert!(
                        d.entries.len() <= 1024
                            && d.owner.starts_with("S-1-")
                            && d.group.starts_with("S-1-")
                    );
                    assert!(d.entries.iter().all(|e| e.trustee.starts_with("S-1-")));
                }
                Err(_) => rejected += 1,
            }
            // The hex entry point must also accept or reject any input without panicking.
            let _ = decode_descriptor(&hex::encode(&input));
        }
        assert!(
            accepted > 100 && rejected > 100,
            "accepted {accepted}, rejected {rejected}"
        );
    }
    #[test]
    fn every_truncated_prefix_fails() {
        let b = fixture();
        for i in 0..b.len() {
            assert!(parse_descriptor(&b[..i]).is_err(), "{i}");
        }
    }
    #[test]
    fn null_dacl_and_sacl_fail() {
        for at in [12, 16] {
            let mut b = fixture();
            if at == 12 {
                b[at] = 20;
            } else {
                b[at..at + 4].fill(0);
            }
            assert!(parse_descriptor(&b).is_err());
        }
        let mut b = fixture();
        b[2] = 0;
        assert!(parse_descriptor(&b).is_err());
    }
    #[test]
    fn rejects_overlap_and_advanced_ace() {
        let mut b = fixture();
        b[4..8].copy_from_slice(&20u32.to_le_bytes());
        b[16..20].copy_from_slice(&20u32.to_le_bytes());
        assert!(parse_descriptor(&b).is_err());
        let mut b = fixture();
        let at = dword(&b, 16).unwrap() as usize;
        b[at + 8] = 5;
        assert!(parse_descriptor(&b).is_err());
    }
    #[test]
    fn unresolved_and_explicit_mapping() {
        let s = snapshot();
        assert_eq!(preview(&s, &[]).unwrap().unresolved, 1);
        let c = ProfileChoice {
            source_sid: "S-1-5-21-1-2-3-1001".into(),
            destination_sid: "S-1-5-21-7-8-9-1002".into(),
        };
        let p = preview(&s, std::slice::from_ref(&c)).unwrap();
        assert_eq!(p.unresolved, 0);
        assert!(
            p.identities
                .iter()
                .any(|i| i.destination.as_deref() == Some(c.destination_sid.as_str()))
        );
        assert!(preview(&s, &[c.clone(), c]).is_err());
    }
    #[test]
    fn translation_reencodes_every_trustee_without_reordering() {
        let s = snapshot();
        let c = ProfileChoice {
            source_sid: "S-1-5-21-1-2-3-1001".into(),
            destination_sid: "S-1-5-21-7-8-9-1002".into(),
        };
        let p = preview(&s, std::slice::from_ref(&c)).unwrap();
        let d = p.translated.unwrap();
        assert_eq!(d.owner, c.destination_sid);
        assert_eq!(d.entries[0].trustee, d.owner);
        assert_eq!(d.entries[0].kind, "deny");
        assert_eq!(d.entries[1].flags, 16);
        assert_eq!(d.entries[1].trustee, "S-1-5-32-545");
        assert_eq!(decode_descriptor(&p.translated_hex.unwrap()).unwrap(), d);
    }
    #[test]
    fn unresolved_translation_has_no_binary_output() {
        let p = preview(&snapshot(), &[]).unwrap();
        assert!(p.translated.is_none());
        assert!(p.translated_hex.is_none());
    }
    #[test]
    fn reject_mapping_fixed_sid_or_unknown() {
        let s = snapshot();
        for sid in ["S-1-5-32-545", "S-1-5-21-1-2-3-1002"] {
            assert!(
                preview(
                    &s,
                    &[ProfileChoice {
                        source_sid: sid.into(),
                        destination_sid: "S-1-5-21-7-8-9-1002".into()
                    }]
                )
                .is_err()
            );
        }
    }
    #[cfg(windows)]
    #[test]
    fn native_capture_temporary_file() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("test.txt");
        std::fs::write(&path, b"data").unwrap();
        let s = capture(&path).unwrap();
        let d = s.validate().unwrap();
        assert!(!d.owner.is_empty());
        assert_eq!(std::fs::read(path).unwrap(), b"data");
    }
}

/// Boundary tests for the descriptor layout checks, using a builder that can place every part
/// of a self-relative descriptor, so that each limit is hit from both sides.
#[cfg(test)]
mod boundaries {
    use super::*;
    const CONTROL: u16 = 0x8004;
    fn sid_of(authority: u64, subs: &[u32]) -> Vec<u8> {
        let mut b = vec![1, subs.len() as u8];
        b.extend(&authority.to_be_bytes()[2..]);
        for s in subs {
            b.extend(s.to_le_bytes());
        }
        b
    }
    fn system() -> Vec<u8> {
        sid_of(5, &[18])
    }
    fn ace(kind: u8, flags: u8, trustee: &[u8]) -> Vec<u8> {
        let mut b = vec![kind, flags];
        b.extend(((8 + trustee.len()) as u16).to_le_bytes());
        b.extend(0x001f_01ffu32.to_le_bytes());
        b.extend(trustee);
        b
    }
    fn acl(revision: u8, aces: &[Vec<u8>]) -> Vec<u8> {
        let body = aces.concat();
        let mut b = vec![revision, 0];
        b.extend(((8 + body.len()) as u16).to_le_bytes());
        b.extend((aces.len() as u16).to_le_bytes());
        b.extend([0, 0]);
        b.extend(body);
        b
    }
    fn one_ace_acl() -> Vec<u8> {
        acl(2, &[ace(0, 0, &system())])
    }
    /// A header with explicit owner, group and DACL offsets, followed by `body` from byte 20.
    fn raw(control: u16, owner: usize, group: usize, dacl: usize, body: &[u8]) -> Vec<u8> {
        let mut b = vec![1, 0];
        b.extend(control.to_le_bytes());
        for offset in [owner, group, 0, dacl] {
            b.extend((offset as u32).to_le_bytes());
        }
        b.extend(body);
        b
    }
    /// Owner, group and DACL packed in that order from byte 20.
    fn packed(control: u16, owner: &[u8], group: &[u8], acl: &[u8]) -> Vec<u8> {
        raw(
            control,
            20,
            20 + owner.len(),
            20 + owner.len() + group.len(),
            &[owner, group, acl].concat(),
        )
    }
    fn parse_acl(acl: &[u8]) -> io::Result<Descriptor> {
        parse_descriptor(&packed(CONTROL, &system(), &system(), acl))
    }

    #[test]
    fn sid_authority_and_subauthority_limits() {
        assert_eq!(
            sid(&[1, 0, 0, 0, 0, 0, 0, 5]).unwrap(),
            ("S-1-5".to_owned(), 8),
            "a SID of exactly eight bytes"
        );
        assert_eq!(
            sid(&sid_of(256, &[7])).unwrap().0,
            "S-1-256-7",
            "high authority bytes count"
        );
        assert_eq!(sid(&sid_of(0xffff_ffff, &[])).unwrap().0, "S-1-4294967295");
        assert_eq!(
            sid(&sid_of(0x1_0000_0000, &[])).unwrap().0,
            "S-1-0x000100000000"
        );
        assert_eq!(
            sid(&sid_of(5, &[1; 15])).unwrap().1,
            68,
            "fifteen subauthorities is the maximum"
        );
        assert!(sid(&[1, 0, 0, 0, 0, 0, 0]).is_err());
        let mut sixteen = sid_of(5, &[1; 15]);
        sixteen.extend([0; 8]);
        sixteen[1] = 16;
        assert!(
            sid(&sixteen).is_err(),
            "sixteen subauthorities, with room for them"
        );
        let mut revision = sid_of(5, &[1]);
        revision[0] = 2;
        assert!(sid(&revision).is_err());
    }
    #[test]
    fn header_fields_are_each_checked() {
        let good = packed(CONTROL, &system(), &system(), &one_ace_acl());
        assert!(parse_descriptor(&good).is_ok());
        for (at, value) in [(0, 2), (1, 1)] {
            let mut b = good.clone();
            b[at] = value;
            assert!(parse_descriptor(&b).is_err(), "byte {at}");
        }
        // Offset 0 is inside the header, but the header's own bytes happen to parse as an empty SID.
        let mut b = good;
        b[4..8].copy_from_slice(&0u32.to_le_bytes());
        assert!(parse_descriptor(&b).is_err());
    }
    #[test]
    fn protected_flag_follows_its_control_bit() {
        let control =
            |c| parse_descriptor(&packed(c, &system(), &system(), &one_ace_acl())).unwrap();
        assert!(!control(0x8004).protected);
        assert!(control(0x9004).protected);
        assert_eq!(control(0x9004).control, "0x9004");
    }
    #[test]
    fn acl_header_fields_are_each_checked() {
        assert!(
            parse_acl(&acl(2, &[])).unwrap().entries.is_empty(),
            "an ACL of exactly eight bytes, at the end"
        );
        assert!(parse_acl(&acl(4, &[ace(0, 0, &system())])).is_ok());
        assert!(
            parse_acl(&acl(3, &[ace(0, 0, &system())])).is_err(),
            "unknown ACL revision"
        );
        for at in [1, 6] {
            let mut a = one_ace_acl();
            a[at] = 1;
            assert!(parse_acl(&a).is_err(), "reserved byte {at}");
        }
        let mut short = acl(2, &[]);
        short[2] = 4;
        assert!(parse_acl(&short).is_err(), "size below the header");
        let mut unaligned = acl(2, &[]);
        unaligned.extend([0; 4]);
        unaligned[2] = 9;
        assert!(
            parse_acl(&unaligned).is_err(),
            "size not a multiple of four"
        );
    }
    #[test]
    fn ace_count_limit_is_inclusive() {
        let many = |n: usize| parse_acl(&acl(2, &vec![ace(0, 0, &system()); n]));
        assert_eq!(many(1024).unwrap().entries.len(), 1024);
        assert!(many(1025).is_err());
    }
    #[test]
    fn smallest_ace_carries_a_sid_without_subauthorities() {
        let d = parse_acl(&acl(2, &[ace(0, 0, &sid_of(5, &[]))])).unwrap();
        assert_eq!(d.entries[0].trustee, "S-1-5");
    }
    #[test]
    fn descriptor_and_hex_size_limits_are_inclusive() {
        let mut b = packed(CONTROL, &system(), &system(), &one_ace_acl());
        b.resize(MAX_DESCRIPTOR, 0); // unused ACL capacity is permitted
        assert!(parse_descriptor(&b).is_ok());
        assert!(decode_descriptor(&hex::encode(&b)).is_ok());
        b.push(0);
        assert!(parse_descriptor(&b).is_err());
        assert!(decode_descriptor(&hex::encode(&b)).is_err());
    }
    #[test]
    fn sections_may_touch_in_any_order_but_not_overlap() {
        let (dacl, owner, group) = (one_ace_acl(), system(), system());
        let first = raw(
            CONTROL,
            20 + dacl.len(),
            20 + dacl.len() + owner.len(),
            20,
            &[dacl.clone(), owner.clone(), group.clone()].concat(),
        );
        assert_eq!(
            parse_descriptor(&first).unwrap().owner,
            "S-1-5-18",
            "ACL first, owner and group directly after it"
        );
        let shared = raw(CONTROL, 20, 20, 32, &[owner.clone(), dacl.clone()].concat());
        assert_eq!(
            parse_descriptor(&shared).unwrap().group,
            "S-1-5-18",
            "owner and group may be one SID"
        );
        // The first ACE's trustee starts 16 bytes into the ACL; the owner or group may not live there.
        let inside = 20 + 16;
        assert!(
            parse_descriptor(&raw(
                CONTROL,
                inside,
                20 + dacl.len(),
                20,
                &[dacl.clone(), group.clone()].concat()
            ))
            .is_err(),
            "owner inside the ACL"
        );
        assert!(
            parse_descriptor(&raw(
                CONTROL,
                20 + dacl.len(),
                inside,
                20,
                &[dacl, owner].concat()
            ))
            .is_err(),
            "group inside the ACL"
        );
        // Owner at 20 and group at 24 are both twelve bytes long but share eight of them.
        let skewed: Vec<u8> = [1, 1, 0, 0, 1, 1, 0, 5, 1, 0, 0, 0, 2, 0, 0, 0]
            .into_iter()
            .chain(acl(2, &[]))
            .collect();
        assert!(
            parse_descriptor(&raw(CONTROL, 20, 24, 36, &skewed)).is_err(),
            "equal-sized but shifted owner and group"
        );
    }
    fn snapshot_with(version: u32, path: &str, descriptor_hex: &str) -> Snapshot {
        Snapshot {
            version,
            source_path: path.into(),
            directory: false,
            descriptor_hex: descriptor_hex.into(),
        }
    }
    #[test]
    fn snapshot_validation_checks_version_path_and_descriptor_each() {
        let hex = hex::encode(packed(CONTROL, &system(), &system(), &one_ace_acl()));
        let path = r"C:\Test\example";
        assert!(snapshot_with(1, path, &hex).validate().is_ok());
        assert!(
            snapshot_with(2, path, &hex).validate().is_err(),
            "version alone"
        );
        assert!(
            snapshot_with(1, "relative", &hex).validate().is_err(),
            "path alone"
        );
        assert!(
            snapshot_with(1, path, "zz").validate().is_err(),
            "descriptor alone"
        );
    }
    fn account(base: &str, i: usize) -> String {
        format!("S-1-5-21-{base}-{}", 1000 + i)
    }
    /// An owner, a group and `entries` further distinct trustees, all ordinary account SIDs.
    fn crowded(entries: usize) -> Descriptor {
        Descriptor {
            owner: account("1-2-3", 0),
            group: account("1-2-3", 1),
            control: "0x8004".into(),
            protected: false,
            entries: (0..entries)
                .map(|i| Ace {
                    kind: "allow",
                    flags: 0,
                    mask: "0x001f01ff".into(),
                    trustee: account("1-2-3", 2 + i),
                })
                .collect(),
        }
    }
    fn choices(n: usize) -> Vec<ProfileChoice> {
        (0..n)
            .map(|i| ProfileChoice {
                source_sid: account("1-2-3", i),
                destination_sid: account("7-8-9", i),
            })
            .collect()
    }
    #[test]
    fn identity_choice_limit_is_inclusive() {
        let preview = |n| preview_descriptor(r"C:\x".into(), false, crowded(1024), &choices(n));
        assert_eq!(
            preview(1024).unwrap().unresolved,
            2,
            "1026 principals, 1024 mapped"
        );
        assert!(preview(1025).is_err());
    }
    #[test]
    fn inherited_entries_are_flagged_only_when_present() {
        let warning = "Inherited entries require destination parent and inheritance analysis.";
        let flagged = |flags: u8| {
            let mut d = crowded(1);
            d.entries[0].flags = flags;
            preview_descriptor(r"C:\x".into(), false, d, &[])
                .unwrap()
                .warnings
                .contains(&warning)
        };
        assert!(flagged(0x10));
        assert!(flagged(0x13));
        assert!(!flagged(0));
        assert!(!flagged(0x01));
    }
}
