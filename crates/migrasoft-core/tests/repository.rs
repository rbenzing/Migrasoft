use migrasoft_core::repository::Repository;
use std::fs;
const PASSWORD: &[u8] = b"test fixture password only";
#[test]
fn backup_incremental_restore_and_recovery() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("empty")).unwrap();
    fs::write(source.join("a.txt"), b"alpha").unwrap();
    fs::write(source.join("zero"), b"").unwrap();
    let path = root.join("repo");
    let (r, token) = Repository::create(&path, PASSWORD, true).unwrap();
    let first = r.backup(&source).unwrap();
    assert_eq!(first.generation.files, 2);
    assert_eq!(first.new_chunks, 1);
    assert_eq!(first.reused_chunks, 0);
    assert_eq!(r.verify(&first.generation.id).unwrap().bytes, 5);
    fs::write(source.join("b.txt"), b"beta").unwrap();
    fs::remove_file(source.join("zero")).unwrap();
    let second = r.backup(&source).unwrap();
    assert_eq!(second.new_chunks, 1);
    assert_eq!(second.reused_chunks, 1);
    assert_eq!(r.list().unwrap().len(), 2);
    drop(r);
    assert!(Repository::open(&path, b"wrong", false).is_err());
    let token = token.unwrap();
    let r = Repository::open(&path, token.as_bytes(), true).unwrap();
    let a = root.join("restore-a");
    let b = root.join("restore-b");
    r.restore_new(&first.generation.id, &a).unwrap();
    r.restore_new(&second.generation.id, &b).unwrap();
    assert_eq!(fs::read(a.join("a.txt")).unwrap(), b"alpha");
    assert!(a.join("empty").is_dir());
    assert!(a.join("zero").is_file());
    assert!(!b.join("zero").exists());
    assert_eq!(fs::read(b.join("b.txt")).unwrap(), b"beta");
    assert!(r.restore_new(&second.generation.id, &a).is_err());
    assert!(!a.join(".migrasoft-incomplete").exists());
}
#[test]
fn corruption_blocks_restore_and_reuse() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("file"), b"data").unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    let g = r.backup(&source).unwrap();
    let object = fs::read_dir(path.join("objects"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut b = fs::read(&object).unwrap();
    let i = b.len() - 1;
    b[i] ^= 1;
    fs::write(object, b).unwrap();
    assert!(r.verify(&g.generation.id).is_err());
    let dest = root.join("new");
    assert!(r.restore_new(&g.generation.id, &dest).is_err());
    assert!(!dest.exists());
    assert!(r.backup(&source).is_err());
    assert_eq!(r.list().unwrap().len(), 1);
}
#[test]
fn invalid_id_lock_and_overlap() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    assert!(r.generation("../repo.header").is_err());
    assert!(r.backup(&root).is_err());
    assert!(Repository::create(&path, PASSWORD, false).is_err());
    fs::write(path.join("writer.lock"), b"stale").unwrap();
    assert!(r.backup(&source).is_err());
    assert!(r.list().is_err());
    fs::remove_file(path.join("writer.lock")).unwrap();
    assert!(r.backup(&source).is_ok());
}
#[test]
fn multi_chunk_and_tampered_manifest() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    let data = vec![42u8; 4 * 1024 * 1024 + 11];
    fs::write(source.join("large"), &data).unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    let g = r.backup(&source).unwrap();
    assert_eq!(g.new_chunks, 2);
    let dest = root.join("dest");
    r.restore_new(&g.generation.id, &dest).unwrap();
    assert_eq!(fs::read(dest.join("large")).unwrap(), data);
    let commit = path.join("commits").join(&g.generation.id);
    let mut b = fs::read(&commit).unwrap();
    b[60] ^= 1;
    fs::write(commit, b).unwrap();
    assert!(r.list().is_err());
}
#[cfg(unix)]
#[test]
fn rejects_symlink_and_does_not_commit() {
    use std::os::unix::fs::symlink;
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    symlink(&root, source.join("escape")).unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    assert!(r.backup(&source).is_err());
    assert!(r.list().unwrap().is_empty());
}
#[test]
fn portable_archive_roundtrip_and_truncation() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("a"), b"same").unwrap();
    fs::write(source.join("b"), b"same").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&source).unwrap();
    let archive = root.join("backup.migra");
    r.export(&g.generation.id, &archive).unwrap();
    assert!(r.export(&g.generation.id, &archive).is_err());
    let imported = root.join("import");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    let r = Repository::open(&imported, PASSWORD, false).unwrap();
    r.verify(&g.generation.id).unwrap();
    r.restore_new(&g.generation.id, &root.join("restored"))
        .unwrap();
    assert_eq!(fs::read(root.join("restored/a")).unwrap(), b"same");
    let mut data = fs::read(&archive).unwrap();
    data.pop();
    let broken = root.join("broken.migra");
    fs::write(&broken, data).unwrap();
    let partial = root.join("partial");
    assert!(Repository::import(&broken, &partial, PASSWORD, false).is_err());
    assert!(!partial.join("repo.header").exists());
    assert!(Repository::import(&archive, &root.join("wrong"), b"bad", false).is_err());
    assert!(!root.join("wrong").exists());
}

#[test]
fn audit_reports_orphans_without_deleting() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("file"), b"data").unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    r.backup(&source).unwrap();
    let orphan = path.join("objects").join("f".repeat(64));
    fs::write(&orphan, b"orphan fixture").unwrap();
    let pending = path.join("objects/.pending-fixture");
    fs::write(&pending, b"partial").unwrap();
    let report = r.audit().unwrap();
    assert_eq!(report.generations, 1);
    assert_eq!(report.referenced_objects, 1);
    assert_eq!(report.orphan_objects, 1);
    assert_eq!(report.pending_files, 1);
    assert!(orphan.exists() && pending.exists());
    fs::write(path.join("writer.lock"), b"busy").unwrap();
    assert!(r.audit().is_err());
}

