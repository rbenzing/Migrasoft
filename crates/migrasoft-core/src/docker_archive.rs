//! Narrow, read-only Docker save archive inspection and canonical untagged staging.
//! Outer TAR only; layer contents are opaque and must come from a trusted image.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read, Seek, SeekFrom, Write},
};
const BLOCK: u64 = 512;
const MAX_JSON: u64 = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 8192;
const MAX_LAYERS: usize = 256;
fn bad(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
#[derive(Debug, Clone)]
struct Entry {
    offset: u64,
    size: u64,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    config: String,
    layers: Vec<String>,
}
#[derive(Debug, Deserialize)]
struct ImageConfig {
    rootfs: RootFs,
}
#[derive(Debug, Deserialize)]
struct RootFs {
    #[serde(rename = "type")]
    kind: String,
    diff_ids: Vec<String>,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Review {
    pub image_id: String,
    pub source_sha256: String,
    pub source_bytes: u64,
    pub layers: usize,
    pub layer_bytes: u64,
}
struct Plan {
    review: Review,
    config: Vec<u8>,
    layers: Vec<(Entry, String)>,
}
fn text_field(bytes: &[u8]) -> io::Result<&str> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    if bytes[end..].iter().any(|&b| b != 0) {
        return Err(bad("Invalid TAR text padding"));
    }
    std::str::from_utf8(&bytes[..end]).map_err(|_| bad("Non-UTF8 TAR field"))
}
fn octal(bytes: &[u8]) -> io::Result<u64> {
    let s = std::str::from_utf8(bytes)
        .map_err(|_| bad("Invalid TAR number"))?
        .trim_matches(|c| c == ' ' || c == '\0');
    if s.is_empty() || !s.bytes().all(|b| matches!(b, b'0'..=b'7')) {
        return Err(bad("Unsupported TAR number"));
    }
    u64::from_str_radix(s, 8).map_err(|_| bad("Invalid TAR number"))
}
fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.split('/').all(|x| {
            !x.is_empty()
                && x != "."
                && x != ".."
                && x.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        })
}
fn padded(n: u64) -> io::Result<u64> {
    n.checked_add(511)
        .map(|x| x / 512 * 512)
        .ok_or_else(|| bad("TAR size overflow"))
}
fn index<R: Read + Seek>(r: &mut R, len: u64) -> io::Result<BTreeMap<String, Entry>> {
    if len < 1024 || !len.is_multiple_of(512) || len > crate::developer::MAX_TOTAL {
        return Err(bad("Unsupported TAR length"));
    }
    let mut map = BTreeMap::new();
    let mut names = BTreeSet::new();
    let mut pos = 0;
    while pos < len {
        r.seek(SeekFrom::Start(pos))?;
        let mut h = [0u8; 512];
        r.read_exact(&mut h)?;
        pos += BLOCK;
        if h.iter().all(|&x| x == 0) {
            // require two zero blocks and zero-only trailing padding
            if len - pos < BLOCK {
                return Err(bad("Missing TAR end marker"));
            }
            let mut buf = [0u8; 65536];
            let mut left = len - pos;
            while left > 0 {
                let n = left.min(buf.len() as u64) as usize;
                r.read_exact(&mut buf[..n])?;
                if buf[..n].iter().any(|&x| x != 0) {
                    return Err(bad("Unexpected data after TAR end"));
                }
                left -= n as u64;
            }
            return Ok(map);
        }
        if &h[257..263] != b"ustar\0" || &h[263..265] != b"00" {
            return Err(bad("Only POSIX USTAR outer headers supported"));
        }
        let sum: u64 = h
            .iter()
            .enumerate()
            .map(|(i, &x)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    x as u64
                }
            })
            .sum();
        if octal(&h[148..156])? != sum {
            return Err(bad("TAR checksum differs"));
        }
        if h[157..257].iter().any(|&x| x != 0) {
            return Err(bad("TAR links refused"));
        }
        let short = text_field(&h[..100])?;
        let prefix = text_field(&h[345..500])?;
        let mut name = if prefix.is_empty() {
            short.to_owned()
        } else {
            format!("{prefix}/{short}")
        };
        let directory = h[156] == b'5';
        if directory && name.ends_with('/') {
            name.pop();
        }
        if !name_ok(&name) || !names.insert(name.clone()) || names.len() > MAX_ENTRIES {
            return Err(bad("Unsafe, duplicate or excessive TAR paths"));
        }
        let size = octal(&h[124..136])?;
        let end = pos
            .checked_add(padded(size)?)
            .filter(|n| *n <= len)
            .ok_or_else(|| bad("Truncated TAR member"))?;
        if directory {
            if size != 0 {
                return Err(bad("Nonempty TAR directory"));
            }
        } else if matches!(h[156], 0 | b'0') {
            map.insert(name, Entry { offset: pos, size });
        } else {
            return Err(bad("Unsupported TAR member type"));
        }
        pos = end;
    }
    Err(bad("Missing TAR end marker"))
}
fn read_json<R: Read + Seek>(r: &mut R, e: &Entry) -> io::Result<Vec<u8>> {
    if e.size == 0 || e.size > MAX_JSON {
        return Err(bad("Image metadata exceeds limits"));
    }
    r.seek(SeekFrom::Start(e.offset))?;
    let mut b = vec![0; e.size as usize];
    r.read_exact(&mut b)?;
    Ok(b)
}
fn json<T: serde::de::DeserializeOwned>(b: &[u8]) -> io::Result<T> {
    serde_json::from_slice(b).map_err(|_| bad("Unsupported Docker JSON metadata"))
}
fn copy_hash(r: &mut impl Read, w: &mut impl Write, n: u64) -> io::Result<String> {
    let mut h = Sha256::new();
    let mut left = n;
    let mut b = [0u8; 65536];
    while left > 0 {
        let k = left.min(b.len() as u64) as usize;
        r.read_exact(&mut b[..k])?;
        h.update(&b[..k]);
        w.write_all(&b[..k])?;
        left -= k as u64;
    }
    Ok(hex::encode(h.finalize()))
}
fn plan<R: Read + Seek>(r: &mut R, expected_sha: &str, expected_id: &str) -> io::Result<Plan> {
    if !crate::install_plan::valid_sha(expected_sha)
        || !expected_id
            .strip_prefix("sha256:")
            .is_some_and(crate::install_plan::valid_sha)
    {
        return Err(bad("Expected archive SHA-256 and full image ID required"));
    }
    let len = r.seek(SeekFrom::End(0))?;
    if len > crate::developer::MAX_TOTAL {
        return Err(bad("Archive exceeds 16 GiB"));
    }
    r.seek(SeekFrom::Start(0))?;
    if copy_hash(r, &mut io::sink(), len)? != expected_sha {
        return Err(bad("Archive SHA-256 differs"));
    }
    let entries = index(r, len)?;
    let get = |name: &str| {
        entries
            .get(name)
            .ok_or_else(|| bad("Missing Docker archive member"))
    };
    let manifest: Vec<Manifest> = json(&read_json(r, get("manifest.json")?)?)?;
    if manifest.len() != 1 {
        return Err(bad("Exactly one Docker image required"));
    }
    let m = &manifest[0];
    if m.layers.len() > MAX_LAYERS || !name_ok(&m.config) || m.config == "manifest.json" {
        return Err(bad("Unsupported Docker image layout"));
    }
    let config = read_json(r, get(&m.config)?)?;
    if format!("sha256:{}", hex::encode(Sha256::digest(&config))) != expected_id {
        return Err(bad("Image config digest differs"));
    }
    let root = json::<ImageConfig>(&config)?.rootfs;
    if root.kind != "layers" || root.diff_ids.len() != m.layers.len() {
        return Err(bad("Image rootfs and manifest layers disagree"));
    }
    let mut layers = Vec::new();
    let mut total = 0u64;
    for (name, diff) in m.layers.iter().zip(root.diff_ids) {
        if !name_ok(name)
            || name == &m.config
            || name == "manifest.json"
            || !diff
                .strip_prefix("sha256:")
                .is_some_and(crate::install_plan::valid_sha)
        {
            return Err(bad("Invalid image layer reference"));
        }
        let e = get(name)?.clone();
        if e.size < 1024 || e.size % 512 != 0 {
            return Err(bad("Only uncompressed layer TARs supported"));
        }
        total = total
            .checked_add(e.size)
            .filter(|n| *n <= crate::developer::MAX_TOTAL)
            .ok_or_else(|| bad("Image layers exceed limit"))?;
        r.seek(SeekFrom::Start(e.offset))?;
        let actual = copy_hash(r, &mut io::sink(), e.size)?;
        if diff.strip_prefix("sha256:") != Some(actual.as_str()) {
            return Err(bad("Uncompressed layer digest differs"));
        }
        layers.push((e, actual));
    }
    Ok(Plan {
        review: Review {
            image_id: expected_id.into(),
            source_sha256: expected_sha.into(),
            source_bytes: len,
            layers: layers.len(),
            layer_bytes: total,
        },
        config,
        layers,
    })
}
fn header(w: &mut impl Write, name: &str, size: u64) -> io::Result<()> {
    if name.len() > 100 || !name_ok(name) {
        return Err(bad("Invalid canonical TAR name"));
    }
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..108].copy_from_slice(b"0000600\0");
    h[108..116].copy_from_slice(b"0000000\0");
    h[116..124].copy_from_slice(b"0000000\0");
    let s = format!("{size:011o}\0");
    if s.len() != 12 {
        return Err(bad("Canonical TAR member exceeds USTAR size"));
    }
    h[124..136].copy_from_slice(s.as_bytes());
    h[136..148].copy_from_slice(b"00000000000\0");
    h[148..156].fill(b' ');
    h[156] = b'0';
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    let sum: u32 = h.iter().map(|&x| x as u32).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    w.write_all(&h)
}
fn pad(w: &mut impl Write, size: u64) -> io::Result<()> {
    w.write_all(&[0; 512][..(padded(size)? - size) as usize])
}
fn member(w: &mut impl Write, name: &str, b: &[u8]) -> io::Result<()> {
    header(w, name, b.len() as u64)?;
    w.write_all(b)?;
    pad(w, b.len() as u64)
}
/// Length of the canonical archive for a config, manifest and layers of the given sizes. Refuses a total
/// over the limit and any layer too large for the 11 octal digits of a USTAR size field.
fn canonical_len(config: u64, manifest: u64, layers: &[u64]) -> io::Result<u64> {
    let total = layers.iter().try_fold(
        1024 + 512 + padded(config)? + 512 + padded(manifest)?,
        |sum, &size| {
            sum.checked_add(512 + padded(size)?)
                .ok_or_else(|| bad("Canonical TAR size overflow"))
        },
    )?;
    if total > crate::developer::MAX_TOTAL || layers.iter().any(|&size| size > 0o77777777777) {
        return Err(bad("Canonical archive exceeds size limit"));
    }
    Ok(total)
}
/// Validate the entire approved source and every uncompressed layer, then write a
/// new single-image legacy archive with no tags, OCI index, repositories or legacy metadata.
/// The caller must hold a stable read handle and use a new private staging file.
pub fn normalize<R: Read + Seek, W: Write>(
    r: &mut R,
    w: &mut W,
    expected_sha: &str,
    expected_id: &str,
) -> io::Result<Review> {
    let p = plan(r, expected_sha, expected_id)?;
    let config_name = format!("{}.json", &expected_id[7..]);
    let layer_names: Vec<_> = (0..p.layers.len())
        .map(|i| format!("layer-{i:04}.tar"))
        .collect();
    let m = serde_json::to_vec(
        &serde_json::json!([{"Config":config_name,"RepoTags":[],"Layers":layer_names}]),
    )
    .map_err(io::Error::other)?;
    canonical_len(
        p.config.len() as u64,
        m.len() as u64,
        &p.layers.iter().map(|(e, _)| e.size).collect::<Vec<_>>(),
    )?;
    member(w, &config_name, &p.config)?;
    for ((e, digest), name) in p.layers.iter().zip(&layer_names) {
        header(w, name, e.size)?;
        r.seek(SeekFrom::Start(e.offset))?;
        if &copy_hash(r, w, e.size)? != digest {
            return Err(bad("Layer changed during staging"));
        }
        pad(w, e.size)?;
    }
    member(w, "manifest.json", &m)?;
    w.write_all(&[0; 1024])?;
    Ok(p.review)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    fn fixture(tags: serde_json::Value) -> (Vec<u8>, String, String) {
        let layer = vec![0u8; 1024];
        let config=serde_json::to_vec(&serde_json::json!({"rootfs":{"type":"layers","diff_ids":[format!("sha256:{}",hex::encode(Sha256::digest(&layer)))]},"architecture":"amd64","os":"linux"})).unwrap();
        let id = format!("sha256:{}", hex::encode(Sha256::digest(&config)));
        let mut a = Vec::new();
        member(&mut a, "config.json", &config).unwrap();
        member(&mut a, "original/layer.tar", &layer).unwrap();
        member(&mut a,"manifest.json",&serde_json::to_vec(&serde_json::json!([{"Config":"config.json","RepoTags":tags,"Layers":["original/layer.tar"]}])).unwrap()).unwrap();
        member(&mut a, "index.json", b"ignored").unwrap();
        a.extend([0; 1024]);
        let sha = hex::encode(Sha256::digest(&a));
        (a, sha, id)
    }
    #[test]
    fn normalization_removes_all_tag_metadata() {
        let (a, sha, id) = fixture(serde_json::json!(["existing:latest"]));
        let mut out = Vec::new();
        let report = normalize(&mut Cursor::new(a), &mut out, &sha, &id).unwrap();
        assert_eq!(report.layers, 1);
        let mut r = Cursor::new(out);
        let len = r.get_ref().len() as u64;
        let map = index(&mut r, len).unwrap();
        assert_eq!(map.len(), 3);
        assert!(!map.contains_key("index.json"));
        let m: serde_json::Value =
            json(&read_json(&mut r, &map["manifest.json"]).unwrap()).unwrap();
        assert_eq!(m[0]["RepoTags"], serde_json::json!([]));
    }
    #[test]
    fn arbitrary_and_mutated_archives_never_panic_and_normalize_to_valid_archives() {
        let (valid, _, id) = fixture(serde_json::Value::Null);
        let mut rng = migrasoft_winfs::fuzz::Rng::new(0xd0c4);
        let mut accepted = 0;
        for i in 0..20_000 {
            let input = if i % 5 == 0 {
                let n = rng.below(2048);
                rng.bytes(n)
            } else {
                rng.mutate(&valid)
            };
            // Present the true digest of the mutated bytes, so that parsing is reached and not only the digest check.
            let sha = hex::encode(Sha256::digest(&input));
            let mut out = Vec::new();
            if let Ok(review) = normalize(&mut Cursor::new(&input), &mut out, &sha, &id) {
                accepted += 1;
                assert_eq!(review.source_bytes, input.len() as u64);
                // Whatever is accepted must normalize to an archive that validates again under its own digest.
                let again = hex::encode(Sha256::digest(&out));
                assert!(plan(&mut Cursor::new(&out), &again, &id).is_ok());
            }
        }
        assert!(accepted > 20, "accepted {accepted} archives");
    }
    #[test]
    fn wrong_digest_and_id_rejected() {
        let (a, sha, id) = fixture(serde_json::Value::Null);
        assert!(normalize(&mut Cursor::new(&a), &mut Vec::new(), &"a".repeat(64), &id).is_err());
        assert!(
            normalize(
                &mut Cursor::new(&a),
                &mut Vec::new(),
                &sha,
                &format!("sha256:{}", "a".repeat(64))
            )
            .is_err()
        );
    }
    #[test]
    fn trailing_data_and_bad_layer_rejected() {
        let (mut a, _, id) = fixture(serde_json::Value::Null);
        let map = index(&mut Cursor::new(&a), a.len() as u64).unwrap();
        a[map["original/layer.tar"].offset as usize] = 1;
        let sha = hex::encode(Sha256::digest(&a));
        assert!(normalize(&mut Cursor::new(&a), &mut Vec::new(), &sha, &id).is_err());
        let (mut a, _, id) = fixture(serde_json::Value::Null);
        *a.last_mut().unwrap() = 1;
        let sha = hex::encode(Sha256::digest(&a));
        assert!(normalize(&mut Cursor::new(&a), &mut Vec::new(), &sha, &id).is_err());
    }
    #[test]
    fn unsafe_names_rejected() {
        for n in ["../bad", "a//b", "/a", "a\\b", "C:bad", "a/./b"] {
            assert!(!name_ok(n));
        }
        assert!(name_ok("blobs/sha256/abc"));
    }
}

