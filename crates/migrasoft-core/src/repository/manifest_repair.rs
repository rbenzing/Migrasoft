//! Explicit recovery of a named missing or unauthentic active or retired
//! generation from an independently unlocked matching donor.
//! Trusted local repositories with cooperating current-version processes only.
use super::*;
use std::collections::BTreeMap;
use subtle::ConstantTimeEq;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManifestLocation {
    Active,
    Retired,
}

impl ManifestLocation {
    fn directory(self) -> &'static str {
        match self {
            Self::Active => "commits",
            Self::Retired => "retired",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Active => Self::Retired,
            Self::Retired => Self::Active,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ManifestRepairSource {
    pub generation: Summary,
    pub location: ManifestLocation,
}

#[derive(Debug, Serialize)]
pub struct ManifestRepairPreview {
    pub approval: String,
    pub generation: Summary,
    pub damaged_manifest: bool,
    pub target: ManifestLocation,
    pub donor: ManifestLocation,
    pub missing_chunks: usize,
    pub damaged_chunks: usize,
    pub required_bytes: u64,
}
#[derive(Debug, Serialize)]
pub struct ManifestRepairReport {
    pub generation: Summary,
    pub repaired_chunks: usize,
    pub target: ManifestLocation,
    pub quarantined: usize,
}
struct Replacement {
    old: Option<blake3::Hash>,
    donor: blake3::Hash,
}
struct Plan {
    preview: ManifestRepairPreview,
    old_manifest: Option<blake3::Hash>,
    manifest_hash: blake3::Hash,
    chunks: BTreeMap<String, Replacement>,
}
fn optional_blob(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(Some(bounded_read(path, MAX_BLOB)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn bind_optional(h: &mut blake3::Hasher, d: Option<blake3::Hash>) {
    match d {
        Some(v) => {
            h.update(&[1]);
            h.update(v.as_bytes());
        }
        None => {
            h.update(&[0]);
        }
    }
}
fn generation_blob(
    repo: &Repository,
    id: &str,
    location: ManifestLocation,
) -> io::Result<Option<Vec<u8>>> {
    let directory = repo.root.join(location.directory());
    match fs::symlink_metadata(&directory) {
        Ok(_) if checked_meta(&directory)?.is_dir() => optional_blob(&directory.join(id)),
        Ok(_) => Err(bad("Invalid generation directory")),
        Err(error)
            if error.kind() == io::ErrorKind::NotFound && location == ManifestLocation::Retired =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn donor_manifest(donor: &Repository, id: &str) -> io::Result<(ManifestLocation, Vec<u8>)> {
    match (
        generation_blob(donor, id, ManifestLocation::Active)?,
        generation_blob(donor, id, ManifestLocation::Retired)?,
    ) {
        (Some(blob), None) => Ok((ManifestLocation::Active, blob)),
        (None, Some(blob)) => Ok((ManifestLocation::Retired, blob)),
        _ => Err(bad("Donor must contain exactly one copy of the generation")),
    }
}

impl Repository {
    fn validate_manifest_donor(&self, donor: &Self) -> io::Result<()> {
        if self.repo != donor.repo
            || !bool::from(self.key[..].ct_eq(&donor.key[..]))
            || within(&self.root, &donor.root)
            || within(&donor.root, &self.root)
        {
            return Err(bad(
                "Separate copy of the same unlocked repository required",
            ));
        }
        Ok(())
    }

    /// Find authenticated donor manifests without relying on target metadata.
    pub fn list_manifest_repair_sources(
        &self,
        donor: &Self,
    ) -> io::Result<Vec<ManifestRepairSource>> {
        self.validate_manifest_donor(donor)?;
        let _donor_reader = Reader::acquire(&donor.root)?;
        let (active, retired) = donor.all_commit_sets()?;
        Ok(active
            .into_iter()
            .map(|generation| ManifestRepairSource {
                generation,
                location: ManifestLocation::Active,
            })
            .chain(retired.into_iter().map(|generation| ManifestRepairSource {
                generation,
                location: ManifestLocation::Retired,
            }))
            .collect())
    }

    fn manifest_repair_plan(
        &self,
        donor: &Self,
        id: &str,
        target: ManifestLocation,
    ) -> io::Result<Plan> {
        if !valid_id(id, 32) {
            return Err(bad("Exact generation ID required"));
        }
        self.validate_manifest_donor(donor)?;
        let commits = self.root.join(target.directory());
        if !checked_meta(&self.root.join("objects"))?.is_dir() {
            return Err(bad("Invalid target object directory"));
        }
        if generation_blob(self, id, target.other())?.is_some() {
            return Err(bad("Generation exists in the other target location"));
        }
        let old_manifest = match generation_blob(self, id, target)? {
            Some(blob) => {
                // Authentication success, even if a newer/unsupported schema or wrong ID,
                // must not be treated as corruption and overwritten by this version.
                if crypto::open(&self.key, &self.repo, &blob).is_ok() {
                    return Err(bad(
                        "Target manifest is authenticated; refusing replacement",
                    ));
                }
                Some(blake3::hash(&blob))
            }
            None => None,
        };
        // Keep the normal active-generation limit even when list_locked cannot
        // parse an unrelated damaged manifest. Count every named commit conservatively.
        let mut count = 0;
        let entries = match fs::read_dir(&commits) {
            Ok(entries) => Some(entries),
            Err(error)
                if error.kind() == io::ErrorKind::NotFound
                    && target == ManifestLocation::Retired =>
            {
                None
            }
            Err(error) => return Err(error),
        };
        if let Some(entries) = entries {
            for (index, row) in entries.enumerate() {
                if index >= MAX_GENERATIONS + 128 {
                    return Err(bad("Commit scan limit"));
                }
                let name = row?.file_name();
                let name = name.to_str().ok_or_else(|| bad("Invalid commit name"))?;
                if name.starts_with(".pending-") {
                    continue;
                }
                if !valid_id(name, 32) {
                    return Err(bad("Unexpected commit entry"));
                }
                count += 1;
            }
        }
        if count > MAX_GENERATIONS || (old_manifest.is_none() && count >= MAX_GENERATIONS) {
            return Err(bad("Generation limit"));
        }
        let (donor_location, donor_blob) = donor_manifest(donor, id)?;
        let data = crypt(crypto::open(&donor.key, &donor.repo, &donor_blob))?;
        let g: Generation = json(serde_json::from_slice(&data))?;
        g.validate(id)?;
        // Prove donor file digests as well as per-object authentication before approval.
        donor.verify_loaded(&g)?;
        let manifest_hash = blake3::hash(&donor_blob);
        let mut h = blake3::Hasher::new_keyed(&self.key);
        h.update(b"Migrasoft named manifest repair v2\0");
        h.update(&self.repo);
        h.update(id.as_bytes());
        for p in [&self.root, &donor.root] {
            let s = p
                .to_str()
                .ok_or_else(|| bad("Non-Unicode repository path"))?;
            h.update(&(s.len() as u64).to_be_bytes());
            h.update(s.as_bytes());
        }
        h.update(target.directory().as_bytes());
        h.update(donor_location.directory().as_bytes());
        bind_optional(&mut h, old_manifest);
        h.update(manifest_hash.as_bytes());
        let mut preview = ManifestRepairPreview {
            approval: String::new(),
            target,
            donor: donor_location,
            generation: g.summary(),
            damaged_manifest: old_manifest.is_some(),
            missing_chunks: 0,
            damaged_chunks: 0,
            required_bytes: donor_blob.len() as u64,
        };
        let mut chunks = BTreeMap::new();
        for oid in Self::referenced(&g) {
            let old = match optional_blob(&self.root.join("objects").join(&oid))? {
                Some(blob) => {
                    if self.decode_chunk(&oid, &blob).is_ok() {
                        continue;
                    }
                    preview.damaged_chunks += 1;
                    preview.required_bytes = preview
                        .required_bytes
                        .checked_add(blob.len() as u64)
                        .ok_or_else(|| bad("Repair capacity overflow"))?;
                    Some(blake3::hash(&blob))
                }
                None => {
                    preview.missing_chunks += 1;
                    None
                }
            };
            if chunks.len() >= 10_000 {
                return Err(bad("Repair candidate limit"));
            }
            let replacement = donor.read_chunk_blob(&oid)?;
            donor.decode_chunk(&oid, &replacement)?;
            self.decode_chunk(&oid, &replacement)?;
            preview.required_bytes = preview
                .required_bytes
                .checked_add(replacement.len() as u64)
                .ok_or_else(|| bad("Repair capacity overflow"))?;
            let digest = blake3::hash(&replacement);
            h.update(oid.as_bytes());
            bind_optional(&mut h, old);
            h.update(digest.as_bytes());
            chunks.insert(oid, Replacement { old, donor: digest });
        }
        if old_manifest.is_some() {
            preview.required_bytes = preview
                .required_bytes
                .checked_add(bounded_read(&commits.join(id), MAX_BLOB)?.len() as u64)
                .ok_or_else(|| bad("Repair capacity overflow"))?;
        }
        preview.approval = h.finalize().to_hex().to_string();
        Ok(Plan {
            preview,
            old_manifest,
            manifest_hash,
            chunks,
        })
    }
    pub fn preview_manifest_repair(
        &self,
        donor: &Self,
        id: &str,
    ) -> io::Result<ManifestRepairPreview> {
        self.preview_manifest_repair_to(donor, id, ManifestLocation::Active)
    }
    pub fn preview_manifest_repair_to(
        &self,
        donor: &Self,
        id: &str,
        target: ManifestLocation,
    ) -> io::Result<ManifestRepairPreview> {
        let _a = Reader::acquire(&self.root)?;
        let _b = Reader::acquire(&donor.root)?;
        Ok(self.manifest_repair_plan(donor, id, target)?.preview)
    }
    pub fn repair_manifest_from(
        &self,
        donor: &Self,
        id: &str,
        approval: &str,
        confirmed: bool,
    ) -> io::Result<ManifestRepairReport> {
        self.repair_manifest_to(donor, id, ManifestLocation::Active, approval, confirmed)
    }
    pub fn repair_manifest_to(
        &self,
        donor: &Self,
        id: &str,
        target: ManifestLocation,
        approval: &str,
        confirmed: bool,
    ) -> io::Result<ManifestRepairReport> {
        if !confirmed {
            return Err(bad("Explicit named generation recovery approval required"));
        }
        let _a = Writer::acquire(&self.root)?;
        let _b = Reader::acquire(&donor.root)?;
        let plan = self.manifest_repair_plan(donor, id, target)?;
        if plan.preview.approval != approval {
            return Err(bad("Repair plan changed; preview again"));
        }
        if fs2::available_space(&self.root)? < plan.preview.required_bytes {
            return Err(bad("Insufficient repair space"));
        }
        let quarantine = self.root.join("repair-quarantine");
        if plan.preview.damaged_manifest || plan.preview.damaged_chunks > 0 {
            match fs::create_dir(&quarantine) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            if !checked_meta(&quarantine)?.is_dir() {
                return Err(bad("Invalid quarantine directory"));
            }
            sync_dir(&self.root)?;
        }
        let mut quarantined = 0;
        let mut repaired_chunks = 0;
        let objects = self.root.join("objects");
        for (oid, c) in plan.chunks {
            let replacement = donor.read_chunk_blob(&oid)?;
            self.decode_chunk(&oid, &replacement)?;
            if blake3::hash(&replacement) != c.donor {
                return Err(bad("Donor chunk changed"));
            }
            let path = objects.join(&oid);
            let old = optional_blob(&path)?;
            if old.as_ref().map(|b| blake3::hash(b)) != c.old {
                return Err(bad("Target chunk changed"));
            }
            if let Some(blob) = old {
                if self.decode_chunk(&oid, &blob).is_ok() {
                    return Err(bad("Target chunk is now valid"));
                }
                publish(
                    &quarantine,
                    &format!(
                        "chunk-{oid}-{}",
                        hex::encode(crypt(crypto::random::<16>())?)
                    ),
                    &blob,
                )?;
                fs::remove_file(&path)?;
                sync_dir(&objects)?;
                quarantined += 1;
            }
            publish(&objects, &oid, &replacement)?;
            self.get_chunk(&oid)?;
            repaired_chunks += 1;
        }
        let (donor_location, blob) = donor_manifest(donor, id)?;
        if donor_location != plan.preview.donor || blake3::hash(&blob) != plan.manifest_hash {
            return Err(bad("Donor manifest changed"));
        }
        let data = crypt(crypto::open(&self.key, &self.repo, &blob))?;
        let g: Generation = json(serde_json::from_slice(&data))?;
        g.validate(id)?;
        // Verify all target contents before making a generation visible.
        self.verify_loaded(&g)?;
        if generation_blob(self, id, target.other())?.is_some() {
            return Err(bad("Target visibility changed"));
        }
        let commits = self.root.join(target.directory());
        let old = generation_blob(self, id, target)?;
        let path = commits.join(id);
        if target == ManifestLocation::Retired && !commits.exists() {
            fs::create_dir(&commits)?;
            sync_dir(&self.root)?;
        }
        if old.as_ref().map(|b| blake3::hash(b)) != plan.old_manifest {
            return Err(bad("Target manifest changed"));
        }
        if let Some(old) = old {
            if crypto::open(&self.key, &self.repo, &old).is_ok() {
                return Err(bad("Target manifest authenticated"));
            }
            publish(
                &quarantine,
                &format!(
                    "manifest-{id}-{}",
                    hex::encode(crypt(crypto::random::<16>())?)
                ),
                &old,
            )?;
            fs::remove_file(&path)?;
            sync_dir(&commits)?;
            quarantined += 1;
        }
        publish(&commits, id, &blob)?;
        let generation = match target {
            ManifestLocation::Active => self.verify_locked(id)?,
            ManifestLocation::Retired => {
                let retired = self.read_retired(id)?;
                self.verify_loaded(&retired)?;
                retired.summary()
            }
        };
        Ok(ManifestRepairReport {
            generation,
            target,
            repaired_chunks,
            quarantined,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Repository, Repository, String, String) {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("hello"), b"hello").unwrap();
        let pass = b"fixture-password";
        let (r, _) = Repository::create(&d.path().join("repo"), pass, false).unwrap();
        let id = r.backup(&src).unwrap().generation.id;
        let oid = r.generation(&id).unwrap().entries[0].chunks[0].clone();
        let file = d.path().join("backup.migra");
        r.export(&id, &file).unwrap();
        let dest = d.path().join("donor");
        Repository::import(&file, &dest, pass, false).unwrap();
        let donor = Repository::open(&dest, pass, false).unwrap();
        (d, r, donor, id, oid)
    }
    #[test]
    fn recover_missing_manifest_and_chunk() {
        let (_d, r, donor, id, oid) = fixture();
        fs::remove_file(r.root.join("commits").join(&id)).unwrap();
        fs::remove_file(r.root.join("objects").join(oid)).unwrap();
        let p = r.preview_manifest_repair(&donor, &id).unwrap();
        assert_eq!(p.missing_chunks, 1);
        assert!(!p.damaged_manifest);
        assert!(
            r.repair_manifest_from(&donor, &id, &p.approval, false)
                .is_err()
        );
        let result = r
            .repair_manifest_from(&donor, &id, &p.approval, true)
            .unwrap();
        assert_eq!(result.repaired_chunks, 1);
        r.verify(&id).unwrap();
    }
    #[test]
    fn preserve_corrupt_originals() {
        let (_d, r, donor, id, oid) = fixture();
        fs::write(r.root.join("commits").join(&id), b"broken manifest").unwrap();
        fs::write(r.root.join("objects").join(oid), b"broken object").unwrap();
        let p = r.preview_manifest_repair(&donor, &id).unwrap();
        assert!(p.damaged_manifest);
        assert_eq!(p.damaged_chunks, 1);
        assert_eq!(
            r.repair_manifest_from(&donor, &id, &p.approval, true)
                .unwrap()
                .quarantined,
            2
        );
        let q: Vec<_> = fs::read_dir(r.root.join("repair-quarantine"))
            .unwrap()
            .map(|e| fs::read(e.unwrap().path()).unwrap())
            .collect();
        assert!(q.contains(&b"broken manifest".to_vec()));
        assert!(q.contains(&b"broken object".to_vec()));
    }
    #[test]
    fn refuses_valid_and_retired() {
        let (_d, r, donor, id, _) = fixture();
        assert!(r.preview_manifest_repair(&donor, &id).is_err());
        let retired = r.root.join("retired");
        fs::create_dir(&retired).unwrap();
        fs::rename(r.root.join("commits").join(&id), retired.join(&id)).unwrap();
        assert!(r.preview_manifest_repair(&donor, &id).is_err());
    }
    #[test]
    fn stale_approval_and_missing_donor_rejected() {
        let (_d, r, donor, id, oid) = fixture();
        let pth = r.root.join("commits").join(&id);
        fs::remove_file(&pth).unwrap();
        let p = r.preview_manifest_repair(&donor, &id).unwrap();
        fs::write(&pth, b"changed").unwrap();
        assert!(
            r.repair_manifest_from(&donor, &id, &p.approval, true)
                .is_err()
        );
        assert_eq!(fs::read(&pth).unwrap(), b"changed");
        fs::remove_file(donor.root.join("objects").join(oid)).unwrap();
        assert!(r.preview_manifest_repair(&donor, &id).is_err());
    }
    #[test]
    fn authenticated_unknown_schema_is_not_replaced() {
        let (_d, r, donor, id, _) = fixture();
        let path = r.root.join("commits").join(&id);
        let b = crypt(crypto::seal(&r.key, &r.repo, b"future-schema")).unwrap();
        fs::write(&path, &b).unwrap();
        assert!(r.preview_manifest_repair(&donor, &id).is_err());
        assert_eq!(fs::read(path).unwrap(), b);
    }
    #[test]
    fn refuses_wrong_generation_and_foreign_donor() {
        let (d, r, donor, id, _) = fixture();
        fs::remove_file(r.root.join("commits").join(&id)).unwrap();
        assert!(r.preview_manifest_repair(&donor, "../bad").is_err());
        let (foreign, _) =
            Repository::create(&d.path().join("foreign"), b"fixture-password", false).unwrap();
        assert!(r.preview_manifest_repair(&foreign, &id).is_err());
        assert!(r.preview_manifest_repair(&r, &id).is_err());
    }

    #[test]
    fn repaired_retired_generation_stays_retired_and_uses_a_retired_donor() {
        let (_temp, repository, donor, id, object) = fixture();
        for repo in [&repository, &donor] {
            fs::create_dir(repo.root.join("retired")).unwrap();
            fs::rename(
                repo.root.join("commits").join(&id),
                repo.root.join("retired").join(&id),
            )
            .unwrap();
        }
        let retired_path = repository.root.join("retired").join(&id);
        fs::write(&retired_path, b"damaged retired manifest").unwrap();
        fs::remove_file(repository.root.join("objects").join(object)).unwrap();
        assert!(repository.preview_manifest_repair(&donor, &id).is_err());
        let sources = repository.list_manifest_repair_sources(&donor).unwrap();
        assert_eq!(
            (sources[0].generation.id.as_str(), sources[0].location),
            (id.as_str(), ManifestLocation::Retired)
        );
        let preview = repository
            .preview_manifest_repair_to(&donor, &id, ManifestLocation::Retired)
            .unwrap();
        assert_eq!(
            (preview.target, preview.donor),
            (ManifestLocation::Retired, ManifestLocation::Retired)
        );
        let report = repository
            .repair_manifest_to(
                &donor,
                &id,
                ManifestLocation::Retired,
                &preview.approval,
                true,
            )
            .unwrap();
        assert_eq!(
            (report.target, report.repaired_chunks, report.quarantined),
            (ManifestLocation::Retired, 1, 1)
        );
        assert!(repository.list().unwrap().is_empty());
        assert_eq!(repository.preview_retention(1).unwrap().retired[0].id, id);
    }

    #[test]
    fn missing_retired_slot_is_created_and_bound_to_approval() {
        let (_temp, repository, donor, id, _) = fixture();
        fs::remove_file(repository.root.join("commits").join(&id)).unwrap();
        let preview = repository
            .preview_manifest_repair_to(&donor, &id, ManifestLocation::Retired)
            .unwrap();
        assert!(
            repository
                .repair_manifest_from(&donor, &id, &preview.approval, true)
                .is_err()
        );
        assert!(!repository.root.join("retired").exists());
        repository
            .repair_manifest_to(
                &donor,
                &id,
                ManifestLocation::Retired,
                &preview.approval,
                true,
            )
            .unwrap();
        assert!(repository.root.join("retired").join(&id).is_file());
    }
}