#[test]
fn selective_restore_preview_and_resume() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::create_dir(src.join("sub")).unwrap();
    fs::write(src.join("sub/a"), b"alpha").unwrap();
    fs::write(src.join("sub/b"), b"beta").unwrap();
    fs::write(src.join("other"), b"other").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap().generation.id;
    let dest = root.join("recovered");
    let paths = vec![vec!["sub".into(), "a".into()]];
    let p = r.preview_restore(&g, &dest, &paths).unwrap();
    assert_eq!((p.files, p.directories, p.bytes), (1, 1, 5));
    assert!(
        r.restore_selected(&g, &dest, &paths, "wrong", false)
            .is_err()
    );
    assert!(!dest.exists());
    let out = r
        .restore_selected(&g, &dest, &paths, &p.plan_id, false)
        .unwrap();
    assert_eq!(out.newly_restored, 1);
    assert!(!dest.join("sub/b").exists());
    assert!(!dest.join("other").exists());
    // Simulate an interruption after publishing the first file but before final receipt.
    fs::remove_file(dest.join(".migrasoft-restore/complete")).unwrap();
    let out = r
        .restore_selected(&g, &dest, &paths, &p.plan_id, true)
        .unwrap();
    assert_eq!((out.already_verified, out.newly_restored), (1, 0));
    assert_eq!(fs::read(dest.join("sub/a")).unwrap(), b"alpha");
    // Idempotent completed receipt, no mutation.
    assert_eq!(
        r.restore_selected(&g, &dest, &paths, &p.plan_id, true)
            .unwrap()
            .newly_restored,
        0
    );
    fs::write(dest.join("sub/a"), b"changed").unwrap();
    assert!(
        r.restore_selected(&g, &dest, &paths, &p.plan_id, true)
            .is_err()
    );
    assert_eq!(fs::read(dest.join("sub/a")).unwrap(), b"changed");
}
#[test]
fn selective_resume_rejects_wrong_plan_foreign_entries_and_tampered_journal() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a"), b"a").unwrap();
    fs::write(src.join("b"), b"b").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&src).unwrap().generation.id;
    let dest = root.join("dest");
    let p = r.preview_restore(&id, &dest, &[]).unwrap();
    r.restore_selected(&id, &dest, &[], &p.plan_id, false)
        .unwrap();
    let paths = vec![vec!["a".into()]];
    let q = r.preview_restore(&id, &dest, &paths).unwrap();
    assert!(
        r.restore_selected(&id, &dest, &paths, &q.plan_id, true)
            .is_err()
    );
    fs::write(dest.join("unrelated"), b"keep").unwrap();
    assert!(
        r.restore_selected(&id, &dest, &[], &p.plan_id, true)
            .is_err()
    );
    assert_eq!(fs::read(dest.join("unrelated")).unwrap(), b"keep");
    fs::remove_file(dest.join("unrelated")).unwrap();
    let journal = dest.join(".migrasoft-restore/plan");
    let mut bytes = fs::read(&journal).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&journal, bytes).unwrap();
    assert!(
        r.restore_selected(&id, &dest, &[], &p.plan_id, true)
            .is_err()
    );
}
#[test]
fn selective_resume_recovers_missing_uncommitted_files() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a"), b"a").unwrap();
    fs::write(src.join("b"), b"b").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&src).unwrap().generation.id;
    let dest = root.join("dest");
    let p = r.preview_restore(&id, &dest, &[]).unwrap();
    r.restore_selected(&id, &dest, &[], &p.plan_id, false)
        .unwrap();
    fs::remove_file(dest.join(".migrasoft-restore/complete")).unwrap();
    fs::remove_file(dest.join("b")).unwrap();
    fs::write(
        dest.join(".migrasoft-restore/pending-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        b"unfinished",
    )
    .unwrap();
    let out = r
        .restore_selected(&id, &dest, &[], &p.plan_id, true)
        .unwrap();
    assert_eq!(
        (out.already_verified, out.newly_restored, out.pending_files),
        (1, 1, 1)
    );
    assert_eq!(fs::read(dest.join("b")).unwrap(), b"b");
    assert!(
        dest.join(".migrasoft-restore/pending-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .exists()
    );
}
#[test]
fn selective_rejects_missing_duplicate_unsafe_and_overlap() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a"), b"a").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&src).unwrap().generation.id;
    let dest = root.join("dest");
    for paths in [
        vec![vec!["missing".into()]],
        vec![vec!["..".into()]],
        vec![vec!["a".into()], vec!["a".into()]],
    ] {
        assert!(r.preview_restore(&id, &dest, &paths).is_err());
    }
    assert!(
        r.preview_restore(&id, &root.join("repo/inside"), &[])
            .is_err()
    );
}

#[test]
fn preferences_repository_roundtrip_and_dedup() {
    use migrasoft_core::{
        repository::Repository,
        settings::{Observation, RULES, Snapshot},
    };
    use std::collections::BTreeMap;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("repo");
    let (repo, _) = Repository::create(&root, b"test password long", false).unwrap();
    let mut snap = Snapshot {
        schema: 1,
        values: BTreeMap::new(),
        omitted: RULES[..migrasoft_core::settings::LEGACY_RULE_COUNT]
            .iter()
            .map(|r| (r.id.to_string(), Observation::Missing))
            .collect(),
    };
    assert!(repo.backup_settings(&snap).is_err());
    snap.omitted.remove(RULES[0].id);
    snap.values.insert(RULES[0].id.into(), 1);
    let first = repo.backup_settings(&snap).unwrap();
    let second = repo.backup_settings(&snap).unwrap();
    assert_eq!(first.new_chunks, 1);
    assert_eq!(second.reused_chunks, 1);
    assert_eq!(repo.read_settings(&first.generation.id).unwrap(), snap);
    assert_eq!(repo.verify(&second.generation.id).unwrap().files, 1);
    let archive = temp.path().join("prefs.migra");
    repo.export(&first.generation.id, &archive).unwrap();
    let imported = temp.path().join("imported");
    Repository::import(&archive, &imported, b"test password long", false).unwrap();
    assert_eq!(
        Repository::open(&imported, b"test password long", false)
            .unwrap()
            .read_settings(&first.generation.id)
            .unwrap(),
        snap
    );
}

#[cfg(windows)]
#[test]
fn windows_oversized_named_stream_blocks_generation_and_preserves_previous_backup() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let file = src.join("file.txt");
    fs::write(&file, b"base").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let first = r.backup(&src).unwrap();
    let stream = src.join("file.txt:extra");
    let metadata = vec![42u8; 65537];
    fs::write(&stream, &metadata).unwrap();
    assert!(r.backup(&src).is_err());
    assert_eq!(r.list().unwrap().len(), 1);
    assert_eq!(fs::read(stream).unwrap(), metadata);
    r.verify(&first.generation.id).unwrap();
}
#[cfg(windows)]
#[test]
fn windows_incomplete_hardlink_group_blocks_generation() {
    // Complete groups inside the source are preserved since 0.10.62; a link that escapes the source must still block.
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file"), b"base").unwrap();
    fs::hard_link(src.join("file"), root.join("alias")).unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    assert!(r.backup(&src).is_err());
    assert!(r.list().unwrap().is_empty());
    assert_eq!(fs::read(root.join("alias")).unwrap(), b"base");
}

#[test]
fn app_inventory_and_vscode_roundtrip() {
    use migrasoft_core::{
        app_migration::Snapshot,
        inventory::{Application, Inventory},
    };
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("User");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("settings.json"), b"{ // JSONC\n}").unwrap();
    fs::write(src.join("keybindings.json"), b"[]").unwrap();
    fs::write(src.join("secret.txt"), b"never selected").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let s = Snapshot::new(Inventory {
        applications: vec![Application {
            name: "Editor".into(),
            version: "1".into(),
            publisher: "Vendor".into(),
            scope: "machine".into(),
            view: "64-bit".into(),
            registry_id: "fixture".into(),
        }],
        warnings: vec![],
    })
    .unwrap();
    let g = r.backup_app_inventory(&s).unwrap();
    assert_eq!(
        r.read_app_inventory(&g.generation.id)
            .unwrap()
            .inventory
            .applications,
        s.inventory.applications
    );
    assert!(r.backup_vscode(&src, &["secret.txt".into()], true).is_err());
    assert!(
        r.backup_vscode(&src, &["settings.json".into()], false)
            .is_err()
    );
    assert!(
        r.backup_vscode(
            &src,
            &["settings.json".into(), "settings.json".into()],
            true
        )
        .is_err()
    );
    assert_eq!(r.list().unwrap().len(), 1);
    let g = r
        .backup_vscode(
            &src,
            &["settings.json".into(), "keybindings.json".into()],
            true,
        )
        .unwrap();
    assert!(r.read_app_inventory(&g.generation.id).is_err());
    let out = root.join("review");
    r.restore_new(&g.generation.id, &out).unwrap();
    assert_eq!(
        fs::read(out.join("settings.json")).unwrap(),
        b"{ // JSONC\n}"
    );
    assert!(!out.join("secret.txt").exists());
    assert_eq!(fs::read(out.join("keybindings.json")).unwrap(), b"[]");
}
#[test]
fn vscode_missing_and_oversized_files_do_not_commit() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("User");
    fs::create_dir(&src).unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    assert!(
        r.backup_vscode(&src, &["settings.json".into()], true)
            .is_err()
    );
    fs::write(src.join("settings.json"), vec![0; 512 * 1024 + 1]).unwrap();
    assert!(
        r.backup_vscode(&src, &["settings.json".into()], true)
            .is_err()
    );
    assert!(r.list().unwrap().is_empty());
}

