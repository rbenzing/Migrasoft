//! Reconcile uncommitted repository stages under the normal repository lock.
use super::*;
use std::collections::BTreeMap;

const MAX_SCAN: usize = 2_000_000;
const MAX_STAGES: usize = 1024;
const MAX_STAGE_BYTES: u64 = 256 * 1024 * 1024;
const FOLDERS: [&str; 2] = ["objects", "commits"];

#[derive(Debug, Serialize)]
pub struct InterruptedPreview {
    pub approval: String,
    pub files: usize,
    pub published_aliases: usize,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct InterruptedReport {
    pub quarantined: usize,
    pub published_aliases: usize,
    pub bytes: u64,
}

#[derive(Debug, PartialEq, Eq)]
struct Stage {
    identity: (u64, u64),
    digest: blake3::Hash,
    bytes: u64,
    links: u64,
    published: Option<PathBuf>,
}

type Stages = BTreeMap<(usize, String), Stage>;

fn read_stage(path: &Path) -> io::Result<(Stage, Vec<u8>)> {
    if !checked_meta(path)?.is_file() {
        return Err(bad("Interrupted stage must be an ordinary file"));
    }
    #[cfg(windows)]
    let file = migrasoft_winfs::open_content(path)?;
    #[cfg(unix)]
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_BLOB as u64 {
        return Err(bad("Invalid or oversized interrupted stage"));
    }
    #[cfg(windows)]
    let (identity, links) = {
        let (id, streams) = migrasoft_winfs::inspect(&file)?;
        if id.links != 1 || migrasoft_winfs::has_extra_streams(&streams) {
            return Err(bad("Interrupted stage has links or named streams"));
        }
        (
            (u64::from(id.volume_serial), id.file_index),
            u64::from(id.links),
        )
    };
    #[cfg(unix)]
    let (identity, links) = {
        use std::os::unix::fs::MetadataExt;
        let current = checked_meta(path)?;
        if !matches!(metadata.nlink(), 1 | 2)
            || (metadata.dev(), metadata.ino(), metadata.nlink())
                != (current.dev(), current.ino(), current.nlink())
        {
            return Err(bad(
                "Interrupted stage has unsupported aliases or changed identity",
            ));
        }
        ((metadata.dev(), metadata.ino()), metadata.nlink())
    };
    let mut data = Vec::new();
    (&file).take((MAX_BLOB + 1) as u64).read_to_end(&mut data)?;
    if data.len() as u64 != metadata.len() || file.metadata()?.modified()? != metadata.modified()? {
        return Err(bad("Interrupted stage changed during inspection"));
    }
    let entry = Stage {
        identity,
        digest: blake3::hash(&data),
        bytes: data.len() as u64,
        links,
        published: None,
    };
    Ok((entry, data))
}

impl Repository {
    fn inspect_interrupted_stage(&self, path: &Path, folder: &str) -> io::Result<(Stage, Vec<u8>)> {
        let (stage, data) = read_stage(path)?;
        if stage.links == 1 {
            return Ok((stage, data));
        }

        // A crash after hard-link publication can leave one extra name for
        // the exact committed object. Derive its destination from authenticated
        // content and require that destination to reference the same inode.
        let published = if folder == "objects" {
            let plain = crate::compression::decode(&self.key, &self.repo, &data)?;
            let candidate = Path::new("objects").join(self.chunk_id(&plain));
            self.matches_published_alias(&candidate, &stage)?
                .then_some(candidate)
        } else {
            let plaintext = crypt(crypto::open(&self.key, &self.repo, &data))?;
            let generation: Generation = json(serde_json::from_slice(&plaintext))?;
            generation.validate(&generation.id)?;
            let mut matching = None;
            for directory in ["commits", "retired"] {
                let candidate = Path::new(directory).join(&generation.id);
                if self.matches_published_alias(&candidate, &stage)? {
                    matching = Some(candidate);
                    break;
                }
            }
            matching
        };
        let published = published.ok_or_else(|| {
            bad("Interrupted stage is linked outside an authenticated publication")
        })?;
        Ok((
            Stage {
                published: Some(published),
                ..stage
            },
            data,
        ))
    }

