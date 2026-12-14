//! Experimental local folder repository. No elevated operations, no live profile restore.
//! Only use trusted, quiescent directories; lexical/reparse checks are not race-proof.
use crate::{adapter::valid_component, crypto};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;
mod hard_links;
mod selective;
mod usn_acceleration;
pub use usn_acceleration::{IncrementalBackup, UsnIndex};
mod workflow;
pub use workflow::{ArchiveEntry, ArchivePage, WorkflowItem, WorkflowPreview, WorkflowStatus};
mod application_data;
mod vscode_restore;
pub use vscode_restore::CodeRestorePreview;
mod profile_mapping;
pub use profile_mapping::{MappingDestination, MappingPreview, SavedMapping};
mod developer_exports;
mod installers;
mod interrupted;
mod maintenance;
#[cfg(any(windows, test))]
mod preference_checkpoint;
mod retention;
pub use interrupted::{InterruptedPreview, InterruptedReport};
mod manifest_repair;
mod repair;
pub use manifest_repair::{
    ManifestLocation, ManifestRepairPreview, ManifestRepairReport, ManifestRepairSource,
};
pub use repair::{RepairPreview, RepairReport};
mod coordination;
mod personal;
mod personal_merge;
mod sparse;
mod timestamps;
pub use personal_merge::{MergePreview, MergeReport};
mod acl_restore;
mod acl_tree;
mod snapshot_capture;
mod streams;
#[cfg(any(
    test,
    all(
        windows,
        any(feature = "vss-lab", feature = "vss-broker-transport-lab")
    )
))]
mod vss_fixture;
#[cfg(all(windows, feature = "vss-production"))]
pub use snapshot_capture::snapshot_backup_worker;
pub use snapshot_capture::{SnapshotBackupPreview, preview_snapshot_backup, run_snapshot_backup};
#[cfg(all(windows, feature = "vss-lab"))]
pub use vss_fixture::VssFixturePayload;
#[cfg(all(
    windows,
    feature = "vss-broker-transport-lab",
    not(feature = "vss-lab")
))]
pub(crate) use vss_fixture::VssFixturePayload;
#[cfg(all(
    windows,
    any(test, feature = "vss-broker-transport-lab", feature = "vss-production")
))]
pub(crate) mod snapshot_binding;
pub use acl_restore::{AclFilePreview, AclFileReport, AclTreePreview, AclTreeReport};
mod capacity;
mod diff;
mod preflight;
pub use capacity::CapacityReport;
use coordination::{Reader, Writer};
pub use diff::Difference;
pub use maintenance::{CleanupPreview, CleanupReport};
pub use preflight::{PreflightReport, inspect_source};
pub use retention::{RetentionPreview, RetiredPurgePreview, RetiredPurgeReport};
pub use selective::{RestoreOutcome, RestorePreview};
pub use streams::NamedStream;
pub use timestamps::BasicTimes;

const MAX_HEADER_BYTES: usize = 245;
const HEADER_MAGIC: &[u8; 4] = b"MR01";
const MAX_BLOB: usize = crypto::MAX_OBJECT + 72;
const MAX_ENTRIES: usize = 20_000;
const MAX_BYTES: u64 = 16 * 1024 * 1024 * 1024 * 1024;
const MAX_DEPTH: usize = 32;
const MAX_GENERATIONS: usize = 10_000;
const MAX_CHUNK_REFS: u64 = 50_000;
const ARCHIVE_MAGIC: &[u8; 4] = b"MA02";
const LEGACY_ARCHIVE_MAGIC: &[u8; 4] = b"MA01";

fn bad(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}
fn crypt<T>(r: Result<T, crypto::Error>) -> io::Result<T> {
    r.map_err(|_| bad("cryptographic authentication or key operation failed"))
}
fn json<T>(r: Result<T, serde_json::Error>) -> io::Result<T> {
    r.map_err(|_| bad("invalid manifest serialization"))
}
fn now() -> io::Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| bad("invalid clock"))?
        .as_secs())
}
fn valid_id(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn unsafe_meta(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_type().is_symlink()
            || m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000 | 0x4000) != 0
    }
    #[cfg(not(windows))]
    m.file_type().is_symlink()
}
pub(crate) fn checked_meta(p: &Path) -> io::Result<Metadata> {
    let m = fs::symlink_metadata(p)?;
    if unsafe_meta(&m) {
        return Err(bad(
            "link, reparse point, offline or encrypted file refused",
        ));
    }
    Ok(m)
}
// NTFS directory compression is an inheritance flag. Sparse directories and
// simultaneous sparse/compressed entries remain unsupported.
#[cfg(any(windows, test))]
fn check_capture_attributes(bits: u32) -> io::Result<()> {
    if bits & 0x10 != 0 && bits & 0x200 != 0 || bits & 0xa00 == 0xa00 {
        return Err(bad(
            "unsupported sparse directory or combined storage attributes",
        ));
    }
    Ok(())
}
fn capture_meta(p: &Path) -> io::Result<Metadata> {
    let m = checked_meta(p)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        check_capture_attributes(m.file_attributes())?;
    }
    Ok(m)
}
pub(crate) fn check_ancestors(p: &Path) -> io::Result<()> {
    for a in p.ancestors() {
        if !a.as_os_str().is_empty() {
            checked_meta(a)?;
        }
    }
    Ok(())
}
pub(crate) fn existing_dir(p: &Path) -> io::Result<PathBuf> {
    if p.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(bad("parent traversal refused"));
    }
    if !p.is_absolute() {
        return Err(bad("absolute directory required"));
    }
    check_ancestors(p)?;
    let p = fs::canonicalize(p)?;
    check_ancestors(&p)?;
    if !checked_meta(&p)?.is_dir() {
        return Err(bad("directory required"));
    }
    Ok(p)
}
fn within(path: &Path, base: &Path) -> bool {
    #[cfg(windows)]
    {
        let a: Vec<_> = path
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_uppercase())
            .collect();
        let b: Vec<_> = base
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_uppercase())
            .collect();
        a.starts_with(&b)
    }
    #[cfg(not(windows))]
    {
        path.starts_with(base)
    }
}
fn new_dir(p: &Path) -> io::Result<PathBuf> {
    let parent = existing_dir(p.parent().ok_or_else(|| bad("directory parent required"))?)?;
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| valid_component(n))
        .ok_or_else(|| bad("invalid directory name"))?;
    let dest = parent.join(name);
    fs::create_dir(&dest)?;
    existing_dir(&dest)
}
fn take_exact(r: &mut impl Read, n: usize, limit: usize) -> io::Result<Vec<u8>> {
    if n > limit {
        return Err(bad("archive record size limit"));
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    Ok(b)
}
fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_be_bytes(b))
}
fn record(w: &mut impl Write, data: &[u8]) -> io::Result<()> {
    let n = u32::try_from(data.len()).map_err(|_| bad("archive record too large"))?;
    w.write_all(&n.to_be_bytes())?;
    w.write_all(data)
}
fn read_record(r: &mut impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let n = read_u32(r)? as usize;
    take_exact(r, n, limit)
}
fn bounded_read(p: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let m = checked_meta(p)?;
    if !m.is_file() || m.len() > limit as u64 {
        return Err(bad("invalid or oversized object"));
    }
    let mut b = Vec::new();
    File::open(p)?.take(limit as u64 + 1).read_to_end(&mut b)?;
    if b.len() > limit {
        return Err(bad("oversized object"));
    }
    Ok(b)
}
pub(crate) fn sync_dir(p: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(p)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = p;
    }
    Ok(())
}
/// Caller coordinates changes to the trusted parent where necessary. Publish
/// only a flushed, newly created staging file and refuse an existing target.
fn publish_file(
    dir: &Path,
    name: &str,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    checked_meta(dir)?;
    let destination = dir.join(name);
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Destination already exists",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let stage = dir.join(format!(
        ".pending-{}",
        hex::encode(crypt(crypto::random::<16>())?)
    ));
    // Acquire ownership before entering the cleanup path. A create-new
    // collision must never remove the preexisting file.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage)?;
    let staged = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let result = staged.and_then(|()| {
        #[cfg(windows)]
        migrasoft_winfs::publish_flushed_file(&stage, &destination)?;
        #[cfg(not(windows))]
        {
            // A hard link publishes a complete file atomically without
            // allowing a concurrent destination to be replaced.
            fs::hard_link(&stage, &destination)?;
            fs::remove_file(&stage)?;
        }
        sync_dir(dir)
    });
    if result.is_err() {
        let _ = fs::remove_file(&stage);
    }
    result
}