#[test]
fn compressed_repository_export_import_and_legacy_rejection() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let raw = vec![17; 2 * 1024 * 1024];
    fs::write(src.join("large"), &raw).unwrap();
    fs::write(src.join("small"), b"small").unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    let a = r.backup(&src).unwrap();
    let b = r.backup(&src).unwrap();
    assert_eq!(a.new_chunks, 2);
    assert_eq!(b.reused_chunks, 2);
    let objects: Vec<_> = fs::read_dir(path.join("objects"))
        .unwrap()
        .map(|e| fs::read(e.unwrap().path()).unwrap())
        .collect();
    assert!(objects.iter().any(|o| o.starts_with(b"MPC1")));
    assert!(objects.iter().any(|o| o.starts_with(b"MPO1")));
    r.audit().unwrap();
    let archive = root.join("test.migra");
    r.export(&a.generation.id, &archive).unwrap();
    let mut bytes = fs::read(&archive).unwrap();
    assert_eq!(&bytes[..4], b"MA02");
    assert!(bytes.len() < raw.len() / 10);
    let imported = root.join("imported");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    let restored = root.join("restored");
    Repository::open(&imported, PASSWORD, false)
        .unwrap()
        .restore_new(&a.generation.id, &restored)
        .unwrap();
    assert_eq!(fs::read(restored.join("large")).unwrap(), raw);
    assert_eq!(fs::read(restored.join("small")).unwrap(), b"small");
    bytes[..4].copy_from_slice(b"MA01");
    let bad = root.join("bad.migra");
    fs::write(&bad, bytes).unwrap();
    let rejected = root.join("rejected");
    assert!(Repository::import(&bad, &rejected, PASSWORD, false).is_err());
    assert!(!rejected.join("repo.header").exists());
}

#[test]
fn legacy_raw_archive_still_imports() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("small"), b"legacy raw").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap();
    let archive = root.join("raw.migra");
    r.export(&g.generation.id, &archive).unwrap();
    let mut bytes = fs::read(&archive).unwrap();
    bytes[..4].copy_from_slice(b"MA01");
    fs::write(&archive, bytes).unwrap();
    let imported = root.join("imported");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    Repository::open(&imported, PASSWORD, false)
        .unwrap()
        .verify(&g.generation.id)
        .unwrap();
}

#[test]
fn retention_reversible_and_audit_protects_retired_chunks() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    fs::write(src.join("file"), b"first").unwrap();
    r.backup(&src).unwrap();
    fs::write(src.join("file"), b"second").unwrap();
    r.backup(&src).unwrap();
    let p = r.preview_retention(1).unwrap();
    assert_eq!(p.active.len(), 2);
    let id = p.suggested_retire[0].clone();
    let q = r.change_retention(1, &id, false, &p.plan_id).unwrap();
    assert_eq!(q.active.len(), 1);
    assert_eq!(q.retired.len(), 1);
    assert!(r.generation(&id).is_err());
    let a = r.audit().unwrap();
    assert_eq!(
        (
            a.generations,
            a.retired_generations,
            a.referenced_objects,
            a.orphan_objects
        ),
        (1, 1, 2, 0)
    );
    let q = r.change_retention(1, &id, true, &q.plan_id).unwrap();
    assert_eq!(q.active.len(), 2);
    assert!(q.retired.is_empty());
    r.verify(&id).unwrap();
}
#[test]
fn retention_rejects_newest_invalid_policy_and_stale_preview() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a"), b"a").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    r.backup(&src).unwrap();
    assert!(r.preview_retention(0).is_err());
    assert!(r.preview_retention(10001).is_err());
    let p = r.preview_retention(1).unwrap();
    assert!(
        r.change_retention(1, &p.active[0].id, false, &p.plan_id)
            .is_err()
    );
    r.backup(&src).unwrap();
    let q = r.preview_retention(1).unwrap();
    assert!(
        r.change_retention(1, &q.suggested_retire[0], false, &p.plan_id)
            .is_err()
    );
    assert!(
        r.change_retention(2, &q.suggested_retire[0], false, &q.plan_id)
            .is_err()
    );
    assert_eq!(r.list().unwrap().len(), 2);
}
#[test]
fn retention_rejects_tamper_and_preserves_commits() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a"), b"a").unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    r.backup(&src).unwrap();
    r.backup(&src).unwrap();
    let p = r.preview_retention(1).unwrap();
    let id = &p.suggested_retire[0];
    let chunk = r.generation(id).unwrap().entries[0].chunks[0].clone();
    let file = path.join("objects").join(chunk);
    let mut data = fs::read(&file).unwrap();
    data[0] ^= 1;
    fs::write(file, data).unwrap();
    assert!(r.change_retention(1, id, false, &p.plan_id).is_err());
    assert!(path.join("commits").join(id).is_file());
    assert!(r.audit().is_err());
}
#[test]
fn retention_duplicate_commit_and_busy_lock_fail_closed() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    let id = r.backup(&src).unwrap().generation.id;
    fs::create_dir(path.join("retired")).unwrap();
    fs::copy(
        path.join("commits").join(&id),
        path.join("retired").join(&id),
    )
    .unwrap();
    assert!(r.preview_retention(1).is_err());
    assert!(r.audit().is_err());
    fs::remove_file(path.join("retired").join(&id)).unwrap();
    fs::write(path.join("writer.lock"), b"busy").unwrap();
    assert!(r.preview_retention(1).is_err());
}
#[test]
fn retention_keeps_orphans_and_reports_bytes() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    let orphan = path.join("objects").join("a".repeat(64));
    fs::write(&orphan, b"unknown").unwrap();
    let report = r.audit().unwrap();
    assert_eq!((report.orphan_objects, report.orphan_bytes), (1, 7));
    assert!(orphan.exists());
}

