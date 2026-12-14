//! Capture a reviewed set of user-created exports without interpreting or executing them.
use super::*;
use crate::developer::{
    Artifact, Bundle, Kind, MAX_FILES, MAX_RECORD, MAX_TOTAL, Preview, RECORD, Selection,
};
use sha2::{Digest, Sha256};

fn source_path(input: &str) -> io::Result<PathBuf> {
    let p = Path::new(input);
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(bad("absolute local artifact path required"));
    }
    #[cfg(windows)]
    if !migrasoft_winfs::local_drive(input) || !crate::profile_map::valid_profile_path(input) {
        return Err(bad("ordinary local artifact path required"));
    }
    check_ancestors(p)?;
    let p = fs::canonicalize(p)?;
    check_ancestors(&p)?;
    Ok(p)
}
/// Caller supplies trusted, quiescent vendor exports. No archive parsing or consistency claim.
/// The callback sees at most one 4 MiB chunk; on errors an uncommitted object may remain.
fn read_artifact(
    path: &Path,
    kind: Kind,
    limit: u64,
    mut consume: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Artifact> {
    check_ancestors(path)?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| kind.accepts(s))
        .ok_or_else(|| bad("unsupported developer export filename"))?
        .to_owned();
    let before = checked_meta(path)?;
    if !before.is_file() || before.len() == 0 || before.len() > limit {
        return Err(bad(
            "artifact is not an ordinary nonempty file within size limit",
        ));
    }
    #[cfg(windows)]
    let (mut f, identity) = {
        let f = migrasoft_winfs::open_content(path)?;
        let (id, list) = migrasoft_winfs::inspect(&f)?;
        if id.links != 1 || migrasoft_winfs::has_extra_streams(&list) {
            return Err(bad(
                "artifact has hard links or alternate streams; capture refused",
            ));
        }
        (f, id)
    };
    #[cfg(not(windows))]
    let mut f = File::open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if f.metadata()?.nlink() != 1
            || f.metadata()?.ino() != before.ino()
            || f.metadata()?.dev() != before.dev()
        {
            return Err(bad("artifact identity or hard link refused"));
        }
    }
    let opened = f.metadata()?;
    if !opened.is_file()
        || opened.len() != before.len()
        || opened.modified()? != before.modified()?
    {
        return Err(bad("artifact changed before reading"));
    }
    let mut remaining = before.len();
    let mut hash = Sha256::new();
    let mut buffer = Zeroizing::new(vec![0u8; crypto::MAX_OBJECT]);
    let mut first = true;
    while remaining > 0 {
        let n = remaining.min(crypto::MAX_OBJECT as u64) as usize;
        f.read_exact(&mut buffer[..n])?;
        if first && !kind.prefix_ok(&buffer[..n]) {
            return Err(bad("artifact format header mismatch"));
        }
        first = false;
        hash.update(&buffer[..n]);
        consume(&buffer[..n])?;
        remaining -= n as u64;
    }
    if f.read(&mut [0u8; 1])? != 0 {
        return Err(bad("artifact grew during capture"));
    }
    check_ancestors(path)?;
    let after = checked_meta(path)?;
    if !after.is_file()
        || after.len() != before.len()
        || after.modified()? != before.modified()?
        || f.metadata()?.modified()? != before.modified()?
    {
        return Err(bad("artifact changed during capture"));
    }
    #[cfg(windows)]
    {
        let other = migrasoft_winfs::open_metadata(path, false)?;
        let (id, list) = migrasoft_winfs::inspect(&other)?;
        if id != identity || migrasoft_winfs::has_extra_streams(&list) {
            return Err(bad("artifact identity or stream listing changed"));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if after.ino() != before.ino() || after.dev() != before.dev() || after.nlink() != 1 {
            return Err(bad("artifact identity changed"));
        }
    }
    Ok(Artifact {
        kind,
        filename: name,
        size: before.len(),
        sha256: hex::encode(hash.finalize()),
    })
}

