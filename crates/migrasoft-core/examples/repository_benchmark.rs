//! Synthetic disposable-fixture benchmark. Run in release mode; not a GA certification.
use migrasoft_core::repository::Repository;
use serde_json::json;
use std::{fs, io, time::Instant};
fn main() -> io::Result<()> {
    let t = tempfile::tempdir()?;
    let root = t.path().canonicalize()?;
    let source = root.join("source");
    fs::create_dir(&source)?;
    // 2,000 small files and two 16 MiB files, including repeated and varied content.
    for i in 0..2000u32 {
        let mut bytes = vec![0u8; 1024];
        bytes[..4].copy_from_slice(&i.to_le_bytes());
        fs::write(source.join(format!("small-{i:04}")), bytes)?;
    }
    fs::write(source.join("compressible"), vec![7u8; 16 * 1024 * 1024])?;
    let mut data = vec![0u8; 16 * 1024 * 1024];
    let mut x = 123456789u32;
    for b in &mut data {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *b = x as u8;
    }
    fs::write(source.join("varied"), data)?;
    let password = b"disposable benchmark password";
    let start = Instant::now();
    let (repo, _) = Repository::create(&root.join("repo"), password, false)?;
    let create_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let first = repo.backup(&source)?;
    let backup_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let next = repo.backup(&source)?;
    let incremental_ms = start.elapsed().as_millis();
    assert_eq!(next.new_chunks, 0);
    assert_eq!(first.generation.bytes, next.generation.bytes);
    let start = Instant::now();
    repo.verify(&next.generation.id)?;
    let verify_ms = start.elapsed().as_millis();
    let start = Instant::now();
    repo.export(&next.generation.id, &root.join("export.migra"))?;
    let export_ms = start.elapsed().as_millis();
    let start = Instant::now();
    Repository::import(
        &root.join("export.migra"),
        &root.join("imported"),
        password,
        false,
    )?;
    let import_ms = start.elapsed().as_millis();
    let imported = Repository::open(&root.join("imported"), password, false)?;
    let start = Instant::now();
    imported.restore_new(&next.generation.id, &root.join("restored"))?;
    let restore_ms = start.elapsed().as_millis();
    for entry in fs::read_dir(&source)? {
        let entry = entry?;
        assert_eq!(
            fs::read(entry.path())?,
            fs::read(root.join("restored").join(entry.file_name()))?
        );
    }
    println!(
        "{}",
        json!({"fixture":"2000-small-2-large","os":std::env::consts::OS,"arch":std::env::consts::ARCH,"bytes":first.generation.bytes,"files":first.generation.files,"new_chunks":first.new_chunks,"incremental_new_chunks":next.new_chunks,"incremental_reused_chunks":next.reused_chunks,"archive_bytes":fs::metadata(root.join("export.migra"))?.len(),"create_ms":create_ms,"backup_ms":backup_ms,"incremental_ms":incremental_ms,"verify_ms":verify_ms,"export_ms":export_ms,"import_ms":import_ms,"restore_ms":restore_ms,"all_contents_match":true})
    );
    Ok(())
}