#[test]
fn orphan_cleanup_preserves_active_retired_and_requires_fresh_approval() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    fs::write(src.join("file"), b"keep one").unwrap();
    r.backup(&src).unwrap();
    fs::write(src.join("file"), b"keep two").unwrap();
    r.backup(&src).unwrap();
    let p = r.preview_retention(1).unwrap();
    let retired = p.suggested_retire[0].clone();
    r.change_retention(1, &retired, false, &p.plan_id).unwrap();
    fs::write(src.join("file"), b"orphan fixture").unwrap();
    let orphan = r.backup(&src).unwrap().generation.id;
    fs::remove_file(path.join("commits").join(orphan)).unwrap();
    let p = r.preview_cleanup().unwrap();
    assert_eq!(p.objects, 1);
    assert!(r.cleanup_orphans(&p.plan_id, false).is_err());
    assert!(r.cleanup_orphans("invalid", true).is_err());
    let report = r.cleanup_orphans(&p.plan_id, true).unwrap();
    assert_eq!(report.removed, 1);
    assert_eq!(report.bytes, p.bytes);
    assert_eq!(r.audit().unwrap().orphan_objects, 0);
    assert_eq!(r.audit().unwrap().retired_generations, 1);
    assert!(r.cleanup_orphans(&p.plan_id, true).is_err());
}
#[test]
fn cleanup_rejects_pending_and_foreign_objects() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    let p = r.preview_cleanup().unwrap();
    let pending = path.join("commits/.pending-test");
    fs::write(&pending, b"partial").unwrap();
    assert!(r.preview_cleanup().is_err());
    assert!(r.cleanup_orphans(&p.plan_id, true).is_err());
    fs::remove_file(pending).unwrap();
    let foreign = path.join("objects").join("f".repeat(64));
    fs::write(&foreign, b"invalid ciphertext").unwrap();
    assert!(r.preview_cleanup().is_err());
    assert!(foreign.exists());
}
#[test]
fn repository_api_respects_external_shared_and_exclusive_locks() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let path = root.join("repo");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    let id = r.backup(&src).unwrap().generation.id;
    let p = r.preview_cleanup().unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.join("writer.lock"))
        .unwrap();
    fs2::FileExt::try_lock_shared(&lock).unwrap();
    assert!(r.verify(&id).is_ok());
    assert!(r.backup(&src).is_err());
    assert!(r.cleanup_orphans(&p.plan_id, true).is_err());
    fs2::FileExt::unlock(&lock).unwrap();
    fs2::FileExt::try_lock_exclusive(&lock).unwrap();
    assert!(r.list().is_err());
    assert!(r.verify(&id).is_err());
    assert!(r.export(&id, &root.join("a.migra")).is_err());
    assert!(r.restore_new(&id, &root.join("out")).is_err());
    drop(lock);
    assert!(r.verify(&id).is_ok());
}

#[cfg(windows)]
#[test]
fn windows_timestamps_full_selective_and_archive_roundtrip() {
    use std::os::windows::fs::MetadataExt;
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("source");
    let dir = src.join("nested");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("file.txt");
    fs::write(&file, b"timestamp fixture").unwrap();
    let a = 133_900_000_000_000_001u64;
    let b = a + 12345;
    migrasoft_winfs::set_basic_times(&file, a, b, false).unwrap();
    migrasoft_winfs::set_basic_times(&dir, a + 10, b + 20, true).unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap();
    let id = &g.generation.id;
    let check = |p: &std::path::Path| {
        let f = fs::metadata(p.join("nested/file.txt")).unwrap();
        assert_eq!((f.creation_time(), f.last_write_time()), (a, b));
        let d = fs::metadata(p.join("nested")).unwrap();
        assert_eq!((d.creation_time(), d.last_write_time()), (a + 10, b + 20));
    };
    let dest = root.join("restored");
    r.restore_new(id, &dest).unwrap();
    check(&dest);
    let selective = root.join("selected");
    let paths = vec![vec!["nested".into(), "file.txt".into()]];
    let p = r.preview_restore(id, &selective, &paths).unwrap();
    r.restore_selected(id, &selective, &paths, &p.plan_id, false)
        .unwrap();
    check(&selective);
    r.restore_selected(id, &selective, &paths, &p.plan_id, true)
        .unwrap();
    migrasoft_winfs::set_basic_times(&selective.join("nested/file.txt"), a, b + 30, false).unwrap();
    assert!(
        r.restore_selected(id, &selective, &paths, &p.plan_id, true)
            .is_err()
    );
    assert_eq!(
        fs::metadata(selective.join("nested/file.txt"))
            .unwrap()
            .last_write_time(),
        b + 30
    );
    let archive = root.join("times.migra");
    r.export(id, &archive).unwrap();
    let import = root.join("import");
    Repository::import(&archive, &import, PASSWORD, false).unwrap();
    let third = root.join("third");
    Repository::open(&import, PASSWORD, false)
        .unwrap()
        .restore_new(id, &third)
        .unwrap();
    check(&third);
}

#[cfg(windows)]
#[test]
fn windows_basic_attributes_full_selective_and_archive_roundtrip() {
    use migrasoft_winfs::{BASIC_ATTRIBUTE_MASK, set_basic_metadata};
    use std::os::windows::fs::MetadataExt;
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("source");
    let dir = src.join("folder");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("file.txt");
    fs::write(&file, b"attribute fixture").unwrap();
    let a = 133_900_000_000_000_001u64;
    let b = a + 12345;
    // Hidden/system/archive on a file and hidden on a directory. No read-only cleanup complications.
    set_basic_metadata(&file, a, b, 0x26, false).unwrap();
    set_basic_metadata(&dir, a + 10, b + 20, 2, true).unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap();
    let id = &g.generation.id;
    let check = |p: &std::path::Path| {
        let f = fs::metadata(p.join("folder/file.txt")).unwrap();
        assert_eq!(f.file_attributes() & BASIC_ATTRIBUTE_MASK, 0x26);
        assert_eq!((f.creation_time(), f.last_write_time()), (a, b));
        let d = fs::metadata(p.join("folder")).unwrap();
        assert_eq!(d.file_attributes() & BASIC_ATTRIBUTE_MASK, 2);
    };
    let dest = root.join("restored");
    r.restore_new(id, &dest).unwrap();
    check(&dest);
    let selected = root.join("selected");
    let paths = vec![vec!["folder".into()]];
    let p = r.preview_restore(id, &selected, &paths).unwrap();
    r.restore_selected(id, &selected, &paths, &p.plan_id, false)
        .unwrap();
    check(&selected);
    set_basic_metadata(&selected.join("folder/file.txt"), a, b, 0, false).unwrap();
    assert!(
        r.restore_selected(id, &selected, &paths, &p.plan_id, true)
            .is_err()
    );
    assert_eq!(
        fs::metadata(selected.join("folder/file.txt"))
            .unwrap()
            .file_attributes()
            & BASIC_ATTRIBUTE_MASK,
        0
    );
    let archive = root.join("attrs.migra");
    r.export(id, &archive).unwrap();
    let import = root.join("import");
    Repository::import(&archive, &import, PASSWORD, false).unwrap();
    let third = root.join("third");
    Repository::open(&import, PASSWORD, false)
        .unwrap()
        .restore_new(id, &third)
        .unwrap();
    check(&third);
}

