//! Bounded application data capture. No plaintext staging, install or live profile writes.
use super::*;
use crate::app_migration::{MAX_SNAPSHOT, SNAPSHOT_NAME, Snapshot};
const VSCODE_FILES: [&str; 2] = ["settings.json", "keybindings.json"];
const MAX_CONFIG: usize = 512 * 1024;
impl Repository {
    pub(super) fn commit_app_data(
        &self,
        files: Vec<(String, Zeroizing<Vec<u8>>)>,
    ) -> io::Result<BackupReport> {
        let lock = Writer::acquire(&self.root)?;
        self.commit_app_data_locked(&lock, files)
    }

    pub(super) fn commit_app_data_locked(
        &self,
        _lock: &Writer,
        files: Vec<(String, Zeroizing<Vec<u8>>)>,
    ) -> io::Result<BackupReport> {
        if files.is_empty() || files.len() > 2 {
            return Err(bad("select at least one supported file"));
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
        let mut new_chunks = 0;
        let mut reused_chunks = 0;
        for (name, data) in files {
            let mut chunks = vec![];
            if !data.is_empty() {
                let (chunk, new) = self.put_chunk(&data)?;
                chunks.push(chunk);
                new_chunks += u64::from(new);
                reused_chunks += u64::from(!new);
            }
            g.entries.push(Entry {
                path: vec![name],
                directory: false,
                size: data.len() as u64,
                chunks,
                digest: blake3::hash(&data).to_hex().to_string(),
                times: None,
                named_streams: vec![],
                permissions: None,
            });
        }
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
            new_chunks,
            reused_chunks,
        })
    }
    pub fn backup_app_inventory(&self, snapshot: &Snapshot) -> io::Result<BackupReport> {
        snapshot.validate()?;
        let data = Zeroizing::new(json(serde_json::to_vec(snapshot))?);
        if data.len() > MAX_SNAPSHOT {
            return Err(bad("application snapshot size limit"));
        }
        self.commit_app_data(vec![(SNAPSHOT_NAME.into(), data)])
    }
    #[cfg(windows)]
    pub(crate) fn catalog_approval(&self, reviewed: &[u8]) -> io::Result<String> {
        let mut hash = blake3::Hasher::new_keyed(&self.key);
        hash.update(b"Migrasoft offline MSI catalog approval v1\0");
        hash.update(&self.repo);
        hash.update(reviewed);
        Ok(hash.finalize().to_hex().to_string())
    }

    pub fn read_app_inventory(&self, id: &str) -> io::Result<Snapshot> {
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        if g.entries.len() != 1 {
            return Err(bad("not an application inventory generation"));
        }
        let e = &g.entries[0];
        if e.directory
            || e.path.len() != 1
            || e.path[0] != SNAPSHOT_NAME
            || e.size > MAX_SNAPSHOT as u64
        {
            return Err(bad("not an application inventory generation"));
        }
        let mut bytes = Zeroizing::new(Vec::new());
        self.stream_file(e, &mut *bytes)?;
        let snapshot: Snapshot = json(serde_json::from_slice(&bytes))?;
        snapshot.validate()?;
        Ok(snapshot)
    }
    /// A standalone permissions snapshot, separate from the file contents. Never applies it.
    pub fn backup_permissions(&self, source: &Path, approved: bool) -> io::Result<BackupReport> {
        if !approved {
            return Err(bad("explicit permission snapshot consent required"));
        }
        let snapshot = crate::permissions::capture(source)?;
        self.store_permissions(&snapshot)
    }
    fn store_permissions(
        &self,
        snapshot: &crate::permissions::Snapshot,
    ) -> io::Result<BackupReport> {
        snapshot.validate()?;
        let data = Zeroizing::new(json(serde_json::to_vec(snapshot))?);
        if data.len() > crate::permissions::MAX_SNAPSHOT {
            return Err(bad("permissions snapshot size limit"));
        }
        self.commit_app_data(vec![(crate::permissions::SNAPSHOT_NAME.into(), data)])
    }
    pub fn read_permissions(&self, id: &str) -> io::Result<crate::permissions::Snapshot> {
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        if g.entries.len() != 1 {
            return Err(bad("not a permissions snapshot generation"));
        }
        let e = &g.entries[0];
        if e.directory
            || e.path.len() != 1
            || e.path[0] != crate::permissions::SNAPSHOT_NAME
            || e.size > crate::permissions::MAX_SNAPSHOT as u64
            || !e.named_streams.is_empty()
        {
            return Err(bad("not a permissions snapshot generation"));
        }
        let mut data = Zeroizing::new(Vec::new());
        self.stream_file(e, &mut *data)?;
        let snapshot: crate::permissions::Snapshot = json(serde_json::from_slice(&data))?;
        snapshot.validate()?;
        Ok(snapshot)
    }
    /// Caller chooses a trusted, inactive VS Code User directory and explicit file selection.
    /// Contents may contain secrets or executable preferences. Never interpret or apply them.
    pub fn backup_vscode(
        &self,
        source: &Path,
        selected: &[String],
        approved: bool,
    ) -> io::Result<BackupReport> {
        if !approved || selected.is_empty() || selected.len() > VSCODE_FILES.len() {
            return Err(bad("explicit selection and consent required"));
        }
        let names: BTreeSet<_> = selected.iter().map(String::as_str).collect();
        if names.len() != selected.len() || names.iter().any(|n| !VSCODE_FILES.contains(n)) {
            return Err(bad("unsupported or duplicate VS Code file"));
        }
        let source = existing_dir(source)?;
        if within(&source, &self.root) || within(&self.root, &source) {
            return Err(bad("source and repository must be disjoint"));
        }
        let mut files = vec![];
        for name in names {
            let path = source.join(name);
            check_ancestors(&path)?;
            let before = checked_meta(&path)?;
            if !before.is_file() || before.len() > MAX_CONFIG as u64 {
                return Err(bad("unsupported VS Code configuration file or size"));
            }
            #[cfg(windows)]
            let file = {
                let f = migrasoft_winfs::open_content(&path)?;
                let (id, streams) = migrasoft_winfs::inspect(&f)?;
                if id.links != 1 || migrasoft_winfs::has_extra_streams(&streams) {
                    return Err(bad("unsupported VS Code stream or hard link"));
                }
                f
            };
            #[cfg(not(windows))]
            let file = File::open(&path)?;
            let opened = file.metadata()?;
            if opened.len() != before.len() || opened.modified()? != before.modified()? {
                return Err(bad("configuration changed before read"));
            }
            let mut bytes = Zeroizing::new(Vec::new());
            (&file)
                .take(MAX_CONFIG as u64 + 1)
                .read_to_end(&mut bytes)?;
            let after = checked_meta(&path)?;
            if bytes.len() as u64 != before.len()
                || after.len() != before.len()
                || after.modified()? != before.modified()?
                || file.metadata()?.modified()? != before.modified()?
            {
                return Err(bad("configuration changed during read"));
            }
            files.push((name.to_string(), bytes));
        }
        self.commit_app_data(files)
    }
}

#[cfg(test)]
mod permissions_tests {
    use super::*;
    #[test]
    fn encrypted_permissions_archive_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo");
        let password = b"example-test-password";
        let (repo, _) = Repository::create(&root, password, false).unwrap();
        let snapshot = crate::permissions::tests::snapshot();
        let r = repo.store_permissions(&snapshot).unwrap();
        let loaded = repo.read_permissions(&r.generation.id).unwrap();
        assert_eq!(loaded.descriptor_hex, snapshot.descriptor_hex);
        let archive = temp.path().join("permissions.migra");
        repo.export(&r.generation.id, &archive).unwrap();
        let dest = temp.path().join("imported");
        Repository::import(&archive, &dest, password, false).unwrap();
        let imported = Repository::open(&dest, password, false).unwrap();
        let saved = imported.read_permissions(&r.generation.id).unwrap();
        assert_eq!(saved.descriptor_hex, snapshot.descriptor_hex);
        assert_eq!(
            crate::permissions::preview(&saved, &[]).unwrap().unresolved,
            1
        );
    }
}
