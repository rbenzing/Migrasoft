//! Explicit local MSI collection. No execution, no catalog download, no elevation.
use super::*;
use crate::install_plan::{Bundle, valid_sha};
use sha2::{Digest, Sha256};
const RECORD: &str = "migrasoft-installer-v1.json";
const MAX_RECORD: usize = 32 * 1024;
struct HashWriter(Sha256);
impl Write for HashWriter {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Repository {
    pub fn capture_installer(
        &self,
        inventory_id: &str,
        index: usize,
        source: &Path,
        expected_sha256: &str,
        approved: bool,
    ) -> io::Result<BackupReport> {
        if !approved || !valid_sha(expected_sha256) {
            return Err(bad(
                "explicit consent and independently trusted lowercase SHA-256 required",
            ));
        }
        let snapshot = self.read_app_inventory(inventory_id)?;
        if !snapshot.inventory.warnings.is_empty() {
            return Err(bad("incomplete source inventory"));
        }
        let app = snapshot
            .inventory
            .applications
            .get(index)
            .ok_or_else(|| bad("invalid source application index"))?
            .clone();
        if snapshot
            .inventory
            .applications
            .iter()
            .filter(|a| {
                a.registry_id.eq_ignore_ascii_case(&app.registry_id)
                    && a.scope == app.scope
                    && a.view == app.view
            })
            .count()
            != 1
        {
            return Err(bad("ambiguous source application"));
        }
        if !source.is_absolute()
            || source
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(bad("absolute local MSI path required"));
        }
        check_ancestors(source)?;
        let path = fs::canonicalize(source)?;
        check_ancestors(&path)?;
        if within(&path, &self.root) {
            return Err(bad("installer inside repository refused"));
        }
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| bad("invalid installer filename"))?
            .to_owned();
        let before = checked_meta(&path)?;
        if !before.is_file() {
            return Err(bad("ordinary installer file required"));
        }
        let bundle = Bundle {
            schema: 1,
            application: app,
            sha256: expected_sha256.into(),
            size: before.len(),
            filename,
        };
        bundle.validate()?;
        #[cfg(windows)]
        let mut f = {
            if !migrasoft_winfs::local_drive(
                source
                    .to_str()
                    .ok_or_else(|| bad("Unicode local path required"))?,
            ) {
                return Err(bad("local installer required"));
            }
            let f = migrasoft_winfs::open_content(&path)?;
            let (id, list) = migrasoft_winfs::inspect(&f)?;
            if id.links != 1 {
                return Err(bad("hard-linked installer refused"));
            }
            streams::check_listing(&list)?;
            f
        };
        #[cfg(not(windows))]
        let mut f = File::open(&path)?;
        if f.metadata()?.len() != before.len() || f.metadata()?.modified()? != before.modified()? {
            return Err(bad("installer changed before capture"));
        }
        let _guard = Writer::acquire(&self.root)?;
        if self.list_locked()?.len() >= MAX_GENERATIONS {
            return Err(bad("generation limit"));
        }
        let mut left = bundle.size;
        let mut buf = Zeroizing::new(vec![0u8; crypto::MAX_OBJECT]);
        let mut hash = Sha256::new();
        let mut digest = blake3::Hasher::new();
        let mut chunks = Vec::new();
        let (mut fresh, mut reused) = (0, 0);
        while left > 0 {
            let n = left.min(crypto::MAX_OBJECT as u64) as usize;
            f.read_exact(&mut buf[..n])?;
            hash.update(&buf[..n]);
            digest.update(&buf[..n]);
            let (c, new) = self.put_chunk(&buf[..n])?;
            chunks.push(c);
            fresh += u64::from(new);
            reused += u64::from(!new);
            left -= n as u64;
        }
        if f.read(&mut [0])? != 0 || hex::encode(hash.finalize()) != bundle.sha256 {
            return Err(bad(
                "installer hash or size mismatch; no generation committed",
            ));
        }
        #[cfg(windows)]
        let named_streams = {
            let native = migrasoft_winfs::inspect_msi(source)?;
            let app = &bundle.application;
            if !native.code.eq_ignore_ascii_case(&app.registry_id)
                || native.version != app.version
                || native.name != app.name
                || native.manufacturer != app.publisher
            {
                return Err(bad(
                    "MSI properties do not match archived registry identity exactly",
                ));
            }
            streams::capture(&path, &f)?
        };
        #[cfg(not(windows))]
        let named_streams = vec![];
        let after = checked_meta(&path)?;
        if after.len() != before.len()
            || after.modified()? != before.modified()?
            || f.metadata()?.modified()? != before.modified()?
        {
            return Err(bad("installer changed during capture"));
        }
        let record = Zeroizing::new(json(serde_json::to_vec(&bundle))?);
        if record.len() > MAX_RECORD {
            return Err(bad("installer record size"));
        }
        let (c, new) = self.put_chunk(&record)?;
        fresh += u64::from(new);
        reused += u64::from(!new);
        let id = hex::encode(crypt(crypto::random::<16>())?);
        let g = Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id: id.clone(),
            timestamp: now()?,
            entries: vec![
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
                Entry {
                    path: vec![bundle.filename],
                    directory: false,
                    size: bundle.size,
                    chunks,
                    digest: digest.finalize().to_hex().to_string(),
                    times: None,
                    named_streams,
                    permissions: None,
                },
            ],
        };
        g.validate(&id)?;
        let bytes = json(serde_json::to_vec(&g))?;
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
    pub fn inspect_installer(&self, id: &str, expected_sha256: &str) -> io::Result<Bundle> {
        if !valid_sha(expected_sha256) {
            return Err(bad("independent expected SHA-256 required"));
        }
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        if g.entries.len() != 2 {
            return Err(bad("not an installer bundle"));
        }
        let record = &g.entries[0];
        let package = &g.entries[1];
        if record.directory
            || record.path.len() != 1
            || record.path[0] != RECORD
            || record.size > MAX_RECORD as u64
            || !record.named_streams.is_empty()
            || record.permissions.is_some()
        {
            return Err(bad("invalid installer record"));
        }
        let mut bytes = Zeroizing::new(Vec::new());
        self.stream_file(record, &mut *bytes)?;
        let bundle: Bundle = json(serde_json::from_slice(&bytes))?;
        bundle.validate()?;
        if package.directory
            || package.path.len() != 1
            || package.path[0] != bundle.filename
            || package.size != bundle.size
            || package.permissions.is_some()
            || bundle.sha256 != expected_sha256
        {
            return Err(bad("installer bundle identity or expected hash mismatch"));
        }
        let mut hash = HashWriter(Sha256::new());
        self.stream_file(package, &mut hash)?;
        if hex::encode(hash.0.finalize()) != bundle.sha256 {
            return Err(bad("installer content hash mismatch"));
        }
        Ok(bundle)
    }
    pub fn stage_installer(
        &self,
        id: &str,
        expected_sha256: &str,
        destination: &Path,
        approved: bool,
    ) -> io::Result<Summary> {
        if !approved {
            return Err(bad("explicit staging consent required"));
        }
        #[cfg(windows)]
        if !migrasoft_winfs::local_drive(
            destination
                .to_str()
                .ok_or_else(|| bad("Unicode local path required"))?,
        ) {
            return Err(bad("local staging directory required"));
        }
        let bundle = self.inspect_installer(id, expected_sha256)?;
        // Immutable generation; restore_new performs its own authentication and non-overwrite checks.
        let summary = self.restore_new(id, destination)?;
        let package = destination.join(&bundle.filename);
        let mut hash = Sha256::new();
        let mut file = File::open(&package)?;
        let mut buf = [0u8; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        if hex::encode(hash.finalize()) != bundle.sha256 {
            return Err(bad("staged MSI hash mismatch; do not run it"));
        }
        #[cfg(windows)]
        {
            let native = migrasoft_winfs::inspect_msi(&package)?;
            let app = &bundle.application;
            if !native.code.eq_ignore_ascii_case(&app.registry_id)
                || native.version != app.version
                || native.name != app.name
                || native.manufacturer != app.publisher
            {
                return Err(bad("staged MSI identity mismatch; do not run it"));
            }
        }
        Ok(summary)
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::{
        app_migration::Snapshot,
        inventory::{Application, Inventory},
    };
    #[test]
    fn installer_bundle_roundtrip_and_hash_rejection() {
        let t = tempfile::tempdir().unwrap();
        let (r, _) =
            Repository::create(&t.path().join("repo"), b"test-password-123", false).unwrap();
        let snapshot = Snapshot::new(Inventory {
            applications: vec![Application {
                name: "Test package".into(),
                version: "1.0".into(),
                publisher: "Test".into(),
                scope: "machine".into(),
                view: "64-bit".into(),
                registry_id: "{12345678-1234-1234-1234-123456789abc}".into(),
            }],
            warnings: vec![],
        })
        .unwrap();
        let inv = r.backup_app_inventory(&snapshot).unwrap().generation.id;
        let path = t.path().join("test.msi");
        let data = b"synthetic bytes, NOT an MSI";
        fs::write(&path, data).unwrap();
        let sha = hex::encode(Sha256::digest(data));
        assert!(r.capture_installer(&inv, 0, &path, &sha, false).is_err());
        assert!(
            r.capture_installer(&inv, 0, &path, &"0".repeat(64), true)
                .is_err()
        );
        assert_eq!(r.list().unwrap().len(), 1);
        let id = r
            .capture_installer(&inv, 0, &path, &sha, true)
            .unwrap()
            .generation
            .id;
        assert_eq!(r.inspect_installer(&id, &sha).unwrap().sha256, sha);
        assert!(r.inspect_installer(&id, &"0".repeat(64)).is_err());
        let archive = t.path().join("bundle.migra");
        r.export(&id, &archive).unwrap();
        let imported = t.path().join("imported");
        Repository::import(&archive, &imported, b"test-password-123", false).unwrap();
        let r = Repository::open(&imported, b"test-password-123", false).unwrap();
        let dst = t.path().join("review");
        assert!(r.stage_installer(&id, &sha, &dst, false).is_err());
        assert!(!dst.exists());
        r.stage_installer(&id, &sha, &dst, true).unwrap();
        assert_eq!(fs::read(dst.join("test.msi")).unwrap(), data);
        assert!(r.stage_installer(&id, &sha, &dst, true).is_err());
    }
}
