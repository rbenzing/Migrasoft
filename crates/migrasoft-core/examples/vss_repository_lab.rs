//! Build only with --features vss-lab. Run only as the trusted SDK requester's
//! child in a disposable Windows VM. It never selects or creates a snapshot.
#[cfg(all(windows, feature = "vss-lab"))]
fn main() -> std::io::Result<()> {
    use migrasoft_core::repository::{Repository, VssFixturePayload};
    use std::{fs, io};
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--snapshot-fixture-pipe"))
        || args.next().is_some()
    {
        return Err(io::Error::other("Use the isolated VSS requester pipe"));
    }
    let payload = VssFixturePayload::read_frame(&mut io::stdin().lock())?;
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    // Synthetic data only. No reusable secret or real profile data.
    let password = b"disposable synthetic VSS lab password";
    let (repo, _) = Repository::create(&root.join("repo"), password, false)?;
    let result = repo.backup_vss_fixture(&payload)?;
    let id = &result.generation.id;
    repo.verify(id)?;
    if result.generation.files != 2 || result.generation.directories != 1 {
        return Err(io::Error::other("Fixture counts differ"));
    }
    repo.export(id, &root.join("fixture.migra"))?;
    Repository::import(
        &root.join("fixture.migra"),
        &root.join("imported"),
        password,
        false,
    )?;
    let imported = Repository::open(&root.join("imported"), password, false)?;
    imported.restore_new(id, &root.join("restored"))?;
    if fs::read(root.join("restored/fixture.txt"))? != b"migrasoft snapshot original"
        || fs::read(root.join("restored/nested/second.txt"))?
            != b"migrasoft nested snapshot fixture"
        || root.join("restored/after.txt").exists()
    {
        return Err(io::Error::other("Restored snapshot tree differs"));
    }
    payload.verify_restored_times(&root.join("restored"))?;
    // Explicit cleanup: failure must prevent a passing acceptance result.
    drop(imported);
    drop(repo);
    temp.close()?;
    println!(
        "VSS repository lab: encrypted capture, verify, export, import and restoration matched the synthetic snapshot bytes and file timestamps."
    );
    Ok(())
}
#[cfg(not(all(windows, feature = "vss-lab")))]
fn main() -> std::io::Result<()> {
    Err(std::io::Error::other(
        "Windows and opt-in vss-lab feature required",
    ))
}