#[cfg(windows)]
#[test]
fn windows_named_stream_roundtrip_and_tamper_detection() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file.txt"), b"base").unwrap();
    let marker = b"[ZoneTransfer]\r\nZoneId=3\r\n";
    fs::write(src.join("file.txt:Zone.Identifier"), marker).unwrap();
    fs::write(src.join("file.txt:empty"), b"").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap();
    let id = &g.generation.id;
    assert_eq!(g.generation.bytes, 4 + marker.len() as u64);
    assert_eq!(r.generation(id).unwrap().entries[0].named_streams.len(), 2);
    r.audit().unwrap();
    let a = root.join("full");
    r.restore_new(id, &a).unwrap();
    assert_eq!(
        fs::read(a.join("file.txt:Zone.Identifier")).unwrap(),
        marker
    );
    assert!(fs::read(a.join("file.txt:empty")).unwrap().is_empty());
    let b = root.join("selected");
    let preview = r.preview_restore(id, &b, &[]).unwrap();
    r.restore_selected(id, &b, &[], &preview.plan_id, false)
        .unwrap();
    assert_eq!(
        fs::read(b.join("file.txt:Zone.Identifier")).unwrap(),
        marker
    );
    r.restore_selected(id, &b, &[], &preview.plan_id, true)
        .unwrap();
    fs::write(b.join("file.txt:Zone.Identifier"), b"changed").unwrap();
    assert!(
        r.restore_selected(id, &b, &[], &preview.plan_id, true)
            .is_err()
    );
    let archive = root.join("streams.migra");
    r.export(id, &archive).unwrap();
    let repo = root.join("import");
    Repository::import(&archive, &repo, PASSWORD, false).unwrap();
    let c = root.join("imported-restore");
    Repository::open(&repo, PASSWORD, false)
        .unwrap()
        .restore_new(id, &c)
        .unwrap();
    assert_eq!(
        fs::read(c.join("file.txt:Zone.Identifier")).unwrap(),
        marker
    );
}

#[test]
fn settings_v3_roundtrip_and_legacy_comparison() {
    use migrasoft_core::{
        repository::Repository,
        settings::{self, Observation, RULES, Snapshot},
    };
    use std::collections::BTreeMap;
    let temp = tempfile::tempdir().unwrap();
    let (root, _) =
        Repository::create(&temp.path().join("repo"), b"test password long", false).unwrap();
    let mut s = Snapshot {
        schema: settings::CURRENT_SCHEMA,
        values: BTreeMap::new(),
        omitted: RULES
            .iter()
            .map(|r| (r.id.to_string(), Observation::Missing))
            .collect(),
    };
    for id in [
        "mouse.swap_buttons",
        "explorer.checkbox_selection",
        "keys.sticky_shortcut",
    ] {
        s.omitted.remove(id);
        s.values.insert(id.into(), 1);
    }
    s.omitted.remove("mouse.wheel_lines");
    s.values.insert("mouse.wheel_lines".into(), u32::MAX);
    let g = root.backup_settings(&s).unwrap();
    assert_eq!(root.read_settings(&g.generation.id).unwrap(), s);
    let archive = temp.path().join("prefs.migra");
    root.export(&g.generation.id, &archive).unwrap();
    let imported = temp.path().join("imported");
    Repository::import(&archive, &imported, b"test password long", false).unwrap();
    assert_eq!(
        Repository::open(&imported, b"test password long", false)
            .unwrap()
            .read_settings(&g.generation.id)
            .unwrap(),
        s
    );
    let prior_rules = settings::rules_for_schema(2).unwrap();
    let mut prior = s.clone();
    prior.schema = 2;
    for r in &RULES[prior_rules.len()..] {
        prior.values.remove(r.id);
        prior.omitted.remove(r.id);
    }
    let prior_generation = root.backup_settings(&prior).unwrap();
    assert_eq!(
        root.read_settings(&prior_generation.generation.id).unwrap(),
        prior
    );
    let rows = settings::compare(&prior, &s).unwrap();
    assert_eq!(
        rows.iter()
            .find(|r| r.id == "keys.sticky_shortcut")
            .unwrap()
            .status,
        settings::Difference::SourceUnavailable
    );
    let mut legacy = s.clone();
    legacy.schema = 1;
    for r in &RULES[settings::LEGACY_RULE_COUNT..] {
        legacy.values.remove(r.id);
        legacy.omitted.remove(r.id);
    }
    assert!(legacy.validate().is_ok());
    let rows = settings::compare(&legacy, &s).unwrap();
    assert_eq!(
        rows.iter()
            .find(|r| r.id == "explorer.checkbox_selection")
            .unwrap()
            .status,
        settings::Difference::SourceUnavailable
    );
}

#[test]
fn capacity_and_component_prefix_selection() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::create_dir(src.join("a")).unwrap();
    fs::create_dir(src.join("ab")).unwrap();
    fs::write(src.join("a/one"), b"123").unwrap();
    fs::write(src.join("a/two"), b"4567").unwrap();
    fs::write(src.join("ab/other"), b"exclude").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap();
    let dest = root.join("out");
    let paths = vec![
        vec!["a".to_string()],
        vec!["a".to_string(), "one".to_string()],
    ];
    let cap = r.restore_capacity(&g.generation.id, &dest, &paths).unwrap();
    assert_eq!(cap.logical_bytes, 7);
    assert!(!dest.exists());
    let preview = r.preview_restore(&g.generation.id, &dest, &paths).unwrap();
    assert_eq!(preview.files, 2);
    assert_eq!(preview.directories, 1);
    assert_eq!(preview.bytes, 7);
    r.restore_selected(&g.generation.id, &dest, &paths, &preview.plan_id, false)
        .unwrap();
    assert!(!dest.join("ab").exists());
    assert!(r.restore_capacity(&g.generation.id, &dest, &paths).is_err());
}
#[cfg(windows)]
#[test]
fn permission_backup_can_export_without_authorizing_acl_restore() {
    // Permission capture accepts only ordinary drive paths, so drop the verbatim \\?\ prefix that canonicalize() adds.
    let t = tempfile::tempdir().unwrap();
    let canonical = t.path().canonicalize().unwrap();
    let root = std::path::PathBuf::from(canonical.to_str().unwrap().strip_prefix(r"\\?\").unwrap());
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file"), b"test").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup_with_permissions(&src, true).unwrap();
    let archive = root.join("acl.migra");
    r.export(&g.generation.id, &archive).unwrap();
    let target = root.join("imported");
    Repository::import(&archive, &target, PASSWORD, false).unwrap();
    let restored = Repository::open(&target, PASSWORD, false).unwrap();
    assert!(
        restored
            .generation(&g.generation.id)
            .unwrap()
            .entries
            .iter()
            .all(|e| e.permissions.is_some())
    );
    assert!(
        restored
            .restore_new(&g.generation.id, &root.join("out"))
            .is_err()
    );
    assert!(!root.join("out").exists());
}

#[test]
fn retired_export_purge_and_separate_cleanup_preserve_surviving_generation() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("shared"), b"shared").unwrap();
    fs::write(src.join("unique"), b"one").unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    r.backup(&src).unwrap();
    fs::write(src.join("unique"), b"two").unwrap();
    r.backup(&src).unwrap();
    let p = r.preview_retention(1).unwrap();
    let retired = p.suggested_retire[0].clone();
    let active = p.active[0].id.clone();
    r.change_retention(1, &retired, false, &p.plan_id).unwrap();
    let archive = root.join("retired.migra");
    assert_eq!(r.export_retired(&retired, &archive).unwrap().id, retired);
    assert!(
        r.export_retired(&active, &root.join("active.migra"))
            .is_err()
    );
    assert!(r.export_retired(&retired, &archive).is_err());
    let p = r.preview_retired_purge(&retired).unwrap();
    assert_eq!(p.newly_unreferenced_objects, 1);
    assert_eq!(p.active_remaining, 1);
    assert!(r.purge_retired(&retired, &p.plan_id, "incorrect").is_err());
    assert!(r.purge_retired(&retired, "invalid", &retired).is_err());
    assert!(r.preview_retired_purge(&active).is_err());
    let before = fs::read_dir(path.join("objects")).unwrap().count();
    r.purge_retired(&retired, &p.plan_id, &retired).unwrap();
    assert_eq!(fs::read_dir(path.join("objects")).unwrap().count(), before);
    assert!(r.preview_retired_purge(&retired).is_err());
    let cleanup = r.preview_cleanup().unwrap();
    assert_eq!(cleanup.objects, 1);
    r.cleanup_orphans(&cleanup.plan_id, true).unwrap();
    r.verify(&active).unwrap();
    let imported = root.join("imported");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    Repository::open(&imported, PASSWORD, false)
        .unwrap()
        .verify(&retired)
        .unwrap();
}

