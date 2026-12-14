//! The snapshot worker, run as the real app program.
//!
//! With administrator rights (as on the CI runner) this takes a real Windows
//! snapshot. Without them it checks that the worker starts, is refused by
//! Windows and says so.
#![cfg(windows)]

use migrasoft_winfs::snapshot::Snapshot;
use std::{
    fs::{self, File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::Path,
};

#[test]
fn a_file_held_open_by_another_program_is_read_from_a_snapshot() {
    let app = Path::new(env!("CARGO_BIN_EXE_migrasoft"));
    let elevated = migrasoft_winfs::current_identity().unwrap().elevated;
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("open.db");
    fs::write(&file, b"mail as it was").unwrap();
    // Held the way a database or mail program holds its files: nobody else may open it.
    let held = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&file)
        .unwrap();
    assert!(File::open(&file).is_err(), "the file is in use");

    let taken = Snapshot::take(app, &[folder.path().to_owned()], &|| true);
    if !elevated {
        let refused = taken.err().expect("a snapshot needs administrator rights");
        let message = refused.to_string();
        assert!(
            message.starts_with("Windows could not take a snapshot:"),
            "{message}"
        );
        assert!(
            !message.ends_with("the worker did not start"),
            "the worker ran and gave a reason"
        );
        return;
    }
    let snapshot = taken.expect("an elevated app can take a snapshot");
    let inside = snapshot.folders()[0].clone();
    assert_eq!(fs::read(inside.join("open.db")).unwrap(), b"mail as it was");
    assert!(
        File::open(&file).is_err(),
        "it is still in use where it lives"
    );

    // The worker ends cleanly only if the snapshot lasted and Windows was told
    // that the backup succeeded.
    snapshot
        .finish()
        .expect("the snapshot lasted and was removed");
    assert!(
        fs::read(inside.join("open.db")).is_err(),
        "the snapshot is removed"
    );
    drop(held);
}

#[test]
fn the_worker_refuses_a_request_it_cannot_serve() {
    let app = Path::new(env!("CARGO_BIN_EXE_migrasoft"));
    let missing = std::env::temp_dir()
        .join("migrasoft no such folder")
        .join("deeper");
    let relative = Path::new("Documents").to_owned();
    for folder in [missing, relative] {
        let refused = Snapshot::take(app, std::slice::from_ref(&folder), &|| true);
        assert!(refused.is_err(), "{}", folder.display());
    }
}
