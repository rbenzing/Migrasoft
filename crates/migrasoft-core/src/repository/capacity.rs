//! Advisory destination capacity for fresh restores; does not reserve storage.
use super::*;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CapacityReport {
    pub logical_bytes: u64,
    pub available_bytes: u64,
    pub enough_for_logical_data: bool,
}
fn logical_bytes<'a>(mut entries: impl Iterator<Item = &'a Entry>) -> io::Result<u64> {
    entries.try_fold(0u64, |sum, e| {
        sum.checked_add(e.size)
            .and_then(|v| v.checked_add(streams::byte_count(e)))
            .ok_or_else(|| bad("restore size overflow"))
    })
}
fn report(logical_bytes: u64, available_bytes: u64) -> CapacityReport {
    CapacityReport {
        logical_bytes,
        available_bytes,
        enough_for_logical_data: available_bytes >= logical_bytes,
    }
}
fn measure<'a>(
    parent: &Path,
    entries: impl Iterator<Item = &'a Entry>,
) -> io::Result<CapacityReport> {
    let entries: Vec<_> = entries.collect();
    timestamps::check_storage_destination(parent, entries.iter().copied())?;
    Ok(report(
        logical_bytes(entries.into_iter())?,
        fs2::available_space(parent)?,
    ))
}
pub(super) fn check_fresh<'a>(
    parent: &Path,
    entries: impl Iterator<Item = &'a Entry>,
) -> io::Result<()> {
    let capacity = measure(parent, entries)?;
    if !capacity.enough_for_logical_data {
        return Err(io::Error::other(format!(
            "Destination space preflight: {} logical bytes, {} available; choose another volume",
            capacity.logical_bytes, capacity.available_bytes
        )));
    }
    Ok(())
}
impl Repository {
    /// No destination writes. For a fresh recovery only, not a resume estimate.
    pub fn restore_capacity(
        &self,
        id: &str,
        destination: &Path,
        paths: &[Vec<String>],
    ) -> io::Result<CapacityReport> {
        let _guard = Reader::acquire(&self.root)?;
        let dest = selective::destination_path(destination)?;
        if within(&dest, &self.root) || within(&self.root, &dest) {
            return Err(bad("repository and destination must be disjoint"));
        }
        match fs::symlink_metadata(&dest) {
            Ok(_) => return Err(bad("fresh recovery destination already exists")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let g = self.generation_locked(id)?;
        let entries = selective::selected(&g, paths)?;
        timestamps::preflight(entries.iter().copied())?;
        measure(
            dest.parent().ok_or_else(|| bad("missing parent"))?,
            entries.into_iter(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_capacity_boundary() {
        assert!(report(100, 100).enough_for_logical_data);
        assert!(!report(100, 99).enough_for_logical_data);
        assert!(report(0, 0).enough_for_logical_data);
    }
    fn entry(size: u64) -> Entry {
        Entry {
            path: vec!["file".into()],
            directory: false,
            size,
            chunks: vec![],
            digest: String::new(),
            times: None,
            named_streams: vec![],
            permissions: None,
        }
    }
    #[test]
    fn streams_count_and_overflow() {
        let mut e = entry(10);
        e.named_streams.push(NamedStream {
            name: "Zone".into(),
            data_hex: "aabb".into(),
        });
        assert_eq!(logical_bytes([&e].into_iter()).unwrap(), 12);
        let huge = entry(u64::MAX);
        assert!(logical_bytes([&huge, &e].into_iter()).is_err());
    }
    #[test]
    fn capacity_check_does_not_write() {
        let t = tempfile::tempdir().unwrap();
        let e = entry(u64::MAX);
        assert!(check_fresh(t.path(), [&e].into_iter()).is_err());
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 0);
    }
}