    fn matches_published_alias(&self, relative: &Path, stage: &Stage) -> io::Result<bool> {
        let path = self.root.join(relative);
        let parent = path
            .parent()
            .ok_or_else(|| bad("Invalid published alias path"))?;
        match checked_meta(parent) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err(bad("Invalid generation or object directory"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        }
        match read_stage(&path) {
            Ok((current, _)) => Ok(current == *stage),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn interrupted_plan_locked(&self) -> io::Result<(InterruptedPreview, Stages)> {
        #[cfg(windows)]
        {
            let dir = migrasoft_winfs::open_directory_guard(&self.root)?;
            let volume = migrasoft_winfs::volume::directory_volume(&dir)?;
            if !matches!(volume.drive_type, 2 | 3) {
                return Err(bad(
                    "Interrupted stage recovery requires a local repository",
                ));
            }
        }
        let mut stages = BTreeMap::new();
        let mut bytes = 0;
        let mut published_aliases = 0;
        for (folder_index, folder) in FOLDERS.into_iter().enumerate() {
            let directory = self.root.join(folder);
            checked_meta(&directory)?;
            for (index, entry) in fs::read_dir(directory)?.enumerate() {
                if index >= MAX_SCAN {
                    return Err(bad("Interrupted stage scan limit"));
                }
                let entry = entry?;
                let name = entry.file_name();
                let Some(suffix) = name
                    .to_str()
                    .and_then(|name| name.strip_prefix(".pending-"))
                else {
                    continue;
                };
                // Ignore foreign or legacy names. The quarantine scope is the
                // exact namespace used by immutable repository publication.
                if !valid_id(suffix, 32) {
                    continue;
                }
                if stages.len() >= MAX_STAGES {
                    return Err(bad("Interrupted stage count limit"));
                }
                let (stage, _) = self.inspect_interrupted_stage(&entry.path(), folder)?;
                published_aliases += usize::from(stage.published.is_some());
                bytes += stage.bytes;
                if bytes > MAX_STAGE_BYTES {
                    return Err(bad("Interrupted stage byte limit"));
                }
                stages.insert((folder_index, suffix.to_owned()), stage);
            }
        }
        let mut hash = blake3::Hasher::new_keyed(&self.key);
        hash.update(b"Migrasoft interrupted stage quarantine v1\0");
        hash.update(&self.repo);
        let location = self
            .root
            .to_str()
            .ok_or_else(|| bad("Non-Unicode repository path"))?;
        hash.update(&(location.len() as u64).to_le_bytes());
        hash.update(location.as_bytes());
        for ((folder, suffix), stage) in &stages {
            hash.update(&[*folder as u8]);
            hash.update(suffix.as_bytes());
            hash.update(&stage.identity.0.to_le_bytes());
            hash.update(&stage.identity.1.to_le_bytes());
            hash.update(&stage.bytes.to_le_bytes());
            hash.update(stage.digest.as_bytes());
            if let Some(path) = &stage.published {
                let text = path
                    .to_str()
                    .ok_or_else(|| bad("Invalid published alias name"))?;
                hash.update(&(text.len() as u64).to_le_bytes());
                hash.update(text.as_bytes());
            } else {
                hash.update(&0u64.to_le_bytes());
            }
        }
        Ok((
            InterruptedPreview {
                approval: hash.finalize().to_hex().to_string(),
                files: stages.len(),
                published_aliases,
                bytes,
            },
            stages,
        ))
    }

    pub fn preview_interrupted_stages(&self) -> io::Result<InterruptedPreview> {
        let _guard = Reader::acquire(&self.root)?;
        Ok(self.interrupted_plan_locked()?.0)
    }

    /// Preserve approved interrupted bytes without promoting them to a commit.
    /// A retry may reuse an exact copy left by an earlier interrupted attempt.
    pub fn quarantine_interrupted_stages(
        &self,
        approval: &str,
        confirmed: bool,
    ) -> io::Result<InterruptedReport> {
        if !confirmed {
            return Err(bad(
                "Explicit interrupted-stage quarantine approval is required",
            ));
        }
        let _guard = Writer::acquire(&self.root)?;
        let (preview, stages) = self.interrupted_plan_locked()?;
        if approval != preview.approval || stages.is_empty() {
            return Err(bad(
                "Interrupted stage plan changed or is empty; preview again",
            ));
        }

        let quarantine = self.root.join("repair-quarantine");
        if preview.files != preview.published_aliases {
            match fs::create_dir(&quarantine) {
                Ok(()) => sync_dir(&self.root)?,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            if !checked_meta(&quarantine)?.is_dir() {
                return Err(bad("Invalid repair quarantine directory"));
            }
        }

        let mut report = InterruptedReport {
            quarantined: 0,
            published_aliases: 0,
            bytes: 0,
        };
        for ((folder_index, suffix), expected) in stages {
            let folder = FOLDERS[folder_index];
            let directory = self.root.join(folder);
            let source = directory.join(format!(".pending-{suffix}"));
            let (current, data) = self.inspect_interrupted_stage(&source, folder)?;
            if current != expected {
                return Err(bad("Interrupted stage changed; preview again"));
            }
            if expected.published.is_some() {
                // Windows publication uses a move; only the POSIX hard-link
                // path can produce this exact recoverable state.
                #[cfg(unix)]
                {
                    fs::remove_file(&source)?;
                    sync_dir(&directory)?;
                    report.published_aliases += 1;
                    continue;
                }
                #[cfg(windows)]
                return Err(bad("Linked interrupted stages are unsupported on Windows"));
            }

            let name = format!("interrupted-{folder}-{suffix}-{}", expected.digest.to_hex());
            let destination = quarantine.join(&name);
            match publish(&quarantine, &name, &data) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            let (preserved, _) = read_stage(&destination)?;
            if preserved.links != 1
                || preserved.bytes != expected.bytes
                || preserved.digest != expected.digest
            {
                return Err(bad(
                    "Quarantine destination does not match; stage left in place",
                ));
            }
            // Repeat the identity/content check before removing the staging name.
            if read_stage(&source)?.0 != expected {
                return Err(bad("Interrupted stage changed; preview again"));
            }
            #[cfg(windows)]
            {
                let handle = migrasoft_winfs::open_content(&source)?;
                let (identity, _) = migrasoft_winfs::inspect(&handle)?;
                if (u64::from(identity.volume_serial), identity.file_index) != expected.identity {
                    return Err(bad("Interrupted stage identity changed before cleanup"));
                }
                drop(handle);
                migrasoft_winfs::discard_owned_stage(&source, &identity)?;
            }
            #[cfg(unix)]
            fs::remove_file(&source)?;
            sync_dir(&directory)?;
            report.quarantined += 1;
            report.bytes += expected.bytes;
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Repository) {
        let temp = tempfile::tempdir().unwrap();
        let (repository, _) =
            Repository::create(&temp.path().join("repo"), b"fixture-password", false).unwrap();
        (temp, repository)
    }

    #[test]
    fn quarantine_releases_cleanup_without_touching_live_generations() {
        let (temp, repository) = fixture();
        let source = temp.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file"), b"committed data").unwrap();
        let generation = repository.backup(&source).unwrap().generation.id;
        let stage = repository
            .root
            .join("commits")
            .join(format!(".pending-{}", "a".repeat(32)));
        fs::write(&stage, b"incomplete manifest").unwrap();
        assert!(repository.preview_cleanup().is_err());
        let preview = repository.preview_interrupted_stages().unwrap();
        assert_eq!(preview.files, 1);
        assert!(
            repository
                .quarantine_interrupted_stages(&preview.approval, false)
                .is_err()
        );
        let report = repository
            .quarantine_interrupted_stages(&preview.approval, true)
            .unwrap();
        assert_eq!(report.quarantined, 1);
        assert!(!stage.exists());
        let quarantined = fs::read_dir(repository.root.join("repair-quarantine"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(
            fs::read(quarantined.path()).unwrap(),
            b"incomplete manifest"
        );
        assert!(repository.preview_cleanup().is_ok());
        repository.verify(&generation).unwrap();
        assert!(
            repository
                .quarantine_interrupted_stages(&preview.approval, true)
                .is_err()
        );
    }

    #[test]
    fn recovery_reuses_an_exact_copy_and_refuses_stale_or_foreign_entries() {
        let (_temp, repository) = fixture();
        let suffix = "b".repeat(32);
        let objects = repository.root.join("objects");
        let source = objects.join(format!(".pending-{suffix}"));
        let foreign = objects.join(".pending-foreign");
        fs::write(&foreign, b"untouched").unwrap();
        fs::write(&source, b"old bytes").unwrap();
        let stale = repository.preview_interrupted_stages().unwrap();
        fs::write(&source, b"new bytes").unwrap();
        assert!(
            repository
                .quarantine_interrupted_stages(&stale.approval, true)
                .is_err()
        );
        let fresh = repository.preview_interrupted_stages().unwrap();
        let quarantine = repository.root.join("repair-quarantine");
        fs::create_dir(&quarantine).unwrap();
        let copy = quarantine.join(format!(
            "interrupted-objects-{suffix}-{}",
            blake3::hash(b"new bytes")
        ));
        fs::write(&copy, b"foreign collision").unwrap();
        assert!(
            repository
                .quarantine_interrupted_stages(&fresh.approval, true)
                .is_err()
        );
        assert_eq!(fs::read(&source).unwrap(), b"new bytes");
        fs::write(&copy, b"new bytes").unwrap();
        repository
            .quarantine_interrupted_stages(&fresh.approval, true)
            .unwrap();
        assert!(!source.exists());
        assert_eq!(fs::read(copy).unwrap(), b"new bytes");
        assert_eq!(fs::read(foreign).unwrap(), b"untouched");
    }

    #[cfg(unix)]
    #[test]
    fn linked_stage_requires_manual_investigation() {
        let (_temp, repository) = fixture();
        let source = repository
            .root
            .join("objects")
            .join(format!(".pending-{}", "c".repeat(32)));
        fs::write(&source, b"shared inode").unwrap();
        let alias = source.with_file_name("alias");
        fs::hard_link(&source, &alias).unwrap();
        assert!(repository.preview_interrupted_stages().is_err());
        assert!(source.exists() && alias.exists());
    }

    #[cfg(unix)]
    #[test]
    fn clears_proven_aliases_to_published_chunks_and_retired_manifests() {
        let (temp, repository) = fixture();
        let source = temp.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file"), b"retained content").unwrap();
        let id = repository.backup(&source).unwrap().generation.id;
        let manifest = repository.generation(&id).unwrap();
        let object = &manifest.entries[0].chunks[0];
        fs::create_dir(repository.root.join("retired")).unwrap();
        fs::rename(
            repository.root.join("commits").join(&id),
            repository.root.join("retired").join(&id),
        )
        .unwrap();
        let pending_object = repository
            .root
            .join("objects")
            .join(format!(".pending-{}", "d".repeat(32)));
        let pending_manifest = repository
            .root
            .join("commits")
            .join(format!(".pending-{}", "e".repeat(32)));
        fs::hard_link(
            repository.root.join("objects").join(object),
            &pending_object,
        )
        .unwrap();
        fs::hard_link(repository.root.join("retired").join(&id), &pending_manifest).unwrap();
        let preview = repository.preview_interrupted_stages().unwrap();
        assert_eq!((preview.files, preview.published_aliases), (2, 2));
        let report = repository
            .quarantine_interrupted_stages(&preview.approval, true)
            .unwrap();
        assert_eq!((report.quarantined, report.published_aliases), (0, 2));
        assert!(!pending_object.exists() && !pending_manifest.exists());
        assert!(!repository.root.join("repair-quarantine").exists());
        assert_eq!(repository.audit().unwrap().retired_generations, 1);
    }
}