fn publish(dir: &Path, name: &str, data: &[u8]) -> io::Result<()> {
    publish_file(dir, name, |file| file.write_all(data))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: Vec<String>,
    pub directory: bool,
    pub size: u64,
    pub chunks: Vec<String>,
    pub digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub times: Option<BasicTimes>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named_streams: Vec<NamedStream>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Generation {
    pub id: String,
    pub timestamp: u64,
    pub entries: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hard_links: Vec<Vec<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usn_index: Option<UsnIndex>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_origin: Option<crate::known_folders::PersonalOrigin>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub id: String,
    pub timestamp: u64,
    pub files: usize,
    pub directories: usize,
    pub bytes: u64,
}
#[derive(Debug, Clone, Serialize)]
pub struct BackupReport {
    pub generation: Summary,
    pub new_chunks: u64,
    pub reused_chunks: u64,
}
impl Generation {
    pub fn summary(&self) -> Summary {
        Summary {
            id: self.id.clone(),
            timestamp: self.timestamp,
            files: self.entries.iter().filter(|e| !e.directory).count(),
            directories: self.entries.iter().filter(|e| e.directory).count(),
            bytes: self
                .entries
                .iter()
                .map(|e| e.size + streams::byte_count(e))
                .sum(),
        }
    }
    fn validate(&self, expected: &str) -> io::Result<()> {
        if self.id != expected || !valid_id(expected, 32) || self.entries.len() > MAX_ENTRIES {
            return Err(bad("invalid generation"));
        }
        let acl_mode = self.entries.iter().any(|e| e.permissions.is_some());
        let mut seen = HashSet::new();
        let mut directories: HashSet<Vec<String>> = HashSet::new();
        let mut total = 0u64;
        let mut refs = 0u64;
        for e in &self.entries {
            if let Some(t) = &e.times {
                t.validate_for(e.directory)?;
                if let Some(r) = &t.sparse_ranges {
                    sparse::validate(r, e.size)?;
                }
            }
            if acl_mode && e.permissions.is_none() {
                return Err(bad("incomplete permissions-bearing generation"));
            }
            if acl_mode
                && e.directory
                && e.times
                    .as_ref()
                    .is_some_and(|t| t.ntfs_compressed == Some(true))
            {
                return Err(bad(
                    "Compressed directories with archived ACLs are unsupported",
                ));
            }
            if let Some(sd) = &e.permissions {
                crate::permissions::decode_descriptor(sd)?;
            }
            let stream_bytes = streams::validate(e)?;
            total = total
                .checked_add(stream_bytes)
                .filter(|n| *n <= MAX_BYTES)
                .ok_or_else(|| bad("backup size limit"))?;
            if e.path.is_empty()
                || e.path.len() > MAX_DEPTH
                || !e.path.iter().all(|n| valid_component(n))
            {
                return Err(bad("unsafe manifest path"));
            }
            let folded: Vec<String> = e.path.iter().map(|s| s.to_uppercase()).collect();
            if !seen.insert(folded.clone()) {
                return Err(bad("duplicate or case-colliding path"));
            }
            if e.path.len() > 1 && !directories.contains(&e.path[..e.path.len() - 1]) {
                return Err(bad("missing or unordered parent directory"));
            }
            total = total
                .checked_add(e.size)
                .filter(|n| *n <= MAX_BYTES)
                .ok_or_else(|| bad("backup size limit"))?;
            if e.directory {
                if e.size != 0 || !e.chunks.is_empty() || !e.digest.is_empty() {
                    return Err(bad("directory has file content"));
                }
                directories.insert(e.path.clone());
            } else {
                refs = refs
                    .checked_add(e.chunks.len() as u64)
                    .filter(|n| *n <= MAX_CHUNK_REFS)
                    .ok_or_else(|| bad("chunk reference limit"))?;
                if !valid_id(&e.digest, 64)
                    || e.chunks.len() as u64 != e.size.div_ceil(crypto::MAX_OBJECT as u64)
                    || !e.chunks.iter().all(|c| valid_id(c, 64))
                {
                    return Err(bad("invalid file manifest"));
                }
            }
        }
        hard_links::validate(self)?;
        if let Some(index) = &self.usn_index {
            index.validate(self)?;
        }
        if let Some(origin) = &self.personal_origin {
            origin.validate(&self.entries)?;
        }
        Ok(())
    }
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AuditReport {
    pub generations: usize,
    pub retired_generations: usize,
    pub referenced_objects: usize,
    pub orphan_objects: usize,
    pub orphan_bytes: u64,
    pub pending_files: usize,
    pub unexpected_entries: usize,
}
fn validate_repository_directories(root: &Path) -> io::Result<()> {
    if !checked_meta(&root.join("objects"))?.is_dir()
        || !checked_meta(&root.join("commits"))?.is_dir()
    {
        return Err(bad("invalid repository directories"));
    }
    Ok(())
}

struct CaptureBudget {
    logical_bytes: u64,
    manifest_bytes: usize,
    hard_links: Option<hard_links::Capture>,
    #[cfg(windows)]
    usn: Option<usn_acceleration::Capture>,
}

impl CaptureBudget {
    fn new() -> Self {
        Self {
            logical_bytes: 0,
            manifest_bytes: 128,
            hard_links: None,
            #[cfg(windows)]
            usn: None,
        }
    }
}

pub struct Repository {
    root: PathBuf,
    repo: [u8; 16],
    key: Zeroizing<[u8; 32]>,
}
impl Repository {
    /// Create only at a nonexistent path. The recovery token is returned exactly once.
    pub fn create(
        path: &Path,
        password: &[u8],
        recovery: bool,
    ) -> io::Result<(Self, Option<Zeroizing<String>>)> {
        if password.len() < 12 {
            return Err(bad("password must be at least 12 bytes"));
        }
        let salt = crypt(crypto::random::<16>())?;
        let repo = crypt(crypto::random::<16>())?;
        let key = Zeroizing::new(crypt(crypto::random::<32>())?);
        let password_key = crypt(crypto::derive_password(password, &salt))?;
        let wrap = crypt(crypto::seal(&password_key, &repo, &key[..]))?;
        let mut h = Vec::from(HEADER_MAGIC.as_slice());
        h.extend(repo);
        h.extend(salt);
        h.extend(wrap);
        let token = if recovery {
            let r = Zeroizing::new(crypt(crypto::random::<32>())?);
            h.push(1);
            h.extend(crypt(crypto::seal(&r, &repo, &key[..]))?);
            Some(Zeroizing::new(hex::encode(&r[..])))
        } else {
            h.push(0);
            None
        };
        let root = new_dir(path)?;
        fs::create_dir(root.join("objects"))?;
        fs::create_dir(root.join("commits"))?;
        publish(&root, "repo.header", &h)?;
        Ok((Self { root, repo, key }, token))
    }
    pub fn open(path: &Path, secret: &[u8], recovery: bool) -> io::Result<Self> {
        let root = existing_dir(path)?;
        let h = bounded_read(&root.join("repo.header"), MAX_HEADER_BYTES)?;
        let (repo, key) = Self::unlock_header(&h, secret, recovery)?;
        validate_repository_directories(&root)?;
        Ok(Self { root, repo, key })
    }
    fn unlock_header(
        h: &[u8],
        secret: &[u8],
        recovery: bool,
    ) -> io::Result<([u8; 16], Zeroizing<[u8; 32]>)> {
        // 4 magic + 16 repository + 16 salt + 104 wrap + 1 flag [+ 104 recovery].
        if !matches!(h.len(), 141 | 245)
            || &h[..4] != HEADER_MAGIC
            || (h[140] == 0 && h.len() != 141)
            || (h[140] == 1 && h.len() != 245)
            || h[140] > 1
        {
            return Err(bad("invalid repository header"));
        }
        let repo = h[4..20]
            .try_into()
            .map_err(|_| bad("repository identifier"))?;
        let password_key = if recovery {
            if h[140] != 1 {
                return Err(bad("recovery not enabled"));
            }
            let mut r = Zeroizing::new([0; 32]);
            hex::decode_to_slice(secret, &mut r[..]).map_err(|_| bad("invalid recovery key"))?;
            r
        } else {
            crypt(crypto::derive_password(
                secret,
                &h[20..36].try_into().map_err(|_| bad("salt"))?,
            ))?
        };
        let wrap = if recovery { &h[141..245] } else { &h[36..140] };
        let plain = crypt(crypto::open(&password_key, &repo, wrap))?;
        let mut key = Zeroizing::new([0; 32]);
        if plain.len() != 32 {
            return Err(bad("invalid wrapped key"));
        }
        key.copy_from_slice(&plain);
        Ok((repo, key))
    }
    fn referenced(g: &Generation) -> BTreeSet<String> {
        g.entries
            .iter()
            .flat_map(|e| e.chunks.iter().cloned())
            .collect()
    }
    /// Export exactly one authenticated generation and its unique encrypted chunks.
    /// Publishes a new file only after its complete encrypted payload is flushed.
    pub fn export(&self, id: &str, destination: &Path) -> io::Result<Summary> {
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        self.export_loaded(&g, &self.root.join("commits"), destination)
    }
    /// Caller holds a repository reader or writer guard and has authenticated the manifest.
    fn export_loaded(&self, g: &Generation, dir: &Path, destination: &Path) -> io::Result<Summary> {
        self.verify_loaded(g)?;
        let id = &g.id;
        // Export preserves authenticated metadata; restore eligibility is not an export requirement.
        let parent = existing_dir(destination.parent().ok_or_else(|| bad("export parent"))?)?;
        if within(&parent, &self.root) {
            return Err(bad("export inside repository"));
        }
        let name = destination
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| valid_component(n))
            .ok_or_else(|| bad("invalid archive filename"))?;
        publish_file(&parent, name, |file| {
            file.write_all(ARCHIVE_MAGIC)?;
            record(file, &bounded_read(&self.root.join("repo.header"), 245)?)?;
            file.write_all(id.as_bytes())?;
            record(file, &bounded_read(&dir.join(id), MAX_BLOB)?)?;
            let refs = Self::referenced(g);
            file.write_all(&(refs.len() as u32).to_be_bytes())?;
            for id in refs {
                let blob = self.read_chunk_blob(&id)?;
                self.decode_chunk(&id, &blob)?;
                file.write_all(id.as_bytes())?;
                record(file, &blob)?;
            }
            file.write_all(b"MEND")
        })?;
        Ok(g.summary())
    }
    /// Import a single generation into a new repository, authenticating every object.
    /// The header is published last; a partial import is never a usable repository.
    pub fn import(
        archive: &Path,
        destination: &Path,
        secret: &[u8],
        recovery: bool,
    ) -> io::Result<Summary> {
        if !archive.is_absolute() {
            return Err(bad("absolute archive path required"));
        }
        check_ancestors(archive)?;
        if !checked_meta(archive)?.is_file() {
            return Err(bad("archive must be a regular file"));
        }
        let mut f = File::open(archive)?;
        let mut magic = [0; 4];
        f.read_exact(&mut magic)?;
        if &magic != ARCHIVE_MAGIC && &magic != LEGACY_ARCHIVE_MAGIC {
            return Err(bad("invalid archive magic"));
        }
        let header = read_record(&mut f, 245)?;
        let (repo, key) = Self::unlock_header(&header, secret, recovery)?;
        let id = String::from_utf8(take_exact(&mut f, 32, 32)?)
            .map_err(|_| bad("generation identifier"))?;
        if !valid_id(&id, 32) {
            return Err(bad("invalid generation identifier"));
        }
        let commit = read_record(&mut f, MAX_BLOB)?;
        let g: Generation = json(serde_json::from_slice(&crypt(crypto::open(
            &key, &repo, &commit,
        ))?))?;
        g.validate(&id)?;
        let mut refs = Self::referenced(&g);
        let count = read_u32(&mut f)? as usize;
        if count != refs.len() {
            return Err(bad("archive object count mismatch"));
        }
        let root = new_dir(destination)?;
        fs::create_dir(root.join("objects"))?;
        fs::create_dir(root.join("commits"))?;
        let r = Self { root, repo, key };
        for _ in 0..count {
            let oid = String::from_utf8(take_exact(&mut f, 64, 64)?)
                .map_err(|_| bad("object identifier"))?;
            if !refs.remove(&oid) {
                return Err(bad("unexpected or duplicate object"));
            }
            let blob = read_record(&mut f, MAX_BLOB)?;
            if &magic == LEGACY_ARCHIVE_MAGIC && !blob.starts_with(b"MPO1") {
                return Err(bad("invalid legacy archive chunk"));
            }
            let plain = crate::compression::decode(&r.key, &r.repo, &blob)?;
            if r.chunk_id(&plain) != oid {
                return Err(bad("archive object identity mismatch"));
            }
            publish(&r.root.join("objects"), &oid, &blob)?;
        }
        let mut end = [0; 4];
        f.read_exact(&mut end)?;
        let mut extra = [0; 1];
        if &end != b"MEND" || f.read(&mut extra)? != 0 || !refs.is_empty() {
            return Err(bad("invalid archive completion"));
        }
        for e in &g.entries {
            if !e.directory {
                r.stream_file(e, io::sink())?;
            }
        }
        publish(&r.root.join("commits"), &id, &commit)?;
        publish(&r.root, "repo.header", &header)?;
        Ok(g.summary())
    }
    fn chunk_id(&self, data: &[u8]) -> String {
        let mut h = blake3::Hasher::new_keyed(&self.key);
        h.update(b"Migrasoft MR01 chunk\0");
        h.update(data);
        h.finalize().to_hex().to_string()
    }
    fn read_chunk_blob(&self, id: &str) -> io::Result<Vec<u8>> {
        if !valid_id(id, 64) {
            return Err(bad("invalid chunk id"));
        }
        let dir = self.root.join("objects");
        checked_meta(&dir)?;
        bounded_read(&dir.join(id), MAX_BLOB)
    }
    fn decode_chunk(&self, id: &str, blob: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        let data = crate::compression::decode(&self.key, &self.repo, blob)?;
        if self.chunk_id(&data) != id {
            return Err(bad("chunk identity mismatch"));
        }
        Ok(data)
    }
    fn get_chunk(&self, id: &str) -> io::Result<Zeroizing<Vec<u8>>> {
        self.decode_chunk(id, &self.read_chunk_blob(id)?)
    }
    fn put_chunk(&self, data: &[u8]) -> io::Result<(String, bool)> {
        let id = self.chunk_id(data);
        let dir = self.root.join("objects");
        checked_meta(&dir)?;
        match fs::symlink_metadata(dir.join(&id)) {
            Ok(_) => {
                if &self.get_chunk(&id)?[..] != data {
                    return Err(bad("chunk content mismatch"));
                }
                Ok((id, false))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                publish(
                    &dir,
                    &id,
                    &crate::compression::encode(&self.key, &self.repo, data)?,
                )?;
                Ok((id, true))
            }
            Err(e) => Err(e),
        }
    }
    pub fn generation(&self, id: &str) -> io::Result<Generation> {
        let _guard = Reader::acquire(&self.root)?;
        self.generation_locked(id)
    }
    fn generation_locked(&self, id: &str) -> io::Result<Generation> {
        if !valid_id(id, 32) {
            return Err(bad("invalid generation id"));
        }
        let dir = self.root.join("commits");
        checked_meta(&dir)?;
        let data = crypt(crypto::open(
            &self.key,
            &self.repo,
            &bounded_read(&dir.join(id), MAX_BLOB)?,
        ))?;
        let g: Generation = json(serde_json::from_slice(&data))?;
        g.validate(id)?;
        Ok(g)
    }
    pub fn list(&self) -> io::Result<Vec<Summary>> {
        let _guard = Reader::acquire(&self.root)?;
        self.list_locked()
    }
    fn list_locked(&self) -> io::Result<Vec<Summary>> {
        let dir = self.root.join("commits");
        checked_meta(&dir)?;
        let mut out = Vec::new();
        for e in fs::read_dir(dir)? {
            let name = e?.file_name();
            let name = name.to_str().ok_or_else(|| bad("invalid commit name"))?;
            if name.starts_with(".pending-") {
                continue;
            }
            if out.len() >= MAX_GENERATIONS {
                return Err(bad("generation limit"));
            }
            out.push(self.generation_locked(name)?.summary());
        }
        out.sort_by(|a, b| (b.timestamp, &b.id).cmp(&(a.timestamp, &a.id)));
        Ok(out)
    }
    /// Exclusive diagnostic pass. Authenticates all committed generations and contents.
    /// Unreferenced and pending objects are reported, never deleted. No stale-lock bypass.
    pub fn audit(&self) -> io::Result<AuditReport> {
        let _lock = Writer::acquire(&self.root)?;
        let (summaries, retired) = self.all_commit_sets()?;
        let mut refs = BTreeSet::new();
        for (summary, is_retired) in summaries
            .iter()
            .map(|s| (s, false))
            .chain(retired.iter().map(|s| (s, true)))
        {
            let g = if is_retired {
                self.read_retired(&summary.id)?
            } else {
                self.generation_locked(&summary.id)?
            };
            for e in &g.entries {
                if !e.directory {
                    self.stream_file(e, io::sink())?;
                }
            }
            refs.extend(Self::referenced(&g));
            if refs.len() > 1_000_000 {
                return Err(bad("audit reference limit"));
            }
        }
        let mut report = AuditReport {
            generations: summaries.len(),
            retired_generations: retired.len(),
            referenced_objects: refs.len(),
            orphan_objects: 0,
            orphan_bytes: 0,
            pending_files: 0,
            unexpected_entries: 0,
        };
        let mut scanned = 0usize;
        for folder in ["objects", "commits"] {
            let dir = self.root.join(folder);
            checked_meta(&dir)?;
            for child in fs::read_dir(dir)? {
                scanned += 1;
                if scanned > 2_000_000 {
                    return Err(bad("audit scan limit"));
                }
                let child = child?;
                let name = child.file_name();
                let name = name
                    .to_str()
                    .ok_or_else(|| bad("non-Unicode repository entry"))?;
                let m = checked_meta(&child.path())?;
                if !m.is_file() {
                    report.unexpected_entries += 1;
                    continue;
                }
                if name.starts_with(".pending-") {
                    report.pending_files += 1;
                    continue;
                }
                if folder == "objects" {
                    if !valid_id(name, 64) {
                        report.unexpected_entries += 1;
                    } else if !refs.contains(name) {
                        report.orphan_objects += 1;
                        report.orphan_bytes = report
                            .orphan_bytes
                            .checked_add(m.len())
                            .ok_or_else(|| bad("audit byte count overflow"))?;
                    }
                }
            }
        }
        Ok(report)
    }
    /// Store a validated settings snapshot as an ordinary encrypted single-file generation.
    /// No plaintext temporary file, registry mutation, or change to the MR01 format.
    pub fn backup_settings(
        &self,
        snapshot: &crate::settings::Snapshot,
    ) -> io::Result<BackupReport> {
        snapshot.validate()?;
        if snapshot.values.is_empty() {
            return Err(bad("no supported settings captured"));
        }
        let data = Zeroizing::new(json(serde_json::to_vec(snapshot))?);
        if data.len() > 16384 {
            return Err(bad("settings snapshot exceeds limit"));
        }
        let _lock = Writer::acquire(&self.root)?;
        if self.list_locked()?.len() >= MAX_GENERATIONS {
            return Err(bad("generation limit"));
        }
        let id = hex::encode(crypt(crypto::random::<16>())?);
        let (chunk, new) = self.put_chunk(&data)?;
        let entry = Entry {
            path: vec![format!("migrasoft-settings-v{}.json", snapshot.schema)],
            directory: false,
            size: data.len() as u64,
            chunks: vec![chunk],
            digest: blake3::hash(&data).to_hex().to_string(),
            times: None,
            named_streams: vec![],
            permissions: None,
        };
        let g = Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id: id.clone(),
            timestamp: now()?,
            entries: vec![entry],
        };
        g.validate(&id)?;
        publish(
            &self.root.join("commits"),
            &id,
            &crypt(crypto::seal(
                &self.key,
                &self.repo,
                &json(serde_json::to_vec(&g))?,
            ))?,
        )?;
        Ok(BackupReport {
            generation: g.summary(),
            new_chunks: u64::from(new),
            reused_chunks: u64::from(!new),
        })
    }
    /// Only reads and validates an authenticated single-file settings generation.
    pub fn read_settings(&self, id: &str) -> io::Result<crate::settings::Snapshot> {
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        if g.entries.len() != 1 {
            return Err(bad("not a standalone settings generation"));
        }
        let e = &g.entries[0];
        if e.directory
            || e.path.len() != 1
            || !matches!(
                e.path[0].as_str(),
                "migrasoft-settings-v1.json"
                    | "migrasoft-settings-v2.json"
                    | "migrasoft-settings-v3.json"
            )
            || e.size > 16384
        {
            return Err(bad("not a bounded settings generation"));
        }
        let mut bytes = Zeroizing::new(Vec::new());
        self.stream_file(e, &mut *bytes)?;
        let snapshot: crate::settings::Snapshot = json(serde_json::from_slice(&bytes))?;
        if e.path[0] != format!("migrasoft-settings-v{}.json", snapshot.schema) {
            return Err(bad("settings filename/schema mismatch"));
        }
        snapshot.validate()?;
        Ok(snapshot)
    }
    /// Full scan with content deduplication. Not a point-in-time VSS snapshot.
    pub fn backup(&self, source: &Path) -> io::Result<BackupReport> {
        Ok(self.backup_mode(source, false, None)?.backup)
    }
    pub fn backup_with_permissions(
        &self,
        source: &Path,
        approved: bool,
    ) -> io::Result<BackupReport> {
        if !approved || !cfg!(windows) {
            return Err(bad(
                "Windows and explicit permission-capture consent required",
            ));
        }
        #[cfg(windows)]
        {
            let name = source.to_str().ok_or_else(|| bad("non-Unicode source"))?;
            if !crate::profile_map::valid_profile_path(name) || !migrasoft_winfs::local_drive(name)
            {
                return Err(bad("ordinary local drive folder required"));
            }
        }
        Ok(self.backup_mode(source, true, None)?.backup)
    }
    pub fn backup_incremental(
        &self,
        source: &Path,
        baseline: Option<&str>,
    ) -> io::Result<IncrementalBackup> {
        self.backup_mode(source, false, Some(baseline))
    }

    fn backup_mode(
        &self,
        source: &Path,
        permissions: bool,
        incremental: Option<Option<&str>>,
    ) -> io::Result<IncrementalBackup> {
        let source = existing_dir(source)?;
        capture_meta(&source)?;
        if within(&source, &self.root) || within(&self.root, &source) {
            return Err(bad("source and repository must be disjoint"));
        }
        let _lock = Writer::acquire(&self.root)?;
        if self.list_locked()?.len() >= MAX_GENERATIONS {
            return Err(bad("generation limit"));
        }
        let id = hex::encode(crypt(crypto::random::<16>())?);
        let mut g = Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id: id.clone(),
            timestamp: now()?,
            entries: Vec::new(),
        };
        let mut counts = (0u64, 0u64);
        let mut budget = CaptureBudget::new();
        let mut relative = Vec::new();
        #[cfg(windows)]
        if let Some(baseline) = incremental {
            let reference = baseline.map(|id| self.generation_locked(id)).transpose()?;
            budget.usn = usn_acceleration::Capture::begin(self, &source, reference).ok();
        }
        #[cfg(not(windows))]
        if let Some(Some(id)) = incremental {
            self.generation_locked(id)?;
        }
        if !permissions {
            budget.hard_links = Some(hard_links::Capture::default());
        }
        if permissions {
            let name = source
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| valid_component(n))
                .ok_or_else(|| bad("source root must be a named folder"))?;
            relative.push(name.to_owned());
            let (handle, descriptor) = acl_tree::open(&source, true)?;
            let times = timestamps::capture(&checked_meta(&source)?)?;
            let e = Entry {
                path: relative.clone(),
                directory: true,
                size: 0,
                chunks: vec![],
                digest: String::new(),
                times: times.clone(),
                named_streams: vec![],
                permissions: descriptor.clone(),
            };
            Self::budget(&e, &mut budget.manifest_bytes)?;
            g.entries.push(e);
            self.walk(
                &source,
                &mut relative,
                &mut g.entries,
                &mut counts,
                &mut budget,
                true,
            )?;
            acl_tree::recheck(&source, handle.as_ref(), descriptor.as_deref())?;
            if timestamps::capture(&checked_meta(&source)?)? != times {
                return Err(bad("source root metadata changed"));
            }
        } else {
            self.walk(
                &source,
                &mut relative,
                &mut g.entries,
                &mut counts,
                &mut budget,
                false,
            )?;
        }
        if let Some(links) = budget.hard_links {
            g.hard_links = links.finish(&source, &g.entries)?;
        }
        #[cfg(windows)]
        let mut reused = 0;
        #[cfg(not(windows))]
        let reused = 0;
        #[cfg(windows)]
        if let Some(usn) = budget.usn {
            reused = usn.reused;
            match usn.finish() {
                Ok(index) => g.usn_index = index,
                Err(_) => {
                    drop(_lock);
                    return self.backup_mode(&source, permissions, None);
                }
            }
        }
        g.validate(&id)?;
        let mut data = json(serde_json::to_vec(&g))?;
        if data.len() > crypto::MAX_OBJECT && g.usn_index.is_some() {
            // The optimization index must never cause an otherwise safe backup to fail.
            g.usn_index = None;
            data = json(serde_json::to_vec(&g))?;
        }
        if data.len() > crypto::MAX_OBJECT {
            return Err(bad("manifest exceeds experimental 4 MiB limit"));
        }
        publish(
            &self.root.join("commits"),
            &id,
            &crypt(crypto::seal(&self.key, &self.repo, &data))?,
        )?;
        Ok(IncrementalBackup {
            backup: BackupReport {
                generation: g.summary(),
                new_chunks: counts.0,
                reused_chunks: counts.1,
            },
            journal_available: g.usn_index.is_some() || reused > 0,
            files_reused_without_read: reused,
        })
    }
    fn walk(
        &self,
        dir: &Path,
        relative: &mut Vec<String>,
        entries: &mut Vec<Entry>,
        counts: &mut (u64, u64),
        budget: &mut CaptureBudget,
        permissions: bool,
    ) -> io::Result<()> {
        let before = capture_meta(dir)?.modified()?;
        // Keep every recursively opened parent directory guarded for the entire
        // walk. This narrows replacement/reparse races; it is not a VSS fence.
        #[cfg(windows)]
        let (directory_guard, directory_identity) = {
            let directory = migrasoft_winfs::open_directory_guard(dir)?;
            let (identity, streams) = migrasoft_winfs::inspect(&directory)?;
            check_capture_attributes(identity.attributes)?;
            if !directory.metadata()?.is_dir()
                || directory.metadata()?.modified()? != before
                || migrasoft_winfs::has_extra_streams(&streams)
            {
                return Err(bad("directory identity, metadata or streams changed"));
            }
            (directory, identity)
        };
        for child in fs::read_dir(dir)? {
            let child = child?;
            if entries.len() >= MAX_ENTRIES || relative.len() >= MAX_DEPTH {
                return Err(bad("entry or depth limit"));
            }
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| bad("non-Unicode filename"))?;
            if !valid_component(&name) {
                return Err(bad("unsupported filename"));
            }
            let path = child.path();
            let m = capture_meta(&path)?;
            relative.push(name);
            if m.is_dir() {
                let (handle, descriptor) = acl_tree::open(&path, permissions)?;
                let times = timestamps::capture(&m)?;
                let e = Entry {
                    path: relative.clone(),
                    directory: true,
                    size: 0,
                    chunks: vec![],
                    digest: String::new(),
                    times: times.clone(),
                    named_streams: vec![],
                    permissions: descriptor.clone(),
                };
                Self::budget(&e, &mut budget.manifest_bytes)?;
                entries.push(e);
                self.walk(&path, relative, entries, counts, budget, permissions)?;
                acl_tree::recheck(&path, handle.as_ref(), descriptor.as_deref())?;
                if times != timestamps::capture(&checked_meta(&path)?)? {
                    return Err(bad("directory timestamps changed during backup"));
                }
            } else if m.is_file() {
                budget.logical_bytes = budget
                    .logical_bytes
                    .checked_add(m.len())
                    .filter(|n| *n <= MAX_BYTES)
                    .ok_or_else(|| bad("backup size limit"))?;
                #[cfg(not(windows))]
                let mut f = File::open(&path)?;
                #[cfg(windows)]
                let (mut f, exclusive) = {
                    let guarded = budget.usn.as_ref().and_then(|usn| {
                        migrasoft_winfs::open_exclusive_content(&path)
                            .ok()
                            .filter(|file| usn.eligible_handle(file))
                    });
                    let exclusive = guarded.is_some();
                    let handle = match guarded {
                        Some(file) => file,
                        None => migrasoft_winfs::open_content(&path)?,
                    };

                    let (identity, streams) = migrasoft_winfs::inspect(&handle)?;
                    check_capture_attributes(identity.attributes)?;
                    streams::check_listing(&streams)?;
                    if identity.links > 1 && budget.hard_links.is_none() {
                        return Err(bad(
                            "Hard links are supported by ordinary folder backup only",
                        ));
                    }
                    let observed = handle.metadata()?;
                    if observed.len() != m.len() || observed.modified()? != m.modified()? {
                        return Err(bad("source changed before open"));
                    }
                    (handle, exclusive)
                };
                let link_stamp = hard_links::stamp(&f)?;
                if link_stamp.identity.count > 1 && budget.hard_links.is_none() {
                    return Err(bad(
                        "Hard links are supported by ordinary folder backup only",
                    ));
                }
                #[cfg(unix)]
                if link_stamp.identity != hard_links::identity_unix(&m)? {
                    return Err(bad("Source identity changed before backup"));
                }
                let descriptor = acl_tree::capture(&f, permissions)?;
                #[cfg(windows)]
                let initial_identity = migrasoft_winfs::inspect(&f)?.0;
                #[cfg(windows)]
                let allocation = if initial_identity.attributes & 0x200 != 0 {
                    Some(migrasoft_winfs::sparse_ranges(&f)?)
                } else {
                    None
                };
                #[cfg(not(windows))]
                let allocation: Option<Vec<[u64; 2]>> = None;
                #[cfg(windows)]
                let reuse = if let Some(usn) = &budget.usn {
                    let entry = Entry {
                        path: relative.clone(),
                        directory: false,
                        size: m.len(),
                        chunks: vec![],
                        digest: String::new(),
                        times: timestamps::capture(&m)?,
                        named_streams: vec![],
                        permissions: descriptor.clone(),
                    };
                    usn.reused_entry(&f, exclusive, &entry)
                        .filter(|previous| self.stream_file(previous, io::sink()).is_ok())
                } else {
                    None
                };
                #[cfg(not(windows))]
                let reuse: Option<Entry> = None;
                let used_usn = reuse.is_some();
                let (chunks, digest) = if let Some(previous) = reuse {
                    counts.1 += previous.chunks.len() as u64;
                    if counts.0 + counts.1 > MAX_CHUNK_REFS {
                        return Err(bad("experimental chunk reference limit"));
                    }
                    (previous.chunks, previous.digest)
                } else {
                    let mut buf =
                        Zeroizing::new(vec![0u8; m.len().min(crypto::MAX_OBJECT as u64) as usize]);
                    let mut chunks = Vec::new();
                    let mut hasher = blake3::Hasher::new();
                    let mut left = m.len();
                    while left > 0 {
                        if counts.0 + counts.1 >= MAX_CHUNK_REFS {
                            return Err(bad("experimental chunk reference limit"));
                        }
                        let n = left.min(crypto::MAX_OBJECT as u64) as usize;
                        f.read_exact(&mut buf[..n])?;
                        hasher.update(&buf[..n]);
                        let (id, new) = self.put_chunk(&buf[..n])?;
                        chunks.push(id);
                        if new {
                            counts.0 += 1;
                        } else {
                            counts.1 += 1;
                        }
                        left -= n as u64;
                    }
                    let mut extra = [0u8; 1];
                    if f.read(&mut extra)? != 0 {
                        return Err(bad("source grew during backup"));
                    }
                    (chunks, hasher.finalize().to_hex().to_string())
                };
                #[cfg(windows)]
                let named_streams = streams::capture(&path, &f)?;
                #[cfg(not(windows))]
                let named_streams = Vec::new();
                let after = capture_meta(&path)?;
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    check_capture_attributes(f.metadata()?.file_attributes())?;
                }
                if after.len() != m.len()
                    || after.modified()? != m.modified()?
                    || f.metadata()?.modified()? != m.modified()?
                {
                    return Err(bad("source changed during backup"));
                }
                let mut times = timestamps::capture(&m)?;
                if times != timestamps::capture(&f.metadata()?)?
                    || times != timestamps::capture(&after)?
                {
                    return Err(bad("source timestamps changed during backup"));
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    let reopened = migrasoft_winfs::open_metadata(&path, false)?;
                    if migrasoft_winfs::inspect(&f)?.0 != initial_identity
                        || migrasoft_winfs::inspect(&reopened)?.0 != initial_identity
                    {
                        return Err(bad("source file identity changed during capture"));
                    }
                    let initial = m.file_attributes() & 0x200 != 0;
                    if initial != allocation.is_some()
                        || initial != (after.file_attributes() & 0x200 != 0)
                        || initial != (f.metadata()?.file_attributes() & 0x200 != 0)
                    {
                        return Err(bad("source sparse state changed"));
                    }
                    if let Some(r) = &allocation
                        && migrasoft_winfs::sparse_ranges(&f)?.as_slice() != r.as_slice()
                    {
                        return Err(bad("source sparse allocation changed"));
                    }
                }
                if let Some(t) = &mut times {
                    t.sparse_ranges = allocation;
                }
                acl_tree::recheck(&path, Some(&f), descriptor.as_deref())?;
                let e = Entry {
                    path: relative.clone(),
                    directory: false,
                    size: m.len(),
                    chunks,
                    digest,
                    times,
                    named_streams,
                    permissions: descriptor,
                };
                if hard_links::stamp(&f)? != link_stamp {
                    return Err(bad(
                        "Link count or source file identity changed during backup",
                    ));
                }
                #[cfg(unix)]
                if link_stamp.identity != hard_links::identity_unix(&after)? {
                    return Err(bad("Source path identity changed during backup"));
                }
                if link_stamp.identity.count > 1 {
                    if !hard_links::supported(&e) {
                        return Err(bad("Unsupported hard-link group member"));
                    }
                    budget
                        .hard_links
                        .as_mut()
                        .ok_or_else(|| bad("Hard links are outside this backup scope"))?
                        .record(entries.len(), link_stamp)?;
                }
                #[cfg(windows)]
                if let Some(usn) = &mut budget.usn {
                    usn.record(&f, exclusive, used_usn, entries.len(), &e)?;
                }
                #[cfg(not(windows))]
                let _ = used_usn;
                if sparse::ranges(&e).is_some() {
                    self.stream_file(&e, io::sink())?;
                }
                budget.logical_bytes = budget
                    .logical_bytes
                    .checked_add(streams::validate(&e)?)
                    .filter(|n| *n <= MAX_BYTES)
                    .ok_or_else(|| bad("backup size limit"))?;
                Self::budget(&e, &mut budget.manifest_bytes)?;
                entries.push(e);
            } else {
                return Err(bad("special filesystem entry unsupported"));
            }
            relative.pop();
        }
        #[cfg(windows)]
        {
            let reopened = migrasoft_winfs::open_metadata(dir, false)?;
            let (after, listing) = migrasoft_winfs::inspect(&directory_guard)?;
            if after != directory_identity
                || migrasoft_winfs::inspect(&reopened)?.0 != directory_identity
                || migrasoft_winfs::has_extra_streams(&listing)
                || directory_guard.metadata()?.modified()? != before
            {
                return Err(bad("directory identity or metadata changed during backup"));
            }
        }
        if capture_meta(dir)?.modified()? != before {
            return Err(bad("directory changed during backup"));
        }
        Ok(())
    }
    fn budget(e: &Entry, budget: &mut usize) -> io::Result<()> {
        *budget = budget
            .checked_add(json(serde_json::to_vec(e))?.len() + 1)
            .filter(|n| *n <= crypto::MAX_OBJECT)
            .ok_or_else(|| bad("experimental manifest size limit"))?;
        Ok(())
    }
    fn stream_file(&self, e: &Entry, mut dest: impl Write) -> io::Result<()> {
        let mut left = e.size;
        let mut h = blake3::Hasher::new();
        for id in &e.chunks {
            let b = self.get_chunk(id)?;
            let n = left.min(crypto::MAX_OBJECT as u64);
            if b.len() as u64 != n {
                return Err(bad("invalid chunk size"));
            }
            if let Some(r) = sparse::ranges(e) {
                sparse::verify_chunk(r, e.size - left, &b)?;
            }
            h.update(&b);
            dest.write_all(&b)?;
            left -= n;
        }
        if left != 0 || h.finalize().to_hex().as_str() != e.digest.as_str() {
            return Err(bad("file digest mismatch"));
        }
        Ok(())
    }
    pub fn verify(&self, id: &str) -> io::Result<Summary> {
        let _guard = Reader::acquire(&self.root)?;
        self.verify_locked(id)
    }
    fn verify_locked(&self, id: &str) -> io::Result<Summary> {
        let g = self.generation_locked(id)?;
        self.verify_loaded(&g)?;
        Ok(g.summary())
    }
    fn verify_loaded(&self, g: &Generation) -> io::Result<()> {
        for e in &g.entries {
            if !e.directory {
                self.stream_file(e, io::sink())?;
            }
        }
        Ok(())
    }
    /// Restores ONLY to a new directory, never merges or overwrites existing files.
    /// Failure leaves a visibly incomplete folder; no automatic destructive cleanup.
    pub fn restore_new(&self, id: &str, destination: &Path) -> io::Result<Summary> {
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        let groups = hard_links::groups(&g);
        let entries: Vec<_> = g.entries.iter().collect();
        timestamps::preflight(g.entries.iter())?;
        let parent = existing_dir(
            destination
                .parent()
                .ok_or_else(|| bad("destination parent"))?,
        )?;
        if within(&parent, &self.root) {
            return Err(bad("destination inside repository"));
        }
        hard_links::check_destination(&parent, &entries, &groups)?;
        timestamps::check_storage_destination(&parent, entries.iter().copied())?;
        capacity::check_fresh(&parent, g.entries.iter())?;
        self.verify_loaded(&g)?;
        let marker_name = ".migrasoft-incomplete";
        if g.entries
            .iter()
            .any(|e| e.path[0].eq_ignore_ascii_case(marker_name))
        {
            return Err(bad("reserved restore marker conflict"));
        }
        let dest = new_dir(destination)?;
        let marker = dest.join(marker_name);
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)?;
        f.write_all(id.as_bytes())?;
        f.sync_all()?;
        drop(f);
        let mut output_links = hard_links::OutputLinks::default();
        for e in &g.entries {
            let p = dest.join(e.path.iter().collect::<PathBuf>());
            check_ancestors(p.parent().ok_or_else(|| bad("restore parent"))?)?;
            if e.directory {
                fs::create_dir(&p)?;
                timestamps::prepare_directory(&p, e, false)?;
                continue;
            }
            let group = groups.get(e.path.as_slice()).copied();
            if let Some(group) = group
                && output_links.create_alias(group, &p, e)?
            {
                continue;
            }
            let mut file = OpenOptions::new().write(true).create_new(true).open(&p)?;
            self.stream_file(e, &mut file)?;
            file.sync_all()?;
            drop(file);
            timestamps::prepare_file_storage(&p, e)?;
            streams::restore_new(&p, e)?;
            selective::file_matches(&p, e)?;
            if let Some(group) = group {
                output_links.observe(group, &p, selective::file_matches_identity(&p, e, None)?)?;
            }
        }
        output_links.verify()?;
        timestamps::finish_with_links(&dest, g.entries.iter(), false, &groups, &output_links)?;
        selective::verify_full_tree(&dest, &g, marker_name)?;
        if bounded_read(&marker, 32)? != id.as_bytes() {
            return Err(bad("restore marker changed; leave output untouched"));
        }
        fs::remove_file(marker)?;
        sync_dir(&dest)?;
        Ok(g.summary())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn manifest(entries: Vec<Entry>) -> Generation {
        Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id: "a".repeat(32),
            timestamp: 0,
            entries,
        }
    }
    fn directory(path: &[&str]) -> Entry {
        Entry {
            path: path.iter().map(|s| s.to_string()).collect(),
            directory: true,
            size: 0,
            chunks: vec![],
            digest: String::new(),
            times: None,
            named_streams: vec![],
            permissions: None,
        }
    }
    #[test]
    fn manifest_rejects_traversal_collision_missing_parent() {
        for entries in [
            vec![directory(&[".."])],
            vec![directory(&["CON"])],
            vec![directory(&["A"]), directory(&["a"])],
            vec![directory(&["missing", "child"])],
            vec![directory(&["file:stream"])],
        ] {
            let g = manifest(entries);
            assert!(g.validate(&g.id).is_err());
        }
    }
    #[test]
    fn manifest_accepts_parents_before_children() {
        let g = manifest(vec![directory(&["A"]), directory(&["A", "b"])]);
        assert!(g.validate(&g.id).is_ok());
    }
    #[test]
    fn manifest_rejects_bad_chunk_counts() {
        let e = Entry {
            path: vec!["file".into()],
            directory: false,
            size: 1,
            chunks: vec![],
            digest: "a".repeat(64),
            times: None,
            named_streams: vec![],
            permissions: None,
        };
        let g = manifest(vec![e]);
        assert!(g.validate(&g.id).is_err());
    }
    #[test]
    fn record_limits_before_allocation() {
        assert!(read_record(&mut &u32::MAX.to_be_bytes()[..], MAX_BLOB).is_err());
        assert!(read_record(&mut &[0, 0, 0, 2, 1][..], MAX_BLOB).is_err());
    }
    #[test]
    fn header_lengths_fail_closed() {
        for h in [
            vec![],
            vec![0; 140],
            vec![0; 141],
            vec![0; 245],
            vec![0; 246],
        ] {
            assert!(Repository::unlock_header(&h, b"unused", false).is_err());
        }
    }
}

#[cfg(test)]
mod capture_fidelity_tests {
    #[test]
    fn unsupported_storage_not_silently_downgraded() {
        for bits in [0x210, 0xa10, 0xa20] {
            assert!(super::check_capture_attributes(bits).is_err());
        }
        for bits in [0x200, 0x220, 0x800, 0x810, 0x820, 0x2027] {
            assert!(super::check_capture_attributes(bits).is_ok());
        }
    }
}

#[cfg(test)]
mod publication_tests {
    use super::*;

    #[test]
    fn failed_write_leaves_no_destination_or_staging_file() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().canonicalize().unwrap();
        let result = publish_file(&directory, "artifact", |file| {
            file.write_all(b"partial")?;
            Err(io::Error::other("injected write failure"))
        });
        assert!(result.is_err());
        assert!(fs::read_dir(&directory).unwrap().next().is_none());
    }

    #[test]
    fn publication_preserves_destination_created_while_staging() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().canonicalize().unwrap();
        let destination = directory.join("artifact");
        let result = publish_file(&directory, "artifact", |file| {
            file.write_all(b"new content")?;
            fs::write(&destination, b"existing content")
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"existing content");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    }
}
