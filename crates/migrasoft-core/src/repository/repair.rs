//! Explicit repair of referenced objects from an independently unlocked copy of
//! the same repository. No new manifest is invented and no valid object is replaced.
//! Trusted local storage and cooperating current-version processes only.
use super::*;
use std::collections::BTreeMap;
use subtle::ConstantTimeEq;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct RepairPreview {
    pub approval: String,
    pub missing: usize,
    pub corrupt: usize,
    pub unavailable: usize,
    pub bytes: u64,
}
#[derive(Debug, Serialize)]
pub struct RepairReport {
    pub repaired: usize,
    pub quarantined: usize,
    pub verified_generations: usize,
}
#[derive(Debug, PartialEq, Eq)]
struct Candidate {
    old: Option<blake3::Hash>,
    donor: Option<blake3::Hash>,
}
impl Repository {
    fn repair_plan_locked(
        &self,
        donor: &Self,
    ) -> io::Result<(RepairPreview, BTreeMap<String, Candidate>)> {
        if self.repo != donor.repo
            || !bool::from(self.key[..].ct_eq(&donor.key[..]))
            || within(&self.root, &donor.root)
            || within(&donor.root, &self.root)
        {
            return Err(bad(
                "Separate copy of the same unlocked repository required",
            ));
        }
        let (active, retired) = self.all_commit_sets()?;
        let mut h = blake3::Hasher::new_keyed(&self.key);
        h.update(b"Migrasoft repair plan v1\0");
        h.update(&self.repo);
        for path in [&self.root, &donor.root] {
            let s = path
                .to_str()
                .ok_or_else(|| bad("Non-Unicode repository path"))?;
            h.update(&(s.len() as u64).to_be_bytes());
            h.update(s.as_bytes());
        }
        let mut refs = BTreeSet::new();
        for (tag, rows) in [(b'A', active), (b'R', retired)] {
            h.update(&[tag]);
            h.update(&(rows.len() as u64).to_be_bytes());
            for row in rows {
                let g = if tag == b'A' {
                    self.generation_locked(&row.id)?
                } else {
                    self.read_retired(&row.id)?
                };
                h.update(row.id.as_bytes());
                h.update(blake3::hash(&json(serde_json::to_vec(&g))?).as_bytes());
                refs.extend(Self::referenced(&g));
                if refs.len() > 1_000_000 {
                    return Err(bad("Repair reference limit"));
                }
            }
        }
        let mut preview = RepairPreview {
            approval: String::new(),
            missing: 0,
            corrupt: 0,
            unavailable: 0,
            bytes: 0,
        };
        let mut candidates = BTreeMap::new();
        for id in refs {
            let old = match self.read_chunk_blob(&id) {
                Ok(blob) => {
                    if self.decode_chunk(&id, &blob).is_ok() {
                        continue;
                    }
                    preview.corrupt += 1;
                    Some(blake3::hash(&blob))
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    preview.missing += 1;
                    None
                }
                Err(e) => return Err(e),
            };
            if candidates.len() >= 10_000 {
                return Err(bad("Repair candidate limit"));
            }
            let replacement = match donor.read_chunk_blob(&id) {
                Ok(blob) => {
                    if donor.decode_chunk(&id, &blob).is_ok() {
                        preview.bytes = preview
                            .bytes
                            .checked_add(blob.len() as u64)
                            .ok_or_else(|| bad("Repair size overflow"))?;
                        Some(blake3::hash(&blob))
                    } else {
                        None
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            if replacement.is_none() {
                preview.unavailable += 1;
            }
            h.update(id.as_bytes());
            for value in [&old, &replacement] {
                match value {
                    Some(d) => {
                        h.update(&[1]);
                        h.update(d.as_bytes());
                    }
                    None => {
                        h.update(&[0]);
                    }
                }
            }
            candidates.insert(
                id,
                Candidate {
                    old,
                    donor: replacement,
                },
            );
        }
        preview.approval = h.finalize().to_hex().to_string();
        Ok((preview, candidates))
    }
    pub fn preview_repair(&self, donor: &Self) -> io::Result<RepairPreview> {
        let _a = Reader::acquire(&self.root)?;
        let _b = Reader::acquire(&donor.root)?;
        Ok(self.repair_plan_locked(donor)?.0)
    }
    /// Every replacement is independently authenticated and content-addressed.
    /// Damaged originals are moved to quarantine, never silently deleted.
    /// An interrupted repair can be previewed again; any already repaired object
    /// is now valid and will be skipped. No automatic manifest repair is attempted.
    pub fn repair_from(
        &self,
        donor: &Self,
        approval: &str,
        confirmed: bool,
    ) -> io::Result<RepairReport> {
        if !confirmed {
            return Err(bad("Explicit repair approval required"));
        }
        let _a = Writer::acquire(&self.root)?;
        let _b = Reader::acquire(&donor.root)?;
        let (p, candidates) = self.repair_plan_locked(donor)?;
        if p.approval != approval || p.unavailable != 0 {
            return Err(bad(
                "Repair plan changed or donor incomplete; preview again",
            ));
        }
        if fs2::available_space(&self.root)? < p.bytes {
            return Err(bad("Insufficient repair space"));
        }
        let dir = self.root.join("objects");
        let quarantine = self.root.join("repair-quarantine");
        if p.corrupt > 0 {
            match fs::create_dir(&quarantine) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            };
            if !checked_meta(&quarantine)?.is_dir() {
                return Err(bad("Invalid quarantine directory"));
            }
            sync_dir(&self.root)?;
        }
        let mut report = RepairReport {
            repaired: 0,
            quarantined: 0,
            verified_generations: 0,
        };
        for (id, c) in candidates {
            let replacement = donor.read_chunk_blob(&id)?;
            donor.decode_chunk(&id, &replacement)?;
            self.decode_chunk(&id, &replacement)?;
            if Some(blake3::hash(&replacement)) != c.donor {
                return Err(bad("Donor object changed"));
            }
            let path = dir.join(&id);
            if let Some(old) = c.old {
                let blob = self.read_chunk_blob(&id)?;
                if blake3::hash(&blob) != old || self.decode_chunk(&id, &blob).is_ok() {
                    return Err(bad("Target object changed"));
                }
                let name = format!("{id}-{}", hex::encode(crypt(crypto::random::<16>())?));
                // Durable no-replace preservation before removing the bad object.
                publish(&quarantine, &name, &blob)?;
                fs::remove_file(&path)?;
                sync_dir(&dir)?;
                report.quarantined += 1;
            }
            publish(&dir, &id, &replacement)?;
            self.get_chunk(&id)?;
            report.repaired += 1;
        }
        let (active, retired) = self.all_commit_sets()?;
        for row in active {
            self.verify_locked(&row.id)?;
            report.verified_generations += 1;
        }
        for row in retired {
            self.verify_loaded(&self.read_retired(&row.id)?)?;
            report.verified_generations += 1;
        }
        Ok(report)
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
    fn repairs_missing_object() {
        let (_d, r, donor, id, oid) = fixture();
        fs::remove_file(r.root.join("objects").join(oid)).unwrap();
        let p = r.preview_repair(&donor).unwrap();
        assert_eq!(p.missing, 1);
        assert_eq!(p.unavailable, 0);
        assert!(r.repair_from(&donor, &p.approval, false).is_err());
        assert_eq!(
            r.repair_from(&donor, &p.approval, true).unwrap().repaired,
            1
        );
        r.verify(&id).unwrap();
    }
    #[test]
    fn quarantines_corruption() {
        let (_d, r, donor, id, oid) = fixture();
        fs::write(r.root.join("objects").join(oid), b"bad blob").unwrap();
        let p = r.preview_repair(&donor).unwrap();
        assert_eq!(p.corrupt, 1);
        let report = r.repair_from(&donor, &p.approval, true).unwrap();
        assert_eq!(report.quarantined, 1);
        let item = fs::read_dir(r.root.join("repair-quarantine"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(item.path()).unwrap(), b"bad blob");
        r.verify(&id).unwrap();
    }
    #[test]
    fn unavailable_or_changed_donor_blocks() {
        let (_d, r, donor, _id, oid) = fixture();
        fs::remove_file(r.root.join("objects").join(&oid)).unwrap();
        let p = r.preview_repair(&donor).unwrap();
        fs::remove_file(donor.root.join("objects").join(&oid)).unwrap();
        assert!(r.repair_from(&donor, &p.approval, true).is_err());
        assert!(!r.root.join("objects").join(oid).exists());
        assert_eq!(r.preview_repair(&donor).unwrap().unavailable, 1);
    }
    #[test]
    fn refuses_same_or_foreign_repository() {
        let (d, r, _donor, _id, _oid) = fixture();
        assert!(r.preview_repair(&r).is_err());
        let (foreign, _) =
            Repository::create(&d.path().join("foreign"), b"fixture-password", false).unwrap();
        assert!(r.preview_repair(&foreign).is_err());
    }
}
