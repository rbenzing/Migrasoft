//! Reversible retirement and explicitly approved retired-manifest purge. Never deletes chunks.
//! Requires a trusted local repository and cooperating current-version processes.
use super::*;

#[derive(Debug, Serialize)]
pub struct RetentionPreview {
    pub active: Vec<Summary>,
    pub retired: Vec<Summary>,
    pub suggested_retire: Vec<String>,
    pub plan_id: String,
    pub keep_latest: usize,
}

impl Repository {
    fn retired_dir(&self) -> io::Result<Option<PathBuf>> {
        let dir = self.root.join("retired");
        match fs::symlink_metadata(&dir) {
            Ok(_) => {
                if !checked_meta(&dir)?.is_dir() {
                    return Err(bad("invalid retired directory"));
                }
                Ok(Some(dir))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn generation_in(&self, dir: &Path, id: &str) -> io::Result<Generation> {
        if !valid_id(id, 32) {
            return Err(bad("invalid generation id"));
        }
        if !checked_meta(dir)?.is_dir() {
            return Err(bad("invalid commit directory"));
        }
        let data = crypt(crypto::open(
            &self.key,
            &self.repo,
            &bounded_read(&dir.join(id), MAX_BLOB)?,
        ))?;
        let g: Generation = json(serde_json::from_slice(&data))?;
        g.validate(id)?;
        Ok(g)
    }
    fn retired_list(&self) -> io::Result<Vec<Summary>> {
        let mut out = Vec::new();
        if let Some(dir) = self.retired_dir()? {
            for e in fs::read_dir(&dir)? {
                let name = e?.file_name();
                let name = name
                    .to_str()
                    .ok_or_else(|| bad("invalid retired commit name"))?;
                if out.len() >= MAX_GENERATIONS {
                    return Err(bad("retired generation limit"));
                }
                out.push(self.generation_in(&dir, name)?.summary());
            }
        }
        out.sort_by(|a, b| (b.timestamp, &b.id).cmp(&(a.timestamp, &a.id)));
        Ok(out)
    }
    pub(super) fn all_commit_sets(&self) -> io::Result<(Vec<Summary>, Vec<Summary>)> {
        let active = self.list_locked()?;
        let retired = self.retired_list()?;
        let ids: HashSet<&str> = active.iter().map(|g| g.id.as_str()).collect();
        if retired.iter().any(|g| ids.contains(g.id.as_str())) {
            return Err(bad(
                "duplicate active/retired generation; manual recovery required",
            ));
        }
        Ok((active, retired))
    }
    pub(super) fn read_retired(&self, id: &str) -> io::Result<Generation> {
        let dir = self
            .retired_dir()?
            .ok_or_else(|| bad("retired directory missing"))?;
        self.generation_in(&dir, id)
    }
    fn retention_locked(&self, keep_latest: usize) -> io::Result<RetentionPreview> {
        if !(1..=MAX_GENERATIONS).contains(&keep_latest) {
            return Err(bad("keep-latest must be 1..10000"));
        }
        let (active, retired) = self.all_commit_sets()?;
        // Bind approval to repository, policy, and the exact authenticated commit bytes.
        let mut h = blake3::Hasher::new_keyed(&self.key);
        h.update(b"Migrasoft retention preview v1\0");
        h.update(&self.repo);
        h.update(&(keep_latest as u64).to_be_bytes());
        for (label, dir, rows) in [
            (b'A', self.root.join("commits"), &active),
            (b'R', self.root.join("retired"), &retired),
        ] {
            h.update(&[label]);
            h.update(&(rows.len() as u64).to_be_bytes());
            for row in rows {
                h.update(row.id.as_bytes());
                h.update(blake3::hash(&bounded_read(&dir.join(&row.id), MAX_BLOB)?).as_bytes());
            }
        }
        let suggested_retire = active
            .iter()
            .skip(keep_latest)
            .map(|g| g.id.clone())
            .collect();
        Ok(RetentionPreview {
            active,
            retired,
            suggested_retire,
            plan_id: h.finalize().to_hex().to_string(),
            keep_latest,
        })
    }
    pub fn preview_retention(&self, keep_latest: usize) -> io::Result<RetentionPreview> {
        let _lock = Reader::acquire(&self.root)?;
        self.retention_locked(keep_latest)
    }
    /// Change exactly one generation's visibility. A retirement must be a policy candidate;
    /// reactivation is always allowed for a verified retired generation. Never deletes chunks.
    pub fn change_retention(
        &self,
        keep_latest: usize,
        id: &str,
        reactivate: bool,
        approval: &str,
    ) -> io::Result<RetentionPreview> {
        if !valid_id(id, 32) {
            return Err(bad("invalid generation id"));
        }
        let _lock = Writer::acquire(&self.root)?;
        let plan = self.retention_locked(keep_latest)?;
        if plan.plan_id != approval {
            return Err(bad("retention preview changed; refresh and approve again"));
        }
        let g = if reactivate {
            if !plan.retired.iter().any(|r| r.id == id) || plan.active.len() >= MAX_GENERATIONS {
                return Err(bad("not eligible for reactivation"));
            }
            self.read_retired(id)?
        } else {
            if !plan.suggested_retire.iter().any(|r| r == id)
                || plan.retired.len() >= MAX_GENERATIONS
            {
                return Err(bad("not eligible for retirement"));
            }
            self.generation_locked(id)?
        };
        for e in &g.entries {
            if !e.directory {
                self.stream_file(e, io::sink())?;
            }
        }
        let retired = match self.retired_dir()? {
            Some(dir) => dir,
            None => {
                let dir = self.root.join("retired");
                fs::create_dir(&dir)?;
                sync_dir(&self.root)?;
                dir
            }
        };
        let active = self.root.join("commits");
        let (from, to) = if reactivate {
            (&retired, &active)
        } else {
            (&active, &retired)
        };
        let dest = to.join(id);
        match fs::symlink_metadata(&dest) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_) => return Err(bad("destination commit exists")),
        }
        // Same repository rename, no content rewrite. External concurrent mutation is unsupported.
        fs::rename(from.join(id), &dest)?;
        sync_dir(to)?;
        sync_dir(from)?;
        self.retention_locked(keep_latest)
    }
}

/// Purge removes one authenticated retired manifest, not any data object. A fresh,
/// separate orphan-cleanup preview is required to reclaim unreferenced content.
#[derive(Debug, Serialize)]
pub struct RetiredPurgePreview {
    pub generation: Summary,
    pub plan_id: String,
    pub active_remaining: usize,
    pub retired_remaining: usize,
    pub manifest_bytes: u64,
    pub newly_unreferenced_objects: usize,
    pub newly_unreferenced_bytes: u64,
}
#[derive(Debug, Serialize)]
pub struct RetiredPurgeReport {
    pub generation_id: String,
    pub manifest_bytes: u64,
    pub active_remaining: usize,
    pub retired_remaining: usize,
}

impl Repository {
    /// Export directly without changing the retirement state. The portable archive
    /// is independently importable using the original repository secret.
    pub fn export_retired(&self, id: &str, destination: &Path) -> io::Result<Summary> {
        let _guard = Reader::acquire(&self.root)?;
        let (_, retired) = self.all_commit_sets()?;
        if !retired.iter().any(|g| g.id == id) {
            return Err(bad("retired generation not found"));
        }
        let dir = self
            .retired_dir()?
            .ok_or_else(|| bad("retired directory missing"))?;
        let g = self.generation_in(&dir, id)?;
        self.export_loaded(&g, &dir, destination)
    }
    fn retired_purge_locked(&self, id: &str) -> io::Result<RetiredPurgePreview> {
        if !valid_id(id, 32) {
            return Err(bad("invalid generation id"));
        }
        let (active, retired) = self.all_commit_sets()?;
        if active.is_empty() {
            return Err(bad("at least one active generation must remain"));
        }
        let target = retired
            .iter()
            .find(|g| g.id == id)
            .ok_or_else(|| bad("only a retired generation may be purged"))?;
        let dir = self
            .retired_dir()?
            .ok_or_else(|| bad("retired directory missing"))?;
        let commit = self.root.join("commits");
        // Check both exact directories, including pending manifests that list_locked skips.
        let mut h = blake3::Hasher::new_keyed(&self.key);
        h.update(b"Migrasoft retired manifest purge v1\0");
        h.update(&self.repo);
        let root = self
            .root
            .to_str()
            .ok_or_else(|| bad("non-Unicode repository path"))?;
        h.update(&(root.len() as u64).to_be_bytes());
        h.update(root.as_bytes());
        h.update(id.as_bytes());
        let mut surviving = BTreeSet::new();
        let mut target_refs = BTreeSet::new();
        let mut manifest_bytes = 0u64;
        for (tag, path, rows) in [(b'A', &commit, &active), (b'R', &dir, &retired)] {
            let mut count = 0usize;
            for item in fs::read_dir(path)? {
                let item = item?;
                count += 1;
                let name = item.file_name();
                let n = name.to_str().ok_or_else(|| bad("non-Unicode commit"))?;
                if count > MAX_GENERATIONS
                    || !valid_id(n, 32)
                    || !checked_meta(&item.path())?.is_file()
                {
                    return Err(bad(
                        "unexpected or incomplete commit; investigate before purge",
                    ));
                }
            }
            if count != rows.len() {
                return Err(bad("commit set changed"));
            }
            h.update(&[tag]);
            h.update(&(rows.len() as u64).to_be_bytes());
            for row in rows {
                let g = self.generation_in(path, &row.id)?;
                self.verify_loaded(&g)?;
                let blob = bounded_read(&path.join(&row.id), MAX_BLOB)?;
                h.update(row.id.as_bytes());
                h.update(blake3::hash(&blob).as_bytes());
                if tag == b'R' && row.id == id {
                    target_refs = Self::referenced(&g);
                    manifest_bytes = blob.len() as u64;
                } else {
                    surviving.extend(Self::referenced(&g));
                    if surviving.len() > 1_000_000 {
                        return Err(bad("purge reference limit"));
                    }
                }
            }
        }
        let mut newly_unreferenced_objects = 0usize;
        let mut newly_unreferenced_bytes = 0u64;
        for oid in target_refs.difference(&surviving) {
            let blob = self.read_chunk_blob(oid)?;
            self.decode_chunk(oid, &blob)?;
            h.update(oid.as_bytes());
            h.update(blake3::hash(&blob).as_bytes());
            newly_unreferenced_objects += 1;
            newly_unreferenced_bytes = newly_unreferenced_bytes
                .checked_add(blob.len() as u64)
                .ok_or_else(|| bad("purge size overflow"))?;
        }
        Ok(RetiredPurgePreview {
            generation: target.clone(),
            plan_id: h.finalize().to_hex().to_string(),
            active_remaining: active.len(),
            retired_remaining: retired.len() - 1,
            manifest_bytes,
            newly_unreferenced_objects,
            newly_unreferenced_bytes,
        })
    }
    pub fn preview_retired_purge(&self, id: &str) -> io::Result<RetiredPurgePreview> {
        let _guard = Reader::acquire(&self.root)?;
        self.retired_purge_locked(id)
    }
    /// Local, trusted, quiescent repository only. Do not call during manifest
    /// recovery. A sync failure may mean the manifest is already absent: re-open
    /// and inspect the actual state, never retry an old approval.
    pub fn purge_retired(
        &self,
        id: &str,
        approval: &str,
        typed_id: &str,
    ) -> io::Result<RetiredPurgeReport> {
        if typed_id != id {
            return Err(bad(
                "type the full retired generation id to confirm permanent deletion",
            ));
        }
        let _guard = Writer::acquire(&self.root)?;
        let plan = self.retired_purge_locked(id)?;
        if plan.plan_id != approval {
            return Err(bad("purge plan changed; preview and approve again"));
        }
        let dir = self
            .retired_dir()?
            .ok_or_else(|| bad("retired directory missing"))?;
        fs::remove_file(dir.join(id))?;
        sync_dir(&dir)?;
        Ok(RetiredPurgeReport {
            generation_id: id.to_string(),
            manifest_bytes: plan.manifest_bytes,
            active_remaining: plan.active_remaining,
            retired_remaining: plan.retired_remaining,
        })
    }
}