#[test]
fn retired_purge_rejects_pending_stale_and_reader_locked_plans() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file"), b"one").unwrap();
    let path = root.join("repo");
    let (r, _) = Repository::create(&path, PASSWORD, false).unwrap();
    r.backup(&src).unwrap();
    r.backup(&src).unwrap();
    let p = r.preview_retention(1).unwrap();
    let retired = p.suggested_retire[0].clone();
    r.change_retention(1, &retired, false, &p.plan_id).unwrap();
    let p = r.preview_retired_purge(&retired).unwrap();
    let pending = path.join("commits/.pending-test");
    fs::write(&pending, b"incomplete").unwrap();
    assert!(r.purge_retired(&retired, &p.plan_id, &retired).is_err());
    fs::remove_file(pending).unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.join("writer.lock"))
        .unwrap();
    fs2::FileExt::try_lock_shared(&lock).unwrap();
    assert!(r.purge_retired(&retired, &p.plan_id, &retired).is_err());
    drop(lock);
    r.backup(&src).unwrap();
    assert!(r.purge_retired(&retired, &p.plan_id, &retired).is_err());
    assert!(path.join("retired").join(&retired).exists());
}

// Native acceptance on an NTFS volume supporting compression. No live profile.
#[cfg(windows)]
#[test]
fn windows_compressed_file_archive_and_selective_roundtrip() {
    use std::os::windows::fs::MetadataExt;
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("source");
    fs::create_dir(&src).unwrap();
    let file = src.join("compressed.txt");
    let data = vec![b'Z'; 256 * 1024];
    fs::write(&file, &data).unwrap();
    migrasoft_winfs::set_file_compression(&file, true).unwrap();
    assert_ne!(fs::metadata(&file).unwrap().file_attributes() & 0x800, 0);
    fs::hard_link(&file, src.join("linked.txt")).unwrap();
    assert!(
        migrasoft_core::repository::inspect_source(&src)
            .unwrap()
            .candidate
    );
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap().generation.id;
    let saved = r.generation(&g).unwrap();
    assert_eq!(saved.hard_links, vec![vec![0, 1]]);
    assert!(
        saved
            .entries
            .iter()
            .all(|e| e.times.as_ref().unwrap().ntfs_compressed == Some(true))
    );
    let archive = root.join("portable.migra");
    r.export(&g, &archive).unwrap();
    let imported = root.join("imported");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    let r = Repository::open(&imported, PASSWORD, false).unwrap();
    let dest = root.join("full");
    r.restore_new(&g, &dest).unwrap();
    assert_eq!(fs::read(dest.join("compressed.txt")).unwrap(), data);
    let first = migrasoft_winfs::inspect(
        &migrasoft_winfs::open_content(&dest.join("compressed.txt")).unwrap(),
    )
    .unwrap()
    .0;
    let alias =
        migrasoft_winfs::inspect(&migrasoft_winfs::open_content(&dest.join("linked.txt")).unwrap())
            .unwrap()
            .0;
    assert_eq!(first, alias);
    assert_eq!(first.links, 2);
    assert_ne!(first.attributes & 0x800, 0);
    let dest = root.join("selective");
    let paths = vec![vec!["compressed.txt".into()]];
    let plan = r.preview_restore(&g, &dest, &paths).unwrap();
    r.restore_selected(&g, &dest, &paths, &plan.plan_id, false)
        .unwrap();
    let output = dest.join("compressed.txt");
    assert_eq!(fs::read(&output).unwrap(), data);
    assert_ne!(fs::metadata(&output).unwrap().file_attributes() & 0x800, 0);
    // A completed receipt is verification-only, not permission to change the file.
    migrasoft_winfs::set_file_compression(&output, false).unwrap();
    assert!(
        r.restore_selected(&g, &dest, &paths, &plan.plan_id, true)
            .is_err()
    );
    assert_eq!(fs::metadata(&output).unwrap().file_attributes() & 0x800, 0);
    assert_eq!(fs::read(&output).unwrap(), data);
}

// A completed or interrupted dedicated restore must not treat matching external
// hard links as independently owned files; never write metadata through an alias.
#[cfg(any(windows, unix))]
#[test]
fn selective_resume_rejects_alias_even_when_content_matches() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("file"), b"same").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&source).unwrap().generation.id;
    let dest = root.join("restore");
    let p = r.preview_restore(&id, &dest, &[]).unwrap();
    r.restore_selected(&id, &dest, &[], &p.plan_id, false)
        .unwrap();
    let outside = root.join("outside");
    fs::write(&outside, b"same").unwrap();
    let original_time = fs::metadata(&outside).unwrap().modified().unwrap();
    fs::remove_file(dest.join("file")).unwrap();
    fs::hard_link(&outside, dest.join("file")).unwrap();
    assert!(
        r.restore_selected(&id, &dest, &[], &p.plan_id, true)
            .is_err()
    );
    fs::remove_file(dest.join(".migrasoft-restore/complete")).unwrap();
    assert!(
        r.restore_selected(&id, &dest, &[], &p.plan_id, true)
            .is_err()
    );
    assert_eq!(fs::read(&outside).unwrap(), b"same");
    assert_eq!(
        fs::metadata(&outside).unwrap().modified().unwrap(),
        original_time
    );
    assert!(!dest.join(".migrasoft-restore/complete").exists());
}
#[test]
fn selective_resume_rejects_unknown_journal_remnant_without_deleting_it() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("file"), b"fixture").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&source).unwrap().generation.id;
    let dest = root.join("restore");
    let p = r.preview_restore(&id, &dest, &[]).unwrap();
    r.restore_selected(&id, &dest, &[], &p.plan_id, false)
        .unwrap();
    let journal = dest.join(".migrasoft-restore");
    let unknown = journal.join("pending-not-a-valid-id");
    fs::write(&unknown, b"keep").unwrap();
    assert!(
        r.restore_selected(&id, &dest, &[], &p.plan_id, true)
            .is_err()
    );
    assert_eq!(fs::read(&unknown).unwrap(), b"keep");
}
#[test]
fn selective_completed_receipt_requires_empty_directories_too() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("source");
    fs::create_dir_all(source.join("empty")).unwrap();
    fs::write(source.join("file"), b"fixture").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&source).unwrap().generation.id;
    let dest = root.join("restore");
    let p = r.preview_restore(&id, &dest, &[]).unwrap();
    r.restore_selected(&id, &dest, &[], &p.plan_id, false)
        .unwrap();
    fs::remove_dir(dest.join("empty")).unwrap();
    assert!(
        r.restore_selected(&id, &dest, &[], &p.plan_id, true)
            .is_err()
    );
    assert!(!dest.join("empty").exists());
}

