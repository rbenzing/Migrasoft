//! Optional basic security descriptor capture for the same authenticated content generation.
//! No ACL writes. Quiescent trusted local trees only; no claim of VSS consistency.
use super::*;
use crate::{permissions, profile_map::ProfileChoice};

pub(super) fn capture(file: &File, enabled: bool) -> io::Result<Option<String>> {
    if !enabled {
        return Ok(None);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let metadata = file.metadata()?;
        if metadata.is_dir() && metadata.file_attributes() & 0x800 != 0 {
            return Err(bad(
                "Compressed directories with archived ACLs are unsupported",
            ));
        }
        let bytes = migrasoft_winfs::security_descriptor(file)?;
        permissions::parse_descriptor(&bytes)?;
        Ok(Some(hex::encode(bytes)))
    }
    #[cfg(not(windows))]
    {
        let _ = file;
        Err(bad("Windows permission capture required"))
    }
}
pub(super) fn open(path: &Path, enabled: bool) -> io::Result<(Option<File>, Option<String>)> {
    if !enabled {
        return Ok((None, None));
    }
    #[cfg(windows)]
    {
        check_ancestors(path)?;
        let file = migrasoft_winfs::open_metadata(path, true)?;
        let descriptor = capture(&file, true)?;
        Ok((Some(file), descriptor))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(bad("Windows permission capture required"))
    }
}
pub(super) fn recheck(
    path: &Path,
    handle: Option<&File>,
    expected: Option<&str>,
) -> io::Result<()> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let file = handle.ok_or_else(|| bad("missing permissions handle"))?;
    #[cfg(windows)]
    {
        check_ancestors(path)?;
        let second = migrasoft_winfs::open_metadata(path, true)?;
        let (before, _) = migrasoft_winfs::inspect(file)?;
        let (after, _) = migrasoft_winfs::inspect(&second)?;
        if before != after
            || capture(file, true)?.as_deref() != Some(expected)
            || capture(&second, true)?.as_deref() != Some(expected)
        {
            return Err(bad("file identity or permissions changed during backup"));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (path, file, expected);
        Err(bad("Windows permission capture required"))
    }
}
impl Repository {
    /// Review a descriptor by exact archived path, never a destination filesystem path.
    pub fn preview_entry_permissions(
        &self,
        id: &str,
        path: &[String],
        choices: &[ProfileChoice],
    ) -> io::Result<permissions::Preview> {
        let _guard = Reader::acquire(&self.root)?;
        if !crate::adapter::valid_relative(path) {
            return Err(bad("invalid archived entry path"));
        }
        let g = self.generation_locked(id)?;
        let e = g
            .entries
            .iter()
            .find(|e| e.path.as_slice() == path)
            .ok_or_else(|| bad("archived entry not found"))?;
        let descriptor = permissions::decode_descriptor(
            e.permissions
                .as_deref()
                .ok_or_else(|| bad("entry has no archived permissions"))?,
        )?;
        permissions::preview_descriptor(e.path.join("\\"), e.directory, descriptor, choices)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_manifest_roundtrip_and_restore_block() {
        let raw = r#"{"path":["a"],"directory":true,"size":0,"chunks":[],"digest":""}"#;
        let mut entry: Entry = serde_json::from_str(raw).unwrap();
        assert!(entry.permissions.is_none());
        assert_eq!(serde_json::to_string(&entry).unwrap(), raw);
        entry.permissions = Some(hex::encode(permissions::tests::fixture()));
        let id = "a".repeat(32);
        let g = Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id: id.clone(),
            timestamp: 1,
            entries: vec![entry],
        };
        g.validate(&id).unwrap();
        let loaded: Generation = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        loaded.validate(&id).unwrap();
        assert_eq!(loaded.entries, g.entries);
        assert!(timestamps::preflight(loaded.entries.iter()).is_err());
        let mut mixed = loaded.clone();
        let mut child = mixed.entries[0].clone();
        child.path.push("b".into());
        child.permissions = None;
        mixed.entries.push(child);
        assert!(mixed.validate(&id).is_err());
        let mut corrupted = loaded;
        corrupted.entries[0].permissions = Some("00".into());
        assert!(corrupted.validate(&id).is_err());
    }
    #[test]
    fn acl_archive_preview_without_writes() {
        let d = tempfile::tempdir().unwrap();
        let pass = b"fixture-password";
        let (repo, _) = Repository::create(&d.path().join("repo"), pass, false).unwrap();
        let id = "b".repeat(32);
        let entry = Entry {
            path: vec!["Tree".into()],
            directory: true,
            size: 0,
            chunks: vec![],
            digest: String::new(),
            times: None,
            named_streams: vec![],
            permissions: Some(hex::encode(permissions::tests::fixture())),
        };
        let g = Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id: id.clone(),
            timestamp: 1,
            entries: vec![entry],
        };
        g.validate(&id).unwrap();
        publish(
            &repo.root.join("commits"),
            &id,
            &crypt(crypto::seal(
                &repo.key,
                &repo.repo,
                &json(serde_json::to_vec(&g)).unwrap(),
            ))
            .unwrap(),
        )
        .unwrap();
        let p = repo
            .preview_entry_permissions(&id, &["Tree".into()], &[])
            .unwrap();
        assert_eq!(p.unresolved, 1);
        assert!(
            repo.preview_entry_permissions(&id, &["..".into()], &[])
                .is_err()
        );
        let archive = d.path().join("tree.migra");
        repo.export(&id, &archive).unwrap();
        let imported = d.path().join("imported");
        Repository::import(&archive, &imported, pass, false).unwrap();
        let imported = Repository::open(&imported, pass, false).unwrap();
        assert_eq!(
            imported
                .preview_entry_permissions(&id, &["Tree".into()], &[])
                .unwrap()
                .descriptor,
            p.descriptor
        );
        let dest = d.path().join("restore");
        assert!(imported.restore_new(&id, &dest).is_err());
        assert!(!dest.exists());
        assert!(imported.preview_restore(&id, &dest, &[]).is_err());
        assert!(!dest.exists());
    }
    #[cfg(windows)]
    #[test]
    fn capture_tree_permissions_on_windows() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("Tree");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("hello.txt"), b"hello").unwrap();
        let (repo, _) =
            Repository::create(&d.path().join("repo"), b"fixture-password", false).unwrap();
        assert!(repo.backup_with_permissions(&src, false).is_err());
        let r = repo.backup_with_permissions(&src, true).unwrap();
        let g = repo.generation_locked(&r.generation.id).unwrap();
        assert_eq!(g.entries.len(), 2);
        assert!(g.entries.iter().all(|e| e.permissions.is_some()));
        repo.verify(&g.id).unwrap();
    }
}