/// Boundary tests: every size limit, header field and manifest check is hit from both sides,
/// and each rejection is identified by its message so that one check cannot stand in for another.
#[cfg(test)]
mod boundaries {
    use super::*;
    use std::io::Cursor;
    fn digest(b: &[u8]) -> String {
        hex::encode(Sha256::digest(b))
    }
    fn seal(h: &mut [u8; 512]) {
        h[148..156].fill(b' ');
        let sum: u32 = h.iter().map(|&x| u32::from(x)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    }
    /// One member header with any name, type and size, carrying a correct checksum.
    fn raw_header(name: &[u8], kind: u8, size: u64) -> [u8; 512] {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name);
        h[100..108].copy_from_slice(b"0000600\0");
        h[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
        h[156] = kind;
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        seal(&mut h);
        h
    }
    fn tar(members: &[([u8; 512], &[u8])]) -> Vec<u8> {
        let mut a = Vec::new();
        for (h, data) in members {
            a.extend(h);
            a.extend(*data);
            a.resize(a.len().next_multiple_of(512), 0);
        }
        a.extend([0; 1024]);
        a
    }
    fn parse(a: &[u8]) -> io::Result<BTreeMap<String, Entry>> {
        index(&mut Cursor::new(a), a.len() as u64)
    }
    fn message<T>(r: io::Result<T>) -> String {
        match r {
            Err(e) => e.to_string(),
            Ok(_) => panic!("accepted"),
        }
    }
    /// Reports a length but fails every read, which proves that a limit is enforced before any I/O.
    struct Unreadable(u64);
    impl Read for Unreadable {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("read attempted"))
        }
    }
    impl Seek for Unreadable {
        fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
            match p {
                SeekFrom::End(0) => Ok(self.0),
                SeekFrom::Start(n) => Ok(n),
                _ => Err(io::Error::other("unexpected seek")),
            }
        }
    }
    fn with_header(change: impl Fn(&mut [u8; 512])) -> Vec<u8> {
        let mut h = raw_header(b"a", b'0', 0);
        change(&mut h);
        seal(&mut h);
        tar(&[(h, &[])])
    }

    #[test]
    fn octal_numbers_are_digits_only() {
        assert_eq!(octal(b"0000017\0").unwrap(), 15);
        assert_eq!(octal(b" 17 ").unwrap(), 15);
        // from_str_radix alone would accept a leading plus sign.
        for bad in [&b"+7"[..], b"", b"   ", b"8", b"1 7", b"-1"] {
            assert!(octal(bad).is_err(), "{bad:?}");
        }
    }
    #[test]
    fn tar_length_limits_are_checked_before_reading() {
        assert!(
            parse(&[0; 1024]).unwrap().is_empty(),
            "exactly two end blocks"
        );
        assert!(parse(&[0; 512]).is_err());
        assert!(
            parse(&[0; 1124]).is_err(),
            "not a block multiple, though every byte is zero"
        );
        let max = crate::developer::MAX_TOTAL;
        assert_eq!(
            message(index(&mut Unreadable(max + BLOCK), max + BLOCK)),
            "Unsupported TAR length"
        );
        assert_eq!(
            message(index(&mut Unreadable(max), max)),
            "read attempted",
            "the limit itself is allowed"
        );
    }
    #[test]
    fn archive_size_limit_is_checked_before_reading() {
        let (sha, id) = ("a".repeat(64), format!("sha256:{}", "a".repeat(64)));
        let max = crate::developer::MAX_TOTAL;
        assert_eq!(
            message(normalize(
                &mut Unreadable(max + 1),
                &mut Vec::new(),
                &sha,
                &id
            )),
            "Archive exceeds 16 GiB"
        );
        assert_eq!(
            message(normalize(&mut Unreadable(max), &mut Vec::new(), &sha, &id)),
            "read attempted",
            "the limit itself is allowed"
        );
    }
    #[test]
    fn tar_must_end_with_two_zero_blocks() {
        let (a, b) = (raw_header(b"a", b'0', 0), raw_header(b"b", b'0', 0));
        assert_eq!(
            message(parse(&[a, b].concat())),
            "Missing TAR end marker",
            "members fill the archive exactly"
        );
        assert_eq!(
            message(parse(&[&a[..], &[0u8; 512][..]].concat())),
            "Missing TAR end marker",
            "a single zero block"
        );
    }
    #[test]
    fn tar_header_fields_are_each_validated() {
        assert!(parse(&with_header(|_| {})).is_ok());
        let ustar = "Only POSIX USTAR outer headers supported";
        assert_eq!(
            message(parse(&with_header(|h| h[257] = b'x'))),
            ustar,
            "magic alone"
        );
        assert_eq!(
            message(parse(&with_header(|h| h[264] = b'1'))),
            ustar,
            "version alone"
        );
        assert_eq!(
            message(parse(&with_header(|h| h[200] = b'x'))),
            "TAR links refused"
        );
        assert_eq!(
            message(parse(&with_header(|h| h[156] = b'x'))),
            "Unsupported TAR member type"
        );
        let mut h = raw_header(b"a", b'0', 0);
        h[0] = b'b';
        assert_eq!(message(parse(&tar(&[(h, &[])]))), "TAR checksum differs");
    }
    #[test]
    fn tar_member_names_are_unique_and_safe() {
        let paths = "Unsafe, duplicate or excessive TAR paths";
        let file = |name: &[u8]| (raw_header(name, b'0', 0), &[][..]);
        assert_eq!(
            message(parse(&tar(&[file(b"../a")]))),
            paths,
            "unsafe name alone"
        );
        assert_eq!(
            message(parse(&tar(&[file(b"a"), file(b"a")]))),
            paths,
            "duplicate name alone"
        );
        assert_eq!(
            message(parse(&tar(&[file(b"a/")]))),
            paths,
            "only a directory may end with a slash"
        );
        for dir in [&b"d"[..], b"d/"] {
            let dir = (raw_header(dir, b'5', 0), &[][..]);
            assert_eq!(
                message(parse(&tar(&[dir, file(b"d")]))),
                paths,
                "a directory and a file with one name"
            );
        }
        let map = parse(&tar(&[(raw_header(b"d/", b'5', 0), &[]), file(b"d/f")])).unwrap();
        assert_eq!(
            map.keys().collect::<Vec<_>>(),
            ["d/f"],
            "directories are not members"
        );
        let busy = (raw_header(b"d/", b'5', 512), &[0u8; 512][..]);
        assert_eq!(message(parse(&tar(&[busy]))), "Nonempty TAR directory");
    }
    #[test]
    fn tar_entry_count_limit_is_inclusive() {
        let entries = |n: usize| {
            let mut a = Vec::new();
            for i in 0..n {
                a.extend(raw_header(format!("f{i}").as_bytes(), b'0', 0));
            }
            a.extend([0u8; 1024]);
            a
        };
        assert_eq!(parse(&entries(MAX_ENTRIES)).unwrap().len(), MAX_ENTRIES);
        assert_eq!(
            message(parse(&entries(MAX_ENTRIES + 1))),
            "Unsafe, duplicate or excessive TAR paths"
        );
    }

    fn layer(i: usize) -> Vec<u8> {
        let mut b = vec![0u8; 1024];
        b[0] = i as u8;
        b[1] = (i >> 8) as u8;
        b
    }
    fn rootfs(kind: &str, diff_ids: Vec<String>) -> serde_json::Value {
        serde_json::json!({"rootfs":{"type":kind,"diff_ids":diff_ids}})
    }
    fn diff_ids(layers: &[Vec<u8>]) -> Vec<String> {
        layers
            .iter()
            .map(|l| format!("sha256:{}", digest(l)))
            .collect()
    }
    fn manifest(config: &str, layers: &[String]) -> serde_json::Value {
        serde_json::json!([{"Config":config,"RepoTags":[],"Layers":layers}])
    }
    /// An archive from explicit pieces: the config JSON, manifest JSON and layer members, as (name, bytes).
    fn image(
        config: &serde_json::Value,
        manifest: &serde_json::Value,
        layers: &[(String, Vec<u8>)],
    ) -> (Vec<u8>, String, String) {
        image_bytes(&serde_json::to_vec(config).unwrap(), manifest, layers)
    }
    fn image_bytes(
        config: &[u8],
        manifest: &serde_json::Value,
        layers: &[(String, Vec<u8>)],
    ) -> (Vec<u8>, String, String) {
        let id = format!("sha256:{}", digest(config));
        let mut a = Vec::new();
        member(&mut a, "config.json", config).unwrap();
        for (name, bytes) in layers {
            member(&mut a, name, bytes).unwrap();
        }
        member(
            &mut a,
            "manifest.json",
            &serde_json::to_vec(manifest).unwrap(),
        )
        .unwrap();
        a.extend([0; 1024]);
        let sha = digest(&a);
        (a, sha, id)
    }
    fn names(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("l{i}.tar")).collect()
    }
    fn valid(n: usize) -> (Vec<u8>, String, String) {
        let layers: Vec<_> = (0..n).map(layer).collect();
        image(
            &rootfs("layers", diff_ids(&layers)),
            &manifest("config.json", &names(n)),
            &names(n).into_iter().zip(layers).collect::<Vec<_>>(),
        )
    }
    fn run(archive: &(Vec<u8>, String, String)) -> io::Result<Review> {
        normalize(
            &mut Cursor::new(&archive.0),
            &mut Vec::new(),
            &archive.1,
            &archive.2,
        )
    }
    fn one_layer(
        config: serde_json::Value,
        manifest: serde_json::Value,
    ) -> (Vec<u8>, String, String) {
        image(&config, &manifest, &[("l0.tar".into(), layer(0))])
    }

    #[test]
    fn canonical_length_counts_every_block_and_enforces_its_limits() {
        // Two metadata members of 512 bytes, the end blocks, and one 1024-byte layer, each with its header.
        assert_eq!(
            canonical_len(10, 10, &[1024]).unwrap(),
            1024 + (512 + 512) + (512 + 512) + (512 + 1024)
        );
        assert_eq!(
            canonical_len(0, 0, &[]).unwrap(),
            1024 + 512 + 512,
            "empty config and manifest still occupy one header each"
        );
        let limit = "Canonical archive exceeds size limit";
        let max = crate::developer::MAX_TOTAL;
        let (a, b) = (0o77777777000, max - 4096 - 0o77777777000);
        assert_eq!(
            canonical_len(10, 10, &[a, b]).unwrap(),
            max,
            "exactly the limit"
        );
        assert_eq!(
            message(canonical_len(10, 10, &[a, b + 512])),
            limit,
            "one block over"
        );
        assert!(
            canonical_len(10, 10, &[0o77777777777]).is_ok(),
            "the largest size a USTAR header can state"
        );
        assert_eq!(
            message(canonical_len(10, 10, &[0o77777777777 + 1])),
            limit,
            "one byte more"
        );
        assert_eq!(
            message(canonical_len(10, 10, &[u64::MAX])),
            "TAR size overflow"
        );
    }
    #[test]
    fn canonical_member_names_are_limited_to_the_header_field() {
        assert!(header(&mut Vec::new(), &"a".repeat(100), 0).is_ok());
        assert_eq!(
            message(header(&mut Vec::new(), &"a".repeat(101), 0)),
            "Invalid canonical TAR name"
        );
        assert_eq!(
            message(header(&mut Vec::new(), "../a", 0)),
            "Invalid canonical TAR name",
            "a safe length is not enough"
        );
    }
    #[test]
    fn metadata_size_limit_is_inclusive() {
        let four_mib = 4 * 1024 * 1024;
        let padded = |len: usize| {
            let mut c = serde_json::to_vec(&rootfs("layers", diff_ids(&[layer(0)]))).unwrap();
            c.resize(len, b' ');
            c
        };
        let run_with = |config: Vec<u8>| {
            run(&image_bytes(
                &config,
                &manifest("config.json", &names(1)),
                &[("l0.tar".into(), layer(0))],
            ))
        };
        assert!(run_with(padded(four_mib)).is_ok(), "4 MiB of metadata");
        assert_eq!(
            message(run_with(padded(four_mib + 1))),
            "Image metadata exceeds limits"
        );
        assert_eq!(
            message(run_with(Vec::new())),
            "Image metadata exceeds limits",
            "empty metadata"
        );
    }
    #[test]
    fn layer_count_limit_is_inclusive() {
        assert_eq!(run(&valid(MAX_LAYERS)).unwrap().layers, MAX_LAYERS);
        assert_eq!(
            message(run(&valid(MAX_LAYERS + 1))),
            "Unsupported Docker image layout"
        );
    }
    #[test]
    fn expected_digest_formats_are_each_checked() {
        let (a, sha, id) = valid(1);
        let required = "Expected archive SHA-256 and full image ID required";
        for (sha, id) in [
            ("abc", id.as_str()),
            (sha.as_str(), "sha256:abc"),
            (sha.as_str(), sha.as_str()),
        ] {
            assert_eq!(
                message(normalize(&mut Cursor::new(&a), &mut Vec::new(), sha, id)),
                required,
                "{sha} {id}"
            );
        }
    }
    #[test]
    fn config_reference_must_be_a_safe_member_name() {
        let layout = "Unsupported Docker image layout";
        let l = names(1);
        for config in ["../c.json", "manifest.json"] {
            assert_eq!(
                message(run(&one_layer(
                    rootfs("layers", diff_ids(&[layer(0)])),
                    manifest(config, &l)
                ))),
                layout,
                "{config}"
            );
        }
    }
    #[test]
    fn rootfs_must_be_layers_matching_the_manifest() {
        let disagree = "Image rootfs and manifest layers disagree";
        let l = names(1);
        assert_eq!(
            message(run(&one_layer(
                rootfs("other", diff_ids(&[layer(0)])),
                manifest("config.json", &l)
            ))),
            disagree,
            "type alone"
        );
        assert_eq!(
            message(run(&one_layer(
                rootfs("layers", diff_ids(&[layer(0), layer(1)])),
                manifest("config.json", &l)
            ))),
            disagree,
            "count alone"
        );
    }
    #[test]
    fn layer_references_are_each_checked() {
        let invalid = "Invalid image layer reference";
        let ids = diff_ids(&[layer(0)]);
        for name in ["../l.tar", "config.json", "manifest.json"] {
            let archive = image(
                &rootfs("layers", ids.clone()),
                &manifest("config.json", &[name.into()]),
                &[],
            );
            assert_eq!(message(run(&archive)), invalid, "{name}");
        }
        let archive = one_layer(
            rootfs("layers", vec!["sha256:zz".into()]),
            manifest("config.json", &names(1)),
        );
        assert_eq!(message(run(&archive)), invalid, "digest format alone");
    }
    #[test]
    fn layers_must_be_whole_uncompressed_tars() {
        let message_for = |bytes: Vec<u8>| {
            let id = diff_ids(std::slice::from_ref(&bytes));
            message(run(&image(
                &rootfs("layers", id),
                &manifest("config.json", &names(1)),
                &[("l0.tar".into(), bytes)],
            )))
        };
        assert_eq!(
            message_for(vec![0; 512]),
            "Only uncompressed layer TARs supported",
            "one block"
        );
        assert_eq!(
            message_for(vec![0; 1030]),
            "Only uncompressed layer TARs supported",
            "not a block multiple"
        );
    }
}