// Native NTFS acceptance only: fixture uses 1 MiB boundaries to avoid
// normal NTFS allocation-unit differences on a clean default lab volume.
#[cfg(windows)]
#[test]
fn windows_sparse_file_archive_full_and_selective_roundtrip() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("source");
    fs::create_dir(&src).unwrap();
    let file = src.join("sparse.bin");
    let mb = 1024usize * 1024;
    let mut data = vec![0u8; 4 * mb];
    data[..mb].fill(42);
    data[3 * mb..].fill(99);
    fs::write(&file, &data).unwrap();
    let ranges = [[0, mb as u64], [(3 * mb) as u64, (4 * mb) as u64]];
    migrasoft_winfs::restore_sparse_ranges(&file, data.len() as u64, &ranges).unwrap();
    assert_eq!(
        migrasoft_winfs::sparse_ranges(&migrasoft_winfs::open_content(&file).unwrap())
            .unwrap()
            .as_slice(),
        ranges.as_slice()
    );
    fs::hard_link(&file, src.join("linked.bin")).unwrap();
    assert!(
        migrasoft_core::repository::inspect_source(&src)
            .unwrap()
            .candidate
    );
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let g = r.backup(&src).unwrap().generation.id;
    let saved = r.generation(&g).unwrap();
    assert_eq!(saved.hard_links, vec![vec![0, 1]]);
    assert!(
        saved
            .entries
            .iter()
            .all(|e| e.times.as_ref().unwrap().sparse_ranges.as_deref() == Some(ranges.as_slice()))
    );
    r.verify(&g).unwrap();
    let archive = root.join("portable.migra");
    r.export(&g, &archive).unwrap();
    let imported = root.join("imported");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    let r = Repository::open(&imported, PASSWORD, false).unwrap();
    let full = root.join("full");
    r.restore_new(&g, &full).unwrap();
    let dest = root.join("selected");
    let paths = vec![vec!["sparse.bin".into()], vec!["linked.bin".into()]];
    let plan = r.preview_restore(&g, &dest, &paths).unwrap();
    r.restore_selected(&g, &dest, &paths, &plan.plan_id, false)
        .unwrap();
    for output in [&full, &dest] {
        let first = migrasoft_winfs::open_content(&output.join("sparse.bin")).unwrap();
        let alias = migrasoft_winfs::open_content(&output.join("linked.bin")).unwrap();
        let id = migrasoft_winfs::inspect(&first).unwrap().0;
        assert_eq!(id, migrasoft_winfs::inspect(&alias).unwrap().0);
        assert_eq!(id.links, 2);
        assert_eq!(
            migrasoft_winfs::sparse_ranges(&alias).unwrap().as_slice(),
            ranges.as_slice()
        );
        assert_eq!(fs::read(output.join("linked.bin")).unwrap(), data);
    }
    r.restore_selected(&g, &dest, &paths, &plan.plan_id, true)
        .unwrap();
    // Match both the logical bytes and topology while changing the storage layout.
    let output = dest.join("sparse.bin");
    let alias = dest.join("linked.bin");
    fs::remove_file(&output).unwrap();
    fs::remove_file(&alias).unwrap();
    fs::write(&output, &data).unwrap();
    fs::hard_link(&output, &alias).unwrap();
    assert!(
        r.restore_selected(&g, &dest, &paths, &plan.plan_id, true)
            .is_err()
    );
    assert_eq!(fs::read(&alias).unwrap(), data);
    let restored = migrasoft_winfs::inspect(&migrasoft_winfs::open_content(&alias).unwrap())
        .unwrap()
        .0;
    assert_eq!(restored.links, 2);
    assert_eq!(restored.attributes & 0x200, 0);
}
/// Back up one file whose unnamed stream has a special NTFS layout and which also has a named stream,
/// then check export/import, full recovery, selective recovery and verification of a completed recovery.
/// `prepare` applies the layout before the stream exists; `layout_kept` must hold again on every output.
#[cfg(windows)]
fn stream_layout_roundtrip(
    data: Vec<u8>,
    prepare: impl Fn(&std::path::Path, &[u8]),
    layout_kept: impl Fn(&std::path::Path) -> bool,
) {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let src = root.join("source");
    fs::create_dir(&src).unwrap();
    let file = src.join("file.bin");
    fs::write(&file, &data).unwrap();
    prepare(&file, &data);
    fs::write(src.join("file.bin:Fixture"), b"stream content").unwrap();
    assert!(layout_kept(&file), "fixture lost its layout");
    assert!(
        migrasoft_core::repository::inspect_source(&src)
            .unwrap()
            .candidate,
        "the scan must accept this combination"
    );
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&src).unwrap().generation.id;
    assert_eq!(r.generation(&id).unwrap().entries[0].named_streams.len(), 1);
    r.verify(&id).unwrap();
    let archive = root.join("portable.migra");
    r.export(&id, &archive).unwrap();
    let imported = root.join("imported");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    let r = Repository::open(&imported, PASSWORD, false).unwrap();
    let full = root.join("full");
    r.restore_new(&id, &full).unwrap();
    let selected = root.join("selected");
    let paths = vec![vec!["file.bin".into()]];
    let plan = r.preview_restore(&id, &selected, &paths).unwrap();
    r.restore_selected(&id, &selected, &paths, &plan.plan_id, false)
        .unwrap();
    for output in [&full, &selected] {
        let restored = output.join("file.bin");
        assert_eq!(fs::read(&restored).unwrap(), data);
        assert_eq!(
            fs::read(output.join("file.bin:Fixture")).unwrap(),
            b"stream content"
        );
        assert!(layout_kept(&restored), "restore lost the layout");
    }
    r.restore_selected(&id, &selected, &paths, &plan.plan_id, true)
        .unwrap();
}
#[cfg(windows)]
#[test]
fn windows_compressed_named_stream_blocks_generation_and_scan() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let source = root.join("source");
    let packed = source.join("packed");
    fs::create_dir_all(&packed).unwrap();
    let identity =
        migrasoft_winfs::inspect(&migrasoft_winfs::open_metadata(&packed, false).unwrap())
            .unwrap()
            .0;
    migrasoft_winfs::set_directory_compression_owned(&packed, true, &identity).unwrap();
    fs::write(packed.join("file.txt"), b"base").unwrap();
    // A stream created in a compressed folder inherits compression, which the manifest cannot record.
    fs::write(packed.join("file.txt:Fixture"), b"stream content").unwrap();
    let scan = migrasoft_core::repository::inspect_source(&source).unwrap();
    assert!(
        !scan.candidate,
        "the compatibility scan must flag the compressed stream"
    );
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let error = r.backup(&source).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("compressed or sparse named stream"),
        "{error}"
    );
    assert!(r.list().unwrap().is_empty());
}
#[cfg(windows)]
#[test]
fn windows_compressed_file_with_named_stream_roundtrips() {
    use std::os::windows::fs::MetadataExt;
    stream_layout_roundtrip(
        vec![b'Z'; 256 * 1024],
        |file, _| migrasoft_winfs::set_file_compression(file, true).unwrap(),
        |file| fs::metadata(file).unwrap().file_attributes() & 0x800 != 0,
    );
}
#[cfg(windows)]
#[test]
fn windows_sparse_file_with_named_stream_roundtrips() {
    let mb = 1024usize * 1024;
    let mut data = vec![0u8; 4 * mb];
    data[..mb].fill(42);
    data[3 * mb..].fill(99);
    let ranges = [[0, mb as u64], [(3 * mb) as u64, (4 * mb) as u64]];
    stream_layout_roundtrip(
        data,
        move |file, bytes| {
            migrasoft_winfs::restore_sparse_ranges(file, bytes.len() as u64, &ranges).unwrap()
        },
        move |file| {
            migrasoft_winfs::sparse_ranges(&migrasoft_winfs::open_content(file).unwrap())
                .is_ok_and(|found| found.as_slice() == ranges.as_slice())
        },
    );
}
#[cfg(windows)]
#[test]
fn windows_sparse_refuses_nonzero_hole_before_mutation() {
    use std::os::windows::fs::MetadataExt;
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("dense");
    let data = vec![1u8; 2 * 1024 * 1024];
    fs::write(&path, &data).unwrap();
    assert!(migrasoft_winfs::restore_sparse_ranges(&path, data.len() as u64, &[]).is_err());
    assert_eq!(fs::metadata(&path).unwrap().file_attributes() & 0x200, 0);
    assert_eq!(fs::read(&path).unwrap(), data);
}

