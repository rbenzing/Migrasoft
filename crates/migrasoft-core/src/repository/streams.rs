//! Bounded named NTFS data streams. Inline in the authenticated encrypted manifest;
//! no new object reachability rules. Trusted quiescent trees only, not a VSS snapshot.
use super::{Entry, bad};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};
const MAX_STREAMS: usize = 16;
const MAX_BYTES: usize = 65536;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NamedStream {
    pub name: String,
    pub data_hex: String,
}
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !matches!(name, "." | "..")
}
pub(super) fn byte_count(e: &Entry) -> u64 {
    e.named_streams
        .iter()
        .map(|s| (s.data_hex.len() / 2) as u64)
        .sum()
}
pub(super) fn validate(e: &Entry) -> io::Result<u64> {
    if (e.directory && !e.named_streams.is_empty()) || e.named_streams.len() > MAX_STREAMS {
        return Err(bad("unsupported stream count or directory stream"));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0usize;
    for s in &e.named_streams {
        if !valid_name(&s.name)
            || !seen.insert(s.name.to_ascii_uppercase())
            || s.data_hex.len() % 2 != 0
            || !s
                .data_hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(bad("invalid stream manifest"));
        }
        total = total
            .checked_add(s.data_hex.len() / 2)
            .filter(|n| *n <= MAX_BYTES)
            .ok_or_else(|| bad("named stream byte limit"))?;
    }
    Ok(total as u64)
}
#[cfg(windows)]
pub(super) fn expected(e: &Entry) -> Vec<(String, u64)> {
    e.named_streams
        .iter()
        .map(|s| (format!(":{}:$DATA", s.name), (s.data_hex.len() / 2) as u64))
        .collect()
}
#[cfg(windows)]
pub(super) fn check_listing(list: &[migrasoft_winfs::Stream]) -> io::Result<Vec<(String, u64)>> {
    let mut out = Vec::new();
    let mut total = 0u64;
    for s in list {
        if s.name.eq_ignore_ascii_case("::$DATA") {
            continue;
        }
        let name = s
            .name
            .strip_prefix(':')
            .and_then(|x| x.strip_suffix(":$DATA"))
            .filter(|x| valid_name(x))
            .ok_or_else(|| bad("unsupported named stream; no generation committed"))?;
        total = total
            .checked_add(s.size)
            .filter(|n| *n <= MAX_BYTES as u64)
            .ok_or_else(|| bad("named stream byte limit"))?;
        if out.len() >= MAX_STREAMS {
            return Err(bad("named stream count limit"));
        }
        out.push((name.to_string(), s.size));
    }
    out.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    Ok(out)
}
#[cfg(windows)]
fn stream_path(base: &Path, name: &str) -> io::Result<std::path::PathBuf> {
    if !valid_name(name) {
        return Err(bad("unsafe stream name"));
    }
    let mut p = base.as_os_str().to_os_string();
    p.push(format!(":{name}:$DATA"));
    Ok(p.into())
}
/// The manifest records no storage layout for a named stream, so a compressed or sparse one (for example
/// inherited from a compressed folder) could not be restored as it was.
#[cfg(windows)]
fn check_layout(attributes: u32) -> io::Result<()> {
    if attributes & (0x200 | 0x800) != 0 {
        return Err(bad(
            "compressed or sparse named stream unsupported; no generation committed",
        ));
    }
    Ok(())
}
/// Read-only check of the named streams listed for `path`, used by the compatibility scan.
#[cfg(windows)]
pub(super) fn check_layouts(path: &Path, names: &[(String, u64)]) -> io::Result<()> {
    for (name, _) in names {
        let f = migrasoft_winfs::open_content(&stream_path(path, name)?)?;
        check_layout(migrasoft_winfs::inspect(&f)?.0.attributes)?;
    }
    Ok(())
}
#[cfg(windows)]
pub(super) fn capture(path: &Path, base: &std::fs::File) -> io::Result<Vec<NamedStream>> {
    use std::io::Read;
    let (id, list) = migrasoft_winfs::inspect(base)?;
    let names = check_listing(&list)?;
    let mut out = Vec::new();
    let mut held = Vec::new();
    for (name, size) in &names {
        let mut f = migrasoft_winfs::open_content(&stream_path(path, name)?)?;
        let (sid, _) = migrasoft_winfs::inspect(&f)?;
        if sid.volume_serial != id.volume_serial
            || sid.file_index != id.file_index
            || f.metadata()?.len() != *size
        {
            return Err(bad("stream identity or length changed"));
        }
        check_layout(sid.attributes)?;
        let mut data = zeroize::Zeroizing::new(vec![0u8; *size as usize]);
        f.read_exact(&mut data[..])?;
        let mut extra = [0u8; 1];
        if f.read(&mut extra)? != 0 {
            return Err(bad("stream grew"));
        }
        out.push(NamedStream {
            name: name.clone(),
            data_hex: hex::encode(&data[..]),
        });
        held.push(f);
    }
    let (after, listing) = migrasoft_winfs::inspect(base)?;
    if id != after || names != check_listing(&listing)? {
        return Err(bad("stream listing changed"));
    }
    drop(held);
    Ok(out)
}
pub(super) fn restore_new(path: &Path, e: &Entry) -> io::Result<()> {
    validate(e)?;
    #[cfg(windows)]
    {
        use std::{fs::OpenOptions, io::Write, os::windows::fs::OpenOptionsExt};
        let base = migrasoft_winfs::open_content(path)?;
        let (id, list) = migrasoft_winfs::inspect(&base)?;
        if id.links != 1 || migrasoft_winfs::has_extra_streams(&list) {
            return Err(bad("restore stream target not a new ordinary file"));
        }
        for s in &e.named_streams {
            let data = zeroize::Zeroizing::new(
                hex::decode(&s.data_hex).map_err(|_| bad("invalid stream encoding"))?,
            );
            let mut f = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .share_mode(1)
                .custom_flags(0x00200000)
                .open(stream_path(path, &s.name)?)?;
            let (sid, _) = migrasoft_winfs::inspect(&f)?;
            if sid.file_index != id.file_index || sid.volume_serial != id.volume_serial {
                return Err(bad("stream target identity mismatch"));
            }
            // A stream created inside a compressed directory inherits compression; capture never stores one compressed.
            migrasoft_winfs::clear_inherited_stream_compression(&f)?;
            f.write_all(&data[..])?;
            f.sync_all()?;
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        if !e.named_streams.is_empty() {
            return Err(bad("named streams require Windows"));
        }
    }
    Ok(())
}
pub(super) fn verify(path: &Path, e: &Entry) -> io::Result<()> {
    validate(e)?;
    #[cfg(windows)]
    {
        let f = migrasoft_winfs::open_metadata(path, false)?;
        let mut wanted = e.named_streams.clone();
        wanted.sort_by_key(|s| s.name.to_ascii_uppercase());
        let actual = capture(path, &f)?;
        if actual != wanted {
            return Err(bad("restored named stream differs; leave untouched"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        if !e.named_streams.is_empty() {
            return Err(bad("named streams require Windows"));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn entry() -> Entry {
        Entry {
            path: vec!["a.txt".into()],
            directory: false,
            size: 0,
            chunks: vec![],
            digest: "a".repeat(64),
            times: None,
            named_streams: vec![],
            permissions: None,
        }
    }
    #[test]
    fn safe_streams() {
        let mut e = entry();
        e.named_streams.push(NamedStream {
            name: "Zone.Identifier".into(),
            data_hex: "abcd".into(),
        });
        assert_eq!(validate(&e).unwrap(), 2);
    }
    #[test]
    fn rejects_names() {
        for name in ["", "..", "x:y", "x/y", "x\\y", "$DATA", "a\0b"] {
            let mut e = entry();
            e.named_streams.push(NamedStream {
                name: name.into(),
                data_hex: "00".into(),
            });
            assert!(validate(&e).is_err());
        }
    }
    #[test]
    fn rejects_duplicate_and_directory() {
        let mut e = entry();
        e.named_streams.push(NamedStream {
            name: "Zone".into(),
            data_hex: "".into(),
        });
        e.named_streams.push(NamedStream {
            name: "zone".into(),
            data_hex: "".into(),
        });
        assert!(validate(&e).is_err());
        e.named_streams.pop();
        e.directory = true;
        assert!(validate(&e).is_err());
    }
    #[test]
    fn rejects_bad_hex_and_budget() {
        for data in ["a".into(), "GG".into(), "00".repeat(MAX_BYTES + 1)] {
            let mut e = entry();
            e.named_streams.push(NamedStream {
                name: "Zone".into(),
                data_hex: data,
            });
            assert!(validate(&e).is_err());
        }
    }
}
