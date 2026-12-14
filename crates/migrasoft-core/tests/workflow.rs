use migrasoft_core::repository::Repository;
use std::{fs, path::PathBuf};
const PASSWORD: &[u8] = b"synthetic test password";
fn fixture() -> (tempfile::TempDir, PathBuf, Repository, Vec<String>) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file"), b"first").unwrap();
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let first = r.backup(&src).unwrap().generation.id;
    fs::write(src.join("file"), b"second").unwrap();
    let second = r.backup(&src).unwrap().generation.id;
    (temp, root, r, vec![first, second])
}
#[test]
fn reopen_and_complete_two_generations() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    assert_eq!(p.total_bytes, 11);
    assert!(r.start_workflow(&dest, &ids, "bad").is_err());
    assert!(!dest.exists());
    let s = r.start_workflow(&dest, &ids, &p.approval).unwrap();
    assert_eq!(s.verified, 0);
    assert_eq!(s.states, ["pending", "pending"]);
    let s = r.step_workflow(&dest, &p.approval).unwrap();
    assert_eq!(s.verified, 1);
    assert_eq!(s.states, ["verified", "pending"]);
    drop(r);
    let r = Repository::open(&root.join("repo"), PASSWORD, false).unwrap();
    assert_eq!(r.inspect_workflow(&dest).unwrap().verified, 1);
    let s = r.step_workflow(&dest, &p.approval).unwrap();
    assert_eq!(s.verified, 2);
    assert_eq!(
        fs::read(dest.join(&p.items[0].folder).join("file")).unwrap(),
        b"first"
    );
    assert_eq!(
        fs::read(dest.join(&p.items[1].folder).join("file")).unwrap(),
        b"second"
    );
    assert_eq!(r.step_workflow(&dest, &p.approval).unwrap().verified, 2);
}
#[test]
fn reject_duplicate_overlap_stale_order_and_existing_destination() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    assert!(r.preview_workflow(&dest, &[]).is_err());
    assert!(
        r.preview_workflow(&dest, &[ids[0].clone(), ids[0].clone()])
            .is_err()
    );
    assert!(r.preview_workflow(&root.join("repo/child"), &ids).is_err());
    let p = r.preview_workflow(&dest, &ids).unwrap();
    let mut reversed = ids.clone();
    reversed.reverse();
    assert!(r.start_workflow(&dest, &reversed, &p.approval).is_err());
    assert!(!dest.exists());
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("keep"), b"existing").unwrap();
    assert!(r.start_workflow(&dest, &ids, &p.approval).is_err());
    assert_eq!(fs::read(dest.join("keep")).unwrap(), b"existing");
}
#[test]
fn reconcile_completed_child_after_interrupted_parent_commit() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    r.start_workflow(&dest, &ids, &p.approval).unwrap();
    r.step_workflow(&dest, &p.approval).unwrap();
    fs::remove_file(
        dest.join(".migrasoft-workflow")
            .join(format!("done-{}", ids[0])),
    )
    .unwrap();
    let s = r.inspect_workflow(&dest).unwrap();
    assert_eq!(s.states, ["ready_to_commit", "pending"]);
    assert_eq!(s.verified, 0);
    assert_eq!(
        r.step_workflow(&dest, &p.approval).unwrap().states,
        ["verified", "pending"]
    );
    assert!(!dest.join(&p.items[1].folder).exists());
}
#[test]
fn resume_interrupted_child_without_overwrite() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    r.start_workflow(&dest, &ids, &p.approval).unwrap();
    r.step_workflow(&dest, &p.approval).unwrap();
    fs::remove_file(
        dest.join(".migrasoft-workflow")
            .join(format!("done-{}", ids[0])),
    )
    .unwrap();
    let child = dest.join(&p.items[0].folder);
    fs::remove_file(child.join(".migrasoft-restore/complete")).unwrap();
    assert_eq!(
        r.inspect_workflow(&dest).unwrap().states,
        ["interrupted", "pending"]
    );
    assert_eq!(r.step_workflow(&dest, &p.approval).unwrap().verified, 1);
    assert_eq!(fs::read(child.join("file")).unwrap(), b"first");
}
#[test]
fn completed_output_changes_block_later_steps() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    r.start_workflow(&dest, &ids, &p.approval).unwrap();
    r.step_workflow(&dest, &p.approval).unwrap();
    let child = dest.join(&p.items[0].folder);
    fs::write(child.join("file"), b"changed").unwrap();
    assert!(r.step_workflow(&dest, &p.approval).is_err());
    assert!(!dest.join(&p.items[1].folder).exists());
    assert_eq!(fs::read(child.join("file")).unwrap(), b"changed");
    fs::remove_dir_all(child).unwrap();
    assert!(r.inspect_workflow(&dest).is_err());
}
#[test]
fn abandonment_retains_data_and_blocks_execution() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    r.start_workflow(&dest, &ids, &p.approval).unwrap();
    r.step_workflow(&dest, &p.approval).unwrap();
    assert!(r.abandon_workflow(&dest, "bad").is_err());
    assert!(r.abandon_workflow(&dest, &p.approval).unwrap().abandoned);
    assert!(r.inspect_workflow(&dest).unwrap().abandoned);
    assert!(r.step_workflow(&dest, &p.approval).is_err());
    assert_eq!(
        fs::read(dest.join(&p.items[0].folder).join("file")).unwrap(),
        b"first"
    );
}
#[test]
fn tampered_plan_and_foreign_content_rejected() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    r.start_workflow(&dest, &ids, &p.approval).unwrap();
    fs::write(dest.join("foreign"), b"keep").unwrap();
    assert!(r.step_workflow(&dest, &p.approval).is_err());
    fs::remove_file(dest.join("foreign")).unwrap();
    let journal = dest.join(".migrasoft-workflow/plan");
    let mut b = fs::read(&journal).unwrap();
    let last = b.len() - 1;
    b[last] ^= 1;
    fs::write(journal, b).unwrap();
    assert!(r.inspect_workflow(&dest).is_err());
}
#[test]
fn browser_is_bounded_and_does_not_extract() {
    let (_t, root, r, ids) = fixture();
    let p = r.archive_page(&ids[0], 0).unwrap();
    assert_eq!(p.total, 1);
    assert_eq!(p.entries[0].path, ["file"]);
    assert_eq!(p.entries[0].size, 5);
    assert_eq!(p.next_offset, None);
    assert!(r.archive_page(&ids[0], 2).is_err());
    assert!(!root.join("review").exists());
}
#[test]
fn corrupt_source_preflight_creates_no_workflow() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    let obj = fs::read_dir(root.join("repo/objects"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut b = fs::read(&obj).unwrap();
    let last = b.len() - 1;
    b[last] ^= 1;
    fs::write(obj, b).unwrap();
    assert!(r.start_workflow(&dest, &ids, &p.approval).is_err());
    assert!(!dest.exists());
}
#[test]
fn pagination_limits_and_exact_end() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    for i in 0..201 {
        fs::write(source.join(format!("file-{i:03}")), b"x").unwrap();
    }
    let (r, _) = Repository::create(&root.join("repo"), PASSWORD, false).unwrap();
    let id = r.backup(&source).unwrap().generation.id;
    let p = r.archive_page(&id, 0).unwrap();
    assert_eq!(
        (p.entries.len(), p.total, p.next_offset),
        (200, 201, Some(200))
    );
    let tail = r.archive_page(&id, 200).unwrap();
    assert_eq!((tail.entries.len(), tail.next_offset), (1, None));
    assert!(r.archive_page(&id, 201).unwrap().entries.is_empty());
    assert!(r.archive_page(&id, 202).is_err());
}
#[test]
fn job_lock_excludes_competing_step() {
    let (_t, root, r, ids) = fixture();
    let dest = root.join("review");
    let p = r.preview_workflow(&dest, &ids).unwrap();
    r.start_workflow(&dest, &ids, &p.approval).unwrap();
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dest.join(".migrasoft-workflow/lock"))
        .unwrap();
    fs2::FileExt::try_lock_exclusive(&f).unwrap();
    assert!(r.step_workflow(&dest, &p.approval).is_err());
    assert!(r.inspect_workflow(&dest).is_err());
    drop(f);
    assert_eq!(r.step_workflow(&dest, &p.approval).unwrap().verified, 1);
}
