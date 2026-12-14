//! One atomic generation spanning explicitly approved current-user personal folders.
//! No VSS, privilege escalation, cloud hydration or live profile restoration.
use super::*;
use crate::known_folders::{PersonalOrigin, Preview, Selection, discover, selected_ids};

impl Repository {
    fn personal_plan(&self, ids: &[String]) -> io::Result<(Preview, Vec<PathBuf>, Vec<File>)> {
        let identity = crate::profile_identity::current()?;
        if !identity.eligible {
            return Err(bad("Verified non-elevated current-user profile required"));
        }
        let ids = selected_ids(ids)?;
        let origin = PersonalOrigin {
            source_sid: identity.sid,
            source_profile: identity.token_profile,
            folders: ids.iter().map(|id| (*id).to_owned()).collect(),
        };
        let all = discover();
        let mut folders = Vec::new();
        let mut roots = Vec::<PathBuf>::new();
        for id in ids {
            let path = all
                .iter()
                .find(|f| f.id == id)
                .and_then(|f| f.path.as_ref())
                .ok_or_else(|| bad(format!("Selected folder unavailable: {id}")))?;
            let root = crate::known_folders::resolve_root(path)?;
            if within(&root, &self.root) || within(&self.root, &root) {
                return Err(bad("personal folder and repository must be disjoint"));
            }
            if roots.iter().any(|r| within(&root, r) || within(r, &root)) {
                return Err(bad(
                    "selected folders overlap; select only one of the overlapping locations",
                ));
            }
            folders.push(Selection {
                id: id.into(),
                path: root
                    .to_str()
                    .ok_or_else(|| bad("Non-Unicode canonical path"))?
                    .into(),
            });
            roots.push(root);
        }
        #[cfg(windows)]
        let guards: Vec<File> = roots
            .iter()
            .map(|r| migrasoft_winfs::open_directory_guard(r))
            .collect::<io::Result<_>>()?;
        #[cfg(not(windows))]
        let guards: Vec<File> = vec![];
        #[cfg(windows)]
        let root_ids: Vec<(u32, u64)> = guards
            .iter()
            .map(|f| {
                let identity = migrasoft_winfs::inspect(f)?.0;
                Ok((identity.volume_serial, identity.file_index))
            })
            .collect::<io::Result<_>>()?;
        #[cfg(not(windows))]
        let root_ids: Vec<(u32, u64)> = vec![];
        let encoded = json(serde_json::to_vec(&(
            "personal-v2",
            self.root
                .to_str()
                .ok_or_else(|| bad("Non-Unicode repository path"))?,
            &origin,
            &folders,
            &root_ids,
        )))?;
        let approval = blake3::keyed_hash(&self.key, &encoded).to_hex().to_string();
        Ok((
            Preview {
                folders,
                origin,
                approval,
            },
            roots,
            guards,
        ))
    }
    pub fn preview_personal(&self, ids: &[String]) -> io::Result<Preview> {
        let _guard = Reader::acquire(&self.root)?;
        Ok(self.personal_plan(ids)?.0)
    }
    /// All selected folders are represented by named top-level directories. A failed
    /// capture publishes no generation; unreferenced encrypted chunks may remain.
    pub fn backup_personal(&self, ids: &[String], approval: &str) -> io::Result<BackupReport> {
        let _guard = Writer::acquire(&self.root)?;
        let (plan, roots, _root_guards) = self.personal_plan(ids)?;
        if approval != plan.approval {
            return Err(bad("Personal folder preview changed or not approved"));
        }
        self.backup_named_roots(&plan.folders, &roots, Some(plan.origin.clone()), || {
            if self.personal_plan(ids)?.0 != plan {
                return Err(bad("Known folder mapping changed during capture"));
            }
            Ok(())
        })
    }
    fn backup_named_roots(
        &self,
        folders: &[Selection],
        roots: &[PathBuf],
        origin: Option<PersonalOrigin>,
        recheck: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<BackupReport> {
        if folders.is_empty() || folders.len() != roots.len() {
            return Err(bad("Invalid named folder plan"));
        }
        if self.list_locked()?.len() >= MAX_GENERATIONS {
            return Err(bad("generation limit"));
        }
        let id = hex::encode(crypt(crypto::random::<16>())?);
        let mut g = Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: origin,
            id: id.clone(),
            timestamp: now()?,
            entries: Vec::new(),
        };
        let mut counts = (0u64, 0u64);
        let mut budget = CaptureBudget::new();
        for (folder, root) in folders.iter().zip(roots) {
            if g.entries.len() >= MAX_ENTRIES || !valid_component(&folder.id) {
                return Err(bad("named folder limit or invalid name"));
            }
            let m = capture_meta(root)?;
            if !m.is_dir() {
                return Err(bad("source folder changed type"));
            }
            let times = timestamps::capture(&m)?;
            let mut relative = vec![folder.id.clone()];
            let e = Entry {
                path: relative.clone(),
                directory: true,
                size: 0,
                chunks: vec![],
                digest: String::new(),
                times: times.clone(),
                named_streams: vec![],
                permissions: None,
            };
            Self::budget(&e, &mut budget.manifest_bytes)?;
            g.entries.push(e);
            self.walk(
                root,
                &mut relative,
                &mut g.entries,
                &mut counts,
                &mut budget,
                false,
            )?;
            let after = capture_meta(root)?;
            if !after.is_dir()
                || after.modified()? != m.modified()?
                || timestamps::capture(&after)? != times
            {
                return Err(bad("source root changed during backup"));
            }
        }
        recheck()?;
        g.validate(&id)?;
        let data = json(serde_json::to_vec(&g))?;
        if data.len() > crypto::MAX_OBJECT {
            return Err(bad("manifest size limit"));
        }
        publish(
            &self.root.join("commits"),
            &id,
            &crypt(crypto::seal(&self.key, &self.repo, &data))?,
        )?;
        Ok(BackupReport {
            generation: g.summary(),
            new_chunks: counts.0,
            reused_chunks: counts.1,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Repository, Vec<Selection>, Vec<PathBuf>) {
        let d = tempfile::tempdir().unwrap();
        let (repo, _) =
            Repository::create(&d.path().join("repo"), b"test-password-123", false).unwrap();
        let mut roots = vec![];
        let mut folders = vec![];
        for name in ["Desktop", "Documents"] {
            let path = d.path().join(name);
            fs::create_dir(&path).unwrap();
            fs::write(path.join("same.txt"), name.as_bytes()).unwrap();
            folders.push(Selection {
                id: name.into(),
                path: path.to_str().unwrap().into(),
            });
            roots.push(path);
        }
        (d, repo, folders, roots)
    }
    #[test]
    fn multi_root_roundtrip() {
        let (d, r, f, p) = fixture();
        let _guard = Writer::acquire(&r.root).unwrap();
        let b = r.backup_named_roots(&f, &p, None, || Ok(())).unwrap();
        drop(_guard);
        assert_eq!(b.generation.files, 2);
        r.restore_new(&b.generation.id, &d.path().join("restored"))
            .unwrap();
        for n in ["Desktop", "Documents"] {
            assert_eq!(
                fs::read(d.path().join("restored").join(n).join("same.txt")).unwrap(),
                n.as_bytes()
            );
        }
    }
    fn origin() -> PersonalOrigin {
        PersonalOrigin {
            source_sid: "S-1-5-21-1-2-3-1001".into(),
            source_profile: r"C:\Users\Fixture".into(),
            folders: vec!["Desktop".into(), "Documents".into()],
        }
    }
    #[test]
    fn personal_origin_archive_roundtrip() {
        let (d, r, f, p) = fixture();
        let guard = Writer::acquire(&r.root).unwrap();
        let b = r
            .backup_named_roots(&f, &p, Some(origin()), || Ok(()))
            .unwrap();
        drop(guard);
        let id = &b.generation.id;
        assert_eq!(
            r.generation_locked(id).unwrap().personal_origin,
            Some(origin())
        );
        let archive = d.path().join("fixture.ma02");
        r.export(id, &archive).unwrap();
        let imported = d.path().join("imported");
        Repository::import(&archive, &imported, b"test-password-123", false).unwrap();
        let other = Repository::open(&imported, b"test-password-123", false).unwrap();
        assert_eq!(
            other.generation_locked(id).unwrap().personal_origin,
            Some(origin())
        );
    }
    #[test]
    fn personal_origin_mismatch_never_commits() {
        let (_d, r, f, p) = fixture();
        let guard = Writer::acquire(&r.root).unwrap();
        let mut bad_origin = origin();
        bad_origin.folders = vec!["Documents".into()];
        assert!(
            r.backup_named_roots(&f, &p, Some(bad_origin), || Ok(()))
                .is_err()
        );
        drop(guard);
        assert!(r.list().unwrap().is_empty());
    }
    #[test]
    fn failed_recheck_never_commits() {
        let (_d, r, f, p) = fixture();
        let _guard = Writer::acquire(&r.root).unwrap();
        assert!(
            r.backup_named_roots(&f, &p, None, || Err(bad("changed")))
                .is_err()
        );
        drop(_guard);
        assert!(r.list().unwrap().is_empty());
    }
    #[test]
    fn failed_second_root_never_commits() {
        let (_d, r, f, mut p) = fixture();
        p[1] = p[1].join("missing");
        let _guard = Writer::acquire(&r.root).unwrap();
        assert!(r.backup_named_roots(&f, &p, None, || Ok(())).is_err());
        drop(_guard);
        assert!(r.list().unwrap().is_empty());
    }
}