impl Repository {
    fn developer_sources(&self, selections: &[Selection]) -> io::Result<Vec<PathBuf>> {
        if selections.is_empty() || selections.len() > MAX_FILES {
            return Err(bad("select one to eight exports"));
        }
        let mut paths = Vec::with_capacity(selections.len());
        let mut names = HashSet::new();
        let mut total = 0u64;
        for s in selections {
            let path = source_path(&s.source)?;
            if within(&path, &self.root) {
                return Err(bad("artifact inside repository refused"));
            }
            let name = path
                .file_name()
                .and_then(|x| x.to_str())
                .filter(|x| s.kind.accepts(x))
                .ok_or_else(|| bad("unsupported export filename"))?;
            if !names.insert(name.to_uppercase()) {
                return Err(bad("duplicate or case-colliding export filename"));
            }
            let m = checked_meta(&path)?;
            if !m.is_file() || m.len() == 0 {
                return Err(bad("ordinary nonempty export required"));
            }
            total = total
                .checked_add(m.len())
                .filter(|n| *n <= MAX_TOTAL)
                .ok_or_else(|| bad("developer bundle size limit"))?;
            paths.push(path);
        }
        Ok(paths)
    }
    fn developer_approval(&self, bundle: &Bundle, sources: &[String]) -> io::Result<String> {
        let encoded = json(serde_json::to_vec(&(
            "developer-v1",
            &self.root,
            bundle,
            sources,
        )))?;
        Ok(blake3::keyed_hash(&self.key, &encoded).to_hex().to_string())
    }
    pub fn preview_developer(&self, selections: &[Selection]) -> io::Result<Preview> {
        let _guard = Reader::acquire(&self.root)?;
        let paths = self.developer_sources(selections)?;
        let mut bundle = Bundle {
            schema: 1,
            artifacts: vec![],
        };
        let mut sources = Vec::new();
        let mut remaining = MAX_TOTAL;
        for (s, p) in selections.iter().zip(paths) {
            let a = read_artifact(&p, s.kind, remaining, |_| Ok(()))?;
            remaining -= a.size;
            bundle.artifacts.push(a);
            sources.push(
                p.to_str()
                    .ok_or_else(|| bad("non-Unicode artifact path"))?
                    .to_owned(),
            );
        }
        bundle.validate()?;
        let approval = self.developer_approval(&bundle, &sources)?;
        Ok(Preview {
            bundle,
            sources,
            approval,
        })
    }
    pub fn capture_developer(
        &self,
        selections: &[Selection],
        expected: &Bundle,
        approval: &str,
        approved: bool,
    ) -> io::Result<BackupReport> {
        if !approved {
            return Err(bad("explicit capture consent required"));
        }
        expected.validate()?;
        let _guard = Writer::acquire(&self.root)?;
        let paths = self.developer_sources(selections)?;
        let sources = paths
            .iter()
            .map(|p| {
                p.to_str()
                    .map(str::to_owned)
                    .ok_or_else(|| bad("non-Unicode artifact path"))
            })
            .collect::<io::Result<Vec<_>>>()?;
        if expected.artifacts.len() != selections.len()
            || approval != self.developer_approval(expected, &sources)?
            || selections
                .iter()
                .zip(&expected.artifacts)
                .any(|(s, a)| s.kind != a.kind)
        {
            return Err(bad("developer export preview not approved or changed"));
        }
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
            entries: vec![],
        };
        let (mut fresh, mut reused) = (0u64, 0u64);
        for ((s, p), a) in selections.iter().zip(paths).zip(&expected.artifacts) {
            let mut chunks = vec![];
            let mut digest = blake3::Hasher::new();
            let observed = read_artifact(&p, s.kind, a.size, |data| {
                if fresh + reused >= MAX_CHUNK_REFS {
                    return Err(bad("chunk reference limit"));
                }
                digest.update(data);
                let (c, new) = self.put_chunk(data)?;
                chunks.push(c);
                fresh += u64::from(new);
                reused += u64::from(!new);
                Ok(())
            })?;
            if &observed != a {
                return Err(bad(
                    "export differs from approved preview; no generation committed",
                ));
            }
            g.entries.push(Entry {
                path: vec![a.filename.clone()],
                directory: false,
                size: a.size,
                chunks,
                digest: digest.finalize().to_hex().to_string(),
                times: None,
                named_streams: vec![],
                permissions: None,
            });
        }
        let record = Zeroizing::new(json(serde_json::to_vec(expected))?);
        if record.len() > MAX_RECORD {
            return Err(bad("developer record too large"));
        }
        let (c, new) = self.put_chunk(&record)?;
        fresh += u64::from(new);
        reused += u64::from(!new);
        g.entries.insert(
            0,
            Entry {
                path: vec![RECORD.into()],
                directory: false,
                size: record.len() as u64,
                chunks: vec![c],
                digest: blake3::hash(&record).to_hex().to_string(),
                times: None,
                named_streams: vec![],
                permissions: None,
            },
        );
        g.validate(&id)?;
        let bytes = json(serde_json::to_vec(&g))?;
        if bytes.len() > crypto::MAX_OBJECT {
            return Err(bad("manifest size limit"));
        }
        publish(
            &self.root.join("commits"),
            &id,
            &crypt(crypto::seal(&self.key, &self.repo, &bytes))?,
        )?;
        Ok(BackupReport {
            generation: g.summary(),
            new_chunks: fresh,
            reused_chunks: reused,
        })
    }
    pub fn inspect_developer(&self, id: &str) -> io::Result<Bundle> {
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        let record = g
            .entries
            .first()
            .filter(|e| {
                !e.directory
                    && e.path.len() == 1
                    && e.path[0] == RECORD
                    && e.size <= MAX_RECORD as u64
                    && e.permissions.is_none()
                    && e.named_streams.is_empty()
            })
            .ok_or_else(|| bad("not a developer export generation"))?;
        let mut bytes = Zeroizing::new(Vec::new());
        self.stream_file(record, &mut *bytes)?;
        let bundle: Bundle = json(serde_json::from_slice(&bytes))?;
        bundle.validate()?;
        if g.entries.len() != bundle.artifacts.len() + 1 {
            return Err(bad("developer bundle entry count mismatch"));
        }
        for (e, a) in g.entries[1..].iter().zip(&bundle.artifacts) {
            if e.directory
                || e.path.len() != 1
                || e.path[0] != a.filename
                || e.size != a.size
                || e.permissions.is_some()
                || !e.named_streams.is_empty()
            {
                return Err(bad("developer bundle manifest mismatch"));
            }
            let mut check = Check {
                kind: a.kind,
                first: true,
                hash: Sha256::new(),
            };
            self.stream_file(e, &mut check)?;
            if check.first || hex::encode(check.hash.finalize()) != a.sha256 {
                return Err(bad("developer export SHA-256 mismatch"));
            }
        }
        Ok(bundle)
    }
    /// Manual review only; never invokes the vendor tools or writes to an existing directory.
    pub fn stage_developer(
        &self,
        id: &str,
        destination: &Path,
        approved: bool,
    ) -> io::Result<Summary> {
        if !approved {
            return Err(bad("explicit staging consent required"));
        }
        #[cfg(windows)]
        if !destination
            .to_str()
            .is_some_and(migrasoft_winfs::local_drive)
        {
            return Err(bad("local review directory required"));
        }
        let bundle = self.inspect_developer(id)?;
        let summary = self.restore_new(id, destination)?;
        for a in &bundle.artifacts {
            if &read_artifact(&destination.join(&a.filename), a.kind, a.size, |_| Ok(()))? != a {
                return Err(bad("review artifact verification failed; do not import"));
            }
        }
        Ok(summary)
    }
}
struct Check {
    kind: Kind,
    first: bool,
    hash: Sha256,
}
impl Write for Check {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.first && !b.is_empty() {
            if !self.kind.prefix_ok(b) {
                return Err(bad("developer artifact prefix mismatch"));
            }
            self.first = false;
        }
        self.hash.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Repository, Vec<Selection>) {
        let t = tempfile::tempdir().unwrap();
        let (r, _) =
            Repository::create(&t.path().join("repo"), b"test-password-123", false).unwrap();
        let mut selections = vec![];
        for (name, kind, data) in [
            (
                "project.bundle",
                Kind::GitBundle,
                b"# v2 git bundle\nfixture".as_slice(),
            ),
            ("db.dump", Kind::PostgresDump, b"PGDMPfixture".as_slice()),
        ] {
            let p = t.path().join(name);
            fs::write(&p, data).unwrap();
            selections.push(Selection {
                kind,
                source: p.to_str().unwrap().into(),
            });
        }
        (t, r, selections)
    }
    #[test]
    fn developer_archive_roundtrip() {
        let (t, r, s) = fixture();
        let p = r.preview_developer(&s).unwrap();
        let b = r
            .capture_developer(&s, &p.bundle, &p.approval, true)
            .unwrap();
        assert_eq!(r.inspect_developer(&b.generation.id).unwrap(), p.bundle);
        let a = t.path().join("dev.migra");
        r.export(&b.generation.id, &a).unwrap();
        let imported = t.path().join("imported");
        Repository::import(&a, &imported, b"test-password-123", false).unwrap();
        let r = Repository::open(&imported, b"test-password-123", false).unwrap();
        let out = t.path().join("review");
        assert!(r.stage_developer(&b.generation.id, &out, false).is_err());
        assert!(!out.exists());
        r.stage_developer(&b.generation.id, &out, true).unwrap();
        assert_eq!(fs::read(out.join("db.dump")).unwrap(), b"PGDMPfixture");
        assert!(r.stage_developer(&b.generation.id, &out, true).is_err());
    }
    #[test]
    fn changed_data_and_consent_rejected() {
        let (_t, r, s) = fixture();
        let p = r.preview_developer(&s).unwrap();
        assert!(
            r.capture_developer(&s, &p.bundle, &p.approval, false)
                .is_err()
        );
        assert!(r.capture_developer(&s, &p.bundle, "bad", true).is_err());
        fs::write(&s[1].source, b"PGDMPchanged").unwrap();
        assert!(
            r.capture_developer(&s, &p.bundle, &p.approval, true)
                .is_err()
        );
        assert!(r.list().unwrap().is_empty());
    }
    #[test]
    fn multi_chunk_dedup_and_same_size_change() {
        let (t, r, _) = fixture();
        let path = t.path().join("large.tar");
        let mut data = vec![7u8; crypto::MAX_OBJECT + 23];
        fs::write(&path, &data).unwrap();
        let s = vec![Selection {
            kind: Kind::DockerImages,
            source: path.to_str().unwrap().into(),
        }];
        let p = r.preview_developer(&s).unwrap();
        let first = r
            .capture_developer(&s, &p.bundle, &p.approval, true)
            .unwrap();
        let second = r
            .capture_developer(&s, &p.bundle, &p.approval, true)
            .unwrap();
        assert_eq!(first.new_chunks, 3);
        assert_eq!(second.new_chunks, 0);
        assert_eq!(second.reused_chunks, 3);
        data[crypto::MAX_OBJECT] = 8;
        fs::write(&path, &data).unwrap();
        assert!(
            r.capture_developer(&s, &p.bundle, &p.approval, true)
                .is_err()
        );
        assert_eq!(r.list().unwrap().len(), 2);
    }
    #[test]
    fn duplicate_and_wrong_header_rejected() {
        let (_t, r, mut s) = fixture();
        s.push(s[0].clone());
        assert!(r.preview_developer(&s).is_err());
        s.pop();
        fs::write(&s[1].source, b"not a dump").unwrap();
        assert!(r.preview_developer(&s).is_err());
    }
}
