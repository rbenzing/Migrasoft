//! SQLite's native online backup API, not a raw copy of a live database.
//! Produces plaintext in a new trusted directory for subsequent encrypted capture.
use crate::repository::{check_ancestors, checked_meta, existing_dir};
use rusqlite::{
    Connection, OpenFlags,
    backup::{Backup, StepResult},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};
const MAX: u64 = crate::developer::MAX_TOTAL;
#[derive(Debug, Serialize)]
pub struct SnapshotReport {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub quick_check_ok: bool,
}
fn bad(s: &str) -> io::Error {
    io::Error::other(s)
}
fn sql<T>(r: rusqlite::Result<T>) -> io::Result<T> {
    r.map_err(|_| {
        bad("SQLite backup or consistency check failed; inspect retained output manually")
    })
}
fn ordinary(p: &Path) -> io::Result<()> {
    if !p.is_absolute()||p.components().any(|x|matches!(x,Component::ParentDir|Component::CurDir))||p.components().any(|x|matches!(x,Component::Normal(n) if !n.to_str().is_some_and(crate::adapter::valid_component))){return Err(bad("Ordinary absolute local path required"));}
    #[cfg(windows)]
    if !p.to_str().is_some_and(migrasoft_winfs::local_drive) {
        return Err(bad("Local drive required"));
    }
    Ok(())
}
fn check_sidecars(p: &Path) -> io::Result<()> {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut name = p.as_os_str().to_owned();
        name.push(suffix);
        let side = PathBuf::from(name);
        match fs::symlink_metadata(&side) {
            Ok(_) => {
                if !checked_meta(&side)?.is_file() {
                    return Err(bad("Unsafe SQLite sidecar"));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
fn header(p: &Path) -> io::Result<()> {
    let mut f = File::open(p)?;
    let mut h = [0u8; 16];
    f.read_exact(&mut h)?;
    if &h != b"SQLite format 3\0" {
        return Err(bad("Ordinary SQLite database required"));
    }
    Ok(())
}
fn standalone(p: &Path) -> io::Result<()> {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut name = p.as_os_str().to_owned();
        name.push(suffix);
        match fs::symlink_metadata(name) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_) => return Err(bad("Snapshot still has sidecar files; inspect manually")),
        }
    }
    Ok(())
}
fn check(conn: &Connection) -> io::Result<()> {
    let result: String = sql(conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0)))?;
    if result != "ok" {
        return Err(bad("SQLite quick_check did not report ok"));
    }
    Ok(())
}
/// SQLite integers are signed and rusqlite has no `u64` conversion; a negative PRAGMA value is invalid.
fn unsigned_pragma(conn: &Connection, pragma: &str) -> io::Result<u64> {
    let value: i64 = sql(conn.query_row(pragma, [], |r| r.get(0)))?;
    u64::try_from(value).map_err(|_| bad("Unexpected negative SQLite value"))
}
fn hash(p: &Path) -> io::Result<(u64, String)> {
    let mut f = File::open(p)?;
    let len = f.metadata()?.len();
    if len == 0 || len > MAX {
        return Err(bad("SQLite snapshot exceeds supported size"));
    }
    let mut remaining = len;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    while remaining > 0 {
        let n = remaining.min(buf.len() as u64) as usize;
        f.read_exact(&mut buf[..n])?;
        h.update(&buf[..n]);
        remaining -= n as u64;
    }
    if f.read(&mut [0])? != 0 {
        return Err(bad("Snapshot changed during hashing"));
    }
    Ok((len, hex::encode(h.finalize())))
}
pub fn export(source: &Path, directory: &Path, approved: bool) -> io::Result<SnapshotReport> {
    if !approved {
        return Err(bad("Explicit SQLite backup approval required"));
    }
    ordinary(source)?;
    ordinary(directory)?;
    check_ancestors(source)?;
    let m = checked_meta(source)?;
    if !m.is_file() || m.len() == 0 || m.len() > MAX {
        return Err(bad("SQLite source outside supported bounds"));
    }
    header(source)?;
    check_sidecars(source)?;
    let parent = directory
        .parent()
        .ok_or_else(|| bad("Destination parent required"))?;
    existing_dir(parent)?;
    // Reserve a fresh directory before SQLite can create output. Never overwrite.
    fs::create_dir(directory)?;
    check_ancestors(directory)?;
    let output = directory.join("snapshot.sqlite3");
    let src = sql(Connection::open_with_flags(
        source,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    ))?;
    sql(src.busy_timeout(Duration::from_millis(250)))?;
    sql(src.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;"))?;
    let page_size = unsigned_pragma(&src, "PRAGMA page_size")?;
    if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
        return Err(bad("Unexpected SQLite page size"));
    }
    let page_count = unsigned_pragma(&src, "PRAGMA page_count")?;
    if page_count.checked_mul(page_size).is_none_or(|n| n > MAX) {
        return Err(bad("Database exceeds snapshot limit"));
    }
    let mut dst = sql(Connection::open_with_flags(
        &output,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
    ))?;
    sql(dst.busy_timeout(Duration::from_millis(250)))?;
    sql(dst.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;"))?;
    {
        let backup = sql(Backup::new(&src, &mut dst))?;
        let started = Instant::now();
        loop {
            if started.elapsed() > Duration::from_secs(1800) {
                return Err(bad("SQLite snapshot timed out; partial output retained"));
            }
            let step = sql(backup.step(128))?;
            let progress = backup.progress();
            if progress.pagecount < 0
                || (progress.pagecount as u64)
                    .checked_mul(page_size)
                    .is_none_or(|n| n > MAX)
            {
                return Err(bad("SQLite snapshot grew beyond supported bounds"));
            }
            match step {
                StepResult::Done => break,
                StepResult::More => {}
                StepResult::Busy | StepResult::Locked => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                _ => return Err(bad("Unexpected SQLite backup result")),
            }
        }
    }
    let mode: String = sql(dst.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0)))?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(bad("Cannot finalize standalone SQLite snapshot"));
    }
    check(&dst)?;
    drop(dst);
    drop(src);
    check_ancestors(&output)?;
    standalone(&output)?;
    let verify = sql(Connection::open_with_flags(
        &output,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    ))?;
    sql(verify.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;"))?;
    check(&verify)?;
    drop(verify);
    standalone(&output)?;
    // A write-enabled handle permits FlushFileBuffers on Windows.
    fs::OpenOptions::new()
        .write(true)
        .open(&output)?
        .sync_all()?;
    let (bytes, sha256) = hash(&output)?;
    Ok(SnapshotReport {
        path: output
            .to_str()
            .ok_or_else(|| bad("Unsupported output path encoding"))?
            .into(),
        bytes,
        sha256,
        quick_check_ok: true,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsigned_pragma_accepts_zero_and_rejects_negative_values() {
        let c = Connection::open_in_memory().unwrap();
        assert_eq!(unsigned_pragma(&c, "PRAGMA user_version").unwrap(), 0);
        c.execute_batch("PRAGMA user_version=-5;").unwrap();
        assert!(unsigned_pragma(&c, "PRAGMA user_version").is_err());
        c.execute_batch("PRAGMA user_version=7;").unwrap();
        assert_eq!(unsigned_pragma(&c, "PRAGMA user_version").unwrap(), 7);
    }
    #[test]
    fn committed_wal_and_new_destination() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let db = root.join("source.sqlite3");
        let dest = root.join("export");
        let src = Connection::open(&db).unwrap();
        src.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE records(value INTEGER); INSERT INTO records VALUES(42);").unwrap();
        let report = export(&db, &dest, true).unwrap();
        assert!(report.quick_check_ok);
        let r = Connection::open(&report.path).unwrap();
        assert_eq!(
            r.query_row("SELECT value FROM records", [], |x| x.get::<_, i64>(0))
                .unwrap(),
            42
        );
        assert!(export(&db, &dest, true).is_err());
    }
    #[test]
    fn refuse_unauthorized_and_bad_header() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let db = root.join("bad.db");
        fs::write(&db, b"not sqlite").unwrap();
        let dest = root.join("export");
        assert!(export(&db, &dest, false).is_err());
        assert!(export(&db, &dest, true).is_err());
        assert!(!dest.exists());
    }
}

