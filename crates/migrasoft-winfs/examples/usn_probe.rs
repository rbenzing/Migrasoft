//! Read-only lab. Does not print filenames, file IDs or journal contents.
#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use migrasoft_winfs::usn;
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(args.len() == 1 || args.len() == 2 && args[1] == "--range") || args[0].len() != 1 {
        return Err(std::io::Error::other(
            "Usage: usn_probe C [--range] (isolated Windows lab; read-only)",
        ));
    }
    let drive = args[0]
        .chars()
        .next()
        .ok_or_else(|| std::io::Error::other("drive required"))?;
    let handle = usn::open(drive)?;
    let j = usn::query(&handle)?;
    let start = j.first.max(j.lowest_valid);
    if args.len() == 2 {
        let summary = usn::observe_live_range(&handle, start, j.next, j.id)?;
        println!(
            "Read-only live journal observation: {} pages, {} records, {} distinct file identities. No snapshot fence or backup acceleration asserted.",
            summary.pages, summary.records, summary.distinct_file_ids
        );
        return Ok(());
    }
    let p = usn::read(&handle, j.id, start)?;
    println!(
        "Read-only USN query and one bounded page succeeded. Records: {}, cursor advanced: {}. No journal changes; no backup acceleration asserted.",
        p.records.len(),
        p.next > start
    );
    Ok(())
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows NTFS required");
    std::process::exit(2);
}
