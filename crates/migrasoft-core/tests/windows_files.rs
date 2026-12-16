//! What only a real Windows folder can show: junctions, a file another program
//! has locked, and paths longer than 260 characters. Each test backs a folder up
//! to a drive folder and restores it, through the same calls the app makes.
#![cfg(windows)]

use migrasoft_core::{
    backup::{Existing, Protection, RestoreReport, RootKind, Size, Totals, restore},
    job::{self, Plan, Source},
};
use std::{
    fs,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};

fn run(program: &str, arguments: &[&str]) {
    let output = Command::new(program).args(arguments).output().unwrap();
    assert!(
        output.status.success(),
        "{program} {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A junction needs no special rights, unlike a symbolic link.
fn junction(link: &Path, target: &Path) {
    run(
        "cmd",
        &[
            "/C",
            "mklink",
            "/J",
            link.to_str().unwrap(),
            target.to_str().unwrap(),
        ],
    );
}

fn back_up(folder: &Path, drive: &Path) -> (PathBuf, Totals) {
    let plan = Plan {
        computer: "OLD-PC".into(),
        created: 1_800_000_000,
        sources: vec![Source {
            kind: RootKind::Folder,
            label: "Files".into(),
            path: folder.to_owned(),
            app_data: Vec::new(),
            read_from: None,
        }],
        documents: Vec::new(),
        expected: Size::default(),
    };
    plan.run_to_folder(
        drive,
        "Backup",
        migrasoft_core::backup::PART_BYTES,
        &Protection::None,
        &mut |_| true,
    )
    .unwrap()
}

fn restore_to(backup: &Path, destination: &Path) -> RestoreReport {
    let mut reader = job::open_folder(backup, None).unwrap();
    restore(
        &mut reader,
        &|_| Some(destination.to_owned()),
        Existing::Keep,
        &mut |_, _| {},
        &mut |_| true,
    )
    .unwrap()
}

#[test]
fn a_junction_is_listed_and_not_followed_and_windows_own_junctions_are_left_out_quietly() {
    let (pc, elsewhere, drive, new_pc) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    fs::write(elsewhere.path().join("secret.txt"), b"not chosen").unwrap();
    fs::create_dir(pc.path().join("Documents")).unwrap();
    fs::write(pc.path().join("Documents/letter.txt"), b"dear").unwrap();
    junction(&pc.path().join("Shortcut"), elsewhere.path());
    // Windows keeps hidden system junctions such as "My Documents" in every profile.
    let compatibility = pc.path().join("My Documents");
    junction(&compatibility, &pc.path().join("Documents"));
    run(
        "attrib",
        &["+h", "+s", "/L", compatibility.to_str().unwrap()],
    );

    let (backup, totals) = back_up(pc.path(), drive.path());
    assert_eq!((totals.files, totals.directories), (1, 1));
    assert_eq!(totals.skipped, 1, "{:?}", totals.skipped_listed);
    assert_eq!(totals.skipped_listed[0].path, "Shortcut");
    assert!(totals.skipped_listed[0].reason.contains("junction"));

    let report = restore_to(&backup, new_pc.path());
    assert_eq!((report.files, report.skipped), (1, 0));
    assert_eq!(
        fs::read(new_pc.path().join("Documents/letter.txt")).unwrap(),
        b"dear"
    );
    assert!(!new_pc.path().join("Shortcut").exists());
    assert!(!new_pc.path().join("My Documents").exists());
}

#[test]
fn a_junction_in_the_way_on_the_new_pc_is_not_written_through() {
    let (pc, elsewhere, drive, new_pc) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    fs::create_dir(pc.path().join("Documents")).unwrap();
    fs::write(pc.path().join("Documents/letter.txt"), b"dear").unwrap();
    let (backup, _) = back_up(pc.path(), drive.path());

    junction(&new_pc.path().join("Documents"), elsewhere.path());
    let report = restore_to(&backup, new_pc.path());
    assert_eq!(report.files, 0);
    assert!(report.skipped >= 1, "{report:?}");
    assert!(!elsewhere.path().join("letter.txt").exists());
}

#[test]
fn a_file_another_program_has_locked_is_listed_and_the_rest_is_carried() {
    let (pc, drive, new_pc) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    fs::write(pc.path().join("free.txt"), b"free").unwrap();
    fs::write(pc.path().join("mail.pst"), b"open in the mail program").unwrap();
    // No sharing: nobody else may open the file while this handle lives.
    let held = fs::File::options()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(pc.path().join("mail.pst"))
        .unwrap();

    let (backup, totals) = back_up(pc.path(), drive.path());
    assert_eq!((totals.files, totals.skipped), (1, 1));
    assert_eq!(totals.skipped_listed[0].path, "mail.pst");
    assert!(
        !totals.skipped_listed[0].reason.is_empty(),
        "the reason is what the user is shown"
    );
    drop(held);

    let report = restore_to(&backup, new_pc.path());
    assert_eq!((report.files, report.skipped), (1, 0));
    assert_eq!(fs::read(new_pc.path().join("free.txt")).unwrap(), b"free");
    assert!(!new_pc.path().join("mail.pst").exists());
}

#[test]
fn a_path_longer_than_260_characters_is_carried() {
    let (pc, drive, new_pc) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let mut relative = PathBuf::new();
    for level in 0..8 {
        relative.push(format!("folder {level} {}", "n".repeat(40)));
    }
    let deep = pc.path().join(&relative);
    assert!(deep.as_os_str().len() > 300);
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("deep.txt"), b"far down").unwrap();

    let (backup, totals) = back_up(pc.path(), drive.path());
    assert_eq!(
        (totals.files, totals.directories, totals.skipped),
        (1, 8, 0),
        "{:?}",
        totals.skipped_listed
    );

    let report = restore_to(&backup, new_pc.path());
    assert_eq!((report.files, report.skipped), (1, 0));
    assert_eq!(
        fs::read(new_pc.path().join(&relative).join("deep.txt")).unwrap(),
        b"far down"
    );
}

#[test]
fn hidden_and_system_marks_come_back_so_desktop_ini_stays_out_of_sight() {
    let (pc, drive, new_pc) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    fs::create_dir(pc.path().join("Desktop")).unwrap();
    fs::create_dir(pc.path().join(".cache")).unwrap();
    fs::write(pc.path().join("Desktop/desktop.ini"), b"[.ShellClassInfo]").unwrap();
    fs::write(pc.path().join("Desktop/plain.txt"), b"plain").unwrap();
    let ini = pc.path().join("Desktop").join("desktop.ini");
    run("attrib", &["+h", "+s", ini.to_str().unwrap()]);
    run(
        "attrib",
        &["+h", pc.path().join(".cache").to_str().unwrap()],
    );

    let (backup, totals) = back_up(pc.path(), drive.path());
    assert_eq!((totals.files, totals.skipped), (2, 0));
    let report = restore_to(&backup, new_pc.path());
    assert_eq!((report.files, report.skipped), (2, 0));

    let marks = |path: &str| {
        fs::metadata(new_pc.path().join(path))
            .unwrap()
            .file_attributes()
            & 0x6
    };
    assert_eq!(marks("Desktop/desktop.ini"), 0x6, "hidden and system");
    assert_eq!(marks(".cache"), 0x2, "hidden folder");
    assert_eq!(marks("Desktop/plain.txt"), 0);
    assert_eq!(marks("Desktop"), 0);
}

#[test]
fn a_finished_backup_whose_folder_cannot_be_renamed_is_kept_and_named() {
    let (pc, drive) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    fs::write(pc.path().join("letter.txt"), b"dear").unwrap();
    let plan = Plan {
        computer: "OLD-PC".into(),
        created: 1_800_000_000,
        sources: vec![Source {
            kind: RootKind::Folder,
            label: "Files".into(),
            path: pc.path().to_owned(),
            app_data: Vec::new(),
            read_from: None,
        }],
        documents: Vec::new(),
        expected: Size::default(),
    };
    // Something else, a virus scanner say, has the part open when the backup ends.
    // Windows will not rename a folder while a file in it is open.
    let part = drive.path().join("Backup.partial").join("backup-0001.msb");
    let mut held = None;
    let failed = plan.run_to_folder(
        drive.path(),
        "Backup",
        migrasoft_core::backup::PART_BYTES,
        &Protection::None,
        &mut |_| {
            held.get_or_insert_with(|| fs::File::open(&part).unwrap());
            true
        },
    );
    let message = failed.unwrap_err().to_string();
    assert!(
        message.contains("complete") && message.contains("Backup.partial"),
        "{message}"
    );
    drop(held);

    // Nothing was deleted: renamed by hand, as the message says, it restores.
    assert!(!drive.path().join("Backup").exists());
    fs::rename(
        drive.path().join("Backup.partial"),
        drive.path().join("Backup"),
    )
    .unwrap();
    let new_pc = tempfile::tempdir().unwrap();
    let report = restore_to(&drive.path().join("Backup"), new_pc.path());
    assert_eq!(report.files, 1);
}

#[test]
fn a_file_named_like_a_device_but_with_an_extension_is_carried() {
    let (pc, drive, new_pc) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    // Source trees for other systems hold such names; Windows 11 treats them as files.
    for name in ["aux.h", "nul.txt", "COM1.log"] {
        fs::write(pc.path().join(name), name.as_bytes()).unwrap();
    }
    let (backup, totals) = back_up(pc.path(), drive.path());
    assert_eq!(
        (totals.files, totals.skipped),
        (3, 0),
        "{:?}",
        totals.skipped_listed
    );
    let report = restore_to(&backup, new_pc.path());
    assert_eq!((report.files, report.skipped), (3, 0));
    assert_eq!(fs::read(new_pc.path().join("aux.h")).unwrap(), b"aux.h");
}