/// Recover an independently hash-approved standalone snapshot into a new local
/// directory. No SQL statements from the backup are executed. On failure retain
/// the private staging directory for inspection; never overwrite a database.
pub fn restore(
    source: &Path,
    directory: &Path,
    expected: &str,
    approved: bool,
) -> io::Result<SnapshotReport> {
    use std::io::Write;
    if !approved || !crate::install_plan::valid_sha(expected) {
        return Err(bad(
            "Explicit approval and independently reviewed snapshot SHA-256 required",
        ));
    }
    ordinary(source)?;
    ordinary(directory)?;
    check_ancestors(source)?;
    standalone(source)?;
    if !checked_meta(source)?.is_file() {
        return Err(bad("Ordinary standalone snapshot required"));
    }
    #[cfg(windows)]
    let mut input = migrasoft_winfs::open_content(source)?;
    #[cfg(not(windows))]
    let mut input = File::open(source)?;
    let before = input.metadata()?;
    if before.len() == 0 || before.len() > MAX {
        return Err(bad("Snapshot outside supported bounds"));
    }
    #[cfg(windows)]
    {
        let (identity, streams) = migrasoft_winfs::inspect(&input)?;
        if identity.links != 1 || migrasoft_winfs::has_extra_streams(&streams) {
            return Err(bad(
                "Snapshot must be a single-link file without named streams",
            ));
        }
    }
    let parent = directory
        .parent()
        .ok_or_else(|| bad("Destination parent required"))?;
    existing_dir(parent)?;
    if fs2::available_space(parent)? < before.len() {
        return Err(bad("Insufficient destination space"));
    }
    fs::create_dir(directory)?;
    check_ancestors(directory)?;
    let pending = directory.join("snapshot.pending");
    let output = directory.join("restored.sqlite3");
    let mut staged = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&pending)?;
    let mut h = Sha256::new();
    let mut left = before.len();
    let mut buf = [0u8; 65536];
    while left > 0 {
        let n = left.min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..n])?;
        h.update(&buf[..n]);
        staged.write_all(&buf[..n])?;
        left -= n as u64;
    }
    let after = input.metadata()?;
    if input.read(&mut [0])? != 0
        || after.len() != before.len()
        || after.modified()? != before.modified()?
        || hex::encode(h.finalize()) != expected
    {
        return Err(bad(
            "Source changed or snapshot SHA-256 mismatch; pending output retained",
        ));
    }
    standalone(source)?;
    staged.sync_all()?;
    drop(staged);
    drop(input);
    header(&pending)?;
    standalone(&pending)?;
    // Read-only validation; no SQL from an archive or UI is executed. Only a
    // standalone database is supported; WAL-mode snapshots are not accepted.
    let conn = sql(Connection::open_with_flags(
        &pending,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    ))?;
    sql(conn.busy_timeout(Duration::from_millis(250)))?;
    sql(conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;"))?;
    let mode: String = sql(conn.query_row("PRAGMA journal_mode", [], |r| r.get(0)))?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(bad("Snapshot must use DELETE journal mode"));
    }
    check(&conn)?;
    drop(conn);
    standalone(&pending)?;
    if hash(&pending)? != (before.len(), expected.to_owned()) {
        return Err(bad("Staged snapshot changed during validation"));
    }
    // Hard-link publication never replaces an existing target. Both names are
    // on the same trusted destination volume. Unsupported filesystems fail closed.
    fs::hard_link(&pending, &output)?;
    fs::remove_file(&pending)?;
    crate::repository::sync_dir(directory)?;
    let (bytes, sha256) = hash(&output)?;
    if sha256 != expected || bytes != before.len() {
        return Err(bad("Published snapshot verification failed"));
    }
    Ok(SnapshotReport {
        path: output
            .to_str()
            .ok_or_else(|| bad("Unsupported output path encoding"))?
            .into(),
        bytes,
        sha256,
        quick_check_ok: true,
    })
}
#[cfg(test)]
mod restore_tests {
    use super::*;
    #[test]
    fn verified_snapshot_restore_and_no_overwrite() {
        let t = tempfile::tempdir().unwrap();
        let db = t.path().join("db.sqlite3");
        let c = Connection::open(&db).unwrap();
        c.execute_batch("CREATE TABLE data(v INTEGER); INSERT INTO data VALUES(19);")
            .unwrap();
        drop(c);
        let exp = export(&db, &t.path().join("export"), true).unwrap();
        let dest = t.path().join("restore");
        let result = restore(Path::new(&exp.path), &dest, &exp.sha256, true).unwrap();
        let c = Connection::open(&result.path).unwrap();
        assert_eq!(
            c.query_row("SELECT v FROM data", [], |r| r.get::<_, i32>(0))
                .unwrap(),
            19
        );
        assert!(restore(Path::new(&exp.path), &dest, &exp.sha256, true).is_err());
    }
    #[test]
    fn wrong_hash_never_publishes() {
        let t = tempfile::tempdir().unwrap();
        let db = t.path().join("db.sqlite3");
        let c = Connection::open(&db).unwrap();
        c.execute_batch("CREATE TABLE t(v INTEGER);").unwrap();
        drop(c);
        let dest = t.path().join("restore");
        assert!(restore(&db, &dest, &"0".repeat(64), true).is_err());
        assert!(!dest.join("restored.sqlite3").exists());
    }
    #[test]
    fn unapproved_no_destination() {
        let t = tempfile::tempdir().unwrap();
        let dest = t.path().join("restore");
        assert!(restore(&t.path().join("missing"), &dest, &"0".repeat(64), false).is_err());
        assert!(!dest.exists());
    }
}