#[cfg(windows)]
#[test]
fn windows_directory_compression_roundtrip_and_completed_resume_verifies() {
    use std::{os::windows::fs::MetadataExt, path::Path};

    fn compressed(path: &Path) -> bool {
        fs::metadata(path).unwrap().file_attributes() & 0x800 != 0
    }
    fn directory_compression(path: &Path, wanted: bool) {
        let inspection = migrasoft_winfs::open_metadata(path, false).unwrap();
        let identity = migrasoft_winfs::inspect(&inspection).unwrap().0;
        drop(inspection);
        migrasoft_winfs::set_directory_compression_owned(path, wanted, &identity).unwrap();
        assert_eq!(compressed(path), wanted);
    }

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let source = root.join("source");
    let archive_directory = source.join("packed");
    fs::create_dir_all(&archive_directory).unwrap();
    directory_compression(&archive_directory, true);
    let plain_directory = archive_directory.join("plain");
    fs::create_dir(&plain_directory).unwrap();
    directory_compression(&plain_directory, false);

    let file = archive_directory.join("inherited");
    fs::write(&file, vec![b'Z'; 256 * 1024]).unwrap();
    assert!(compressed(&file));
    // A named stream created inside a compressed directory is compressed itself, and compressed
    // named streams are unsupported. Build the uncompressed file and stream outside, then move it in.
    let staged = root.join("independent");
    fs::write(&staged, b"stream base").unwrap();
    fs::write(root.join("independent:Fixture"), b"stream content").unwrap();
    let uncompressed = archive_directory.join("independent");
    fs::rename(&staged, &uncompressed).unwrap();
    assert!(!compressed(&uncompressed));
    fs::write(plain_directory.join("plain.txt"), b"inside plain directory").unwrap();

    let (repo, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    assert!(
        migrasoft_core::repository::inspect_source(&source)
            .unwrap()
            .candidate
    );
    let id = repo.backup(&source).unwrap().generation.id;
    let manifest = repo.generation(&id).unwrap();
    let packed = manifest
        .entries
        .iter()
        .find(|entry| entry.path == ["packed"])
        .unwrap();
    assert_eq!(packed.times.as_ref().unwrap().ntfs_compressed, Some(true));

    let archive = root.join("backup.migra");
    repo.export(&id, &archive).unwrap();
    let imported = root.join("imported");
    Repository::import(&archive, &imported, PASSWORD, false).unwrap();
    let repo = Repository::open(&imported, PASSWORD, false).unwrap();
    let full = root.join("full");
    repo.restore_new(&id, &full).unwrap();
    let selected = root.join("selected");
    let paths = vec![vec!["packed".into()]];
    let plan = repo.preview_restore(&id, &selected, &paths).unwrap();
    repo.restore_selected(&id, &selected, &paths, &plan.plan_id, false)
        .unwrap();

    for output in [&full, &selected] {
        let recovered = output.join("packed");
        assert!(compressed(&recovered));
        assert!(compressed(&recovered.join("inherited")));
        assert!(!compressed(&recovered.join("independent")));
        assert!(!compressed(&recovered.join("plain")));
        assert_eq!(
            fs::read(recovered.join("independent:Fixture")).unwrap(),
            b"stream content"
        );
        let times = fs::metadata(&recovered).unwrap();
        fs::write(recovered.join("later"), b"newly created").unwrap();
        assert!(compressed(&recovered.join("later")));
        fs::remove_file(recovered.join("later")).unwrap();
        migrasoft_winfs::set_basic_times(
            &recovered,
            times.creation_time(),
            times.last_write_time(),
            true,
        )
        .unwrap();
    }
    repo.restore_selected(&id, &selected, &paths, &plan.plan_id, true)
        .unwrap();
    directory_compression(&selected.join("packed"), false);
    assert!(
        repo.restore_selected(&id, &selected, &paths, &plan.plan_id, true)
            .is_err()
    );
    assert!(!compressed(&selected.join("packed")));

    // Simulate an interruption before a created directory received its default.
    fs::remove_file(selected.join(".migrasoft-restore/complete")).unwrap();
    repo.restore_selected(&id, &selected, &paths, &plan.plan_id, true)
        .unwrap();
    assert!(compressed(&selected.join("packed")));
    repo.restore_selected(&id, &selected, &paths, &plan.plan_id, true)
        .unwrap();
}

#[test]
fn incremental_restores_new_changed_and_unchanged_files_and_omits_deletions() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("unchanged"), b"unchanged contents").unwrap();
    fs::write(source.join("changed"), b"old").unwrap();
    fs::write(source.join("deleted"), b"no longer present").unwrap();
    let (repo, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let first = repo.backup_incremental(&source, None).unwrap();
    assert_eq!(first.files_reused_without_read, 0);

    fs::write(source.join("changed"), b"new").unwrap();
    fs::remove_file(source.join("deleted")).unwrap();
    fs::write(source.join("added"), b"fresh").unwrap();
    let second = repo
        .backup_incremental(&source, Some(&first.backup.generation.id))
        .unwrap();
    assert!(second.files_reused_without_read <= 1);
    if !second.journal_available {
        assert_eq!(second.files_reused_without_read, 0);
    }

    let output = root.join("restored");
    repo.restore_new(&second.backup.generation.id, &output)
        .unwrap();
    assert_eq!(
        fs::read(output.join("unchanged")).unwrap(),
        b"unchanged contents"
    );
    assert_eq!(fs::read(output.join("changed")).unwrap(), b"new");
    assert_eq!(fs::read(output.join("added")).unwrap(), b"fresh");
    assert!(!output.join("deleted").exists());
}
