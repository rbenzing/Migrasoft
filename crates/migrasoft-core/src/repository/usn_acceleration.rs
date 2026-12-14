//! Per-file reuse under Windows share exclusion and a continuous NTFS journal.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsnIndex {
    root: String,
    journal: u64,
    start: u64,
    end: u64,
    files: Vec<(usize, Marker)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    file: u64,
    usn: u64,
}

#[derive(Debug, Serialize)]
pub struct IncrementalBackup {
    pub backup: BackupReport,
    pub journal_available: bool,
    pub files_reused_without_read: usize,
}

impl UsnIndex {
    pub(super) fn validate(&self, generation: &Generation) -> io::Result<()> {
        if !valid_id(&self.root, 64)
            || self.journal == 0
            || self.start > self.end
            || self.end > i64::MAX as u64
            || self.files.len() > generation.entries.len()
            || !self.files.windows(2).all(|pair| pair[0].0 < pair[1].0)
            || generation.personal_origin.is_some()
        {
            return Err(bad("Malformed NTFS incremental index"));
        }
        let linked: BTreeSet<_> = generation.hard_links.iter().flatten().copied().collect();
        for (index, marker) in &self.files {
            if linked.contains(index)
                || generation
                    .entries
                    .get(*index)
                    .is_none_or(|entry| !candidate(entry))
                || marker.file == 0
                || marker.usn == 0
                || marker.usn >= self.end
            {
                return Err(bad("Invalid indexed NTFS file"));
            }
        }
        Ok(())
    }
}

fn candidate(entry: &Entry) -> bool {
    !entry.directory
        && entry.size != 0
        && entry.permissions.is_none()
        && entry.named_streams.is_empty()
        && entry.times.as_ref().is_some_and(|times| {
            times.ntfs_compressed == Some(false)
                && times.attributes.is_some()
                && times.sparse_ranges.is_none()
        })
}

#[cfg(any(windows, test))]
fn retained_window(id: u64, first: u64, next: u64, expected: u64, start: u64, end: u64) -> bool {
    id == expected && first <= start && start <= end && end <= next
}

#[cfg(windows)]
fn continuous(
    journal: &migrasoft_winfs::usn::Journal,
    expected: u64,
    start: u64,
    end: u64,
) -> bool {
    retained_window(
        journal.id,
        journal.first.max(journal.lowest_valid),
        journal.next,
        expected,
        start,
        end,
    )
}

#[cfg(windows)]
pub(super) struct Capture {
    volume: File,
    serial: u32,
    root: String,
    journal: migrasoft_winfs::usn::Journal,
    baseline_window: Option<(u64, u64)>,
    baseline: std::collections::BTreeMap<Vec<String>, (Entry, Marker)>,
    markers: Vec<(usize, Marker, bool)>,
    pub(super) reused: usize,
}

#[cfg(windows)]
impl Capture {
    pub(super) fn begin(
        repo: &Repository,
        source: &Path,
        prior: Option<Generation>,
    ) -> io::Result<Self> {
        use migrasoft_winfs::usn;
        let directory = migrasoft_winfs::open_directory_guard(source)?;
        let location = migrasoft_winfs::volume::directory_volume(&directory)?;
        let identity = migrasoft_winfs::inspect(&directory)?.0;
        if identity.volume_serial != location.serial {
            return Err(bad("NTFS source volume changed"));
        }
        let source = source
            .to_str()
            .ok_or_else(|| bad("Non-Unicode source root"))?;
        let binding = json(serde_json::to_vec(&(
            "NTFS incremental root v1",
            source,
            &location.guid_root,
            identity.volume_serial,
            identity.file_index,
        )))?;
        let root = blake3::keyed_hash(&repo.key, &binding).to_hex().to_string();
        let volume = usn::open_volume(&location)?;
        let journal = usn::query(&volume)?;
        if journal.id == 0 {
            return Err(bad("NTFS journal ID unavailable"));
        }
        let mut baseline = std::collections::BTreeMap::new();
        let mut baseline_window = None;
        if let Some(generation) = prior
            && let Some(index) = generation.usn_index
            && index.root == root
            && continuous(&journal, index.journal, index.start, index.end)
        {
            baseline_window = Some((index.start, index.end));
            for (position, marker) in index.files {
                let entry = &generation.entries[position];
                baseline.insert(entry.path.clone(), (entry.clone(), marker));
            }
        }
        Ok(Self {
            volume,
            serial: identity.volume_serial,
            root,
            journal,
            baseline_window,
            baseline,
            markers: Vec::new(),
            reused: 0,
        })
    }

    pub(super) fn eligible_handle(&self, file: &File) -> bool {
        migrasoft_winfs::inspect(file).is_ok_and(|(identity, streams)| {
            identity.volume_serial == self.serial
                && identity.links == 1
                && identity.attributes & 0xa00 == 0
                && !migrasoft_winfs::has_extra_streams(&streams)
        }) && file.metadata().is_ok_and(|metadata| metadata.len() > 0)
    }

    fn marker(&self, file: &File, exclusive: bool) -> Option<Marker> {
        if !exclusive || !self.eligible_handle(file) {
            return None;
        }
        let (identity, _) = migrasoft_winfs::inspect(file).ok()?;
        // An exclusive data handle establishes that the previous data access session
        // has ended. Never trust a per-file marker from the shared fallback handle.
        let (id, usn) = migrasoft_winfs::usn::query_file_marker(file).ok()?;
        (id == identity.file_index && id != 0).then_some(Marker { file: id, usn })
    }

    pub(super) fn reused_entry(
        &self,
        file: &File,
        exclusive: bool,
        entry: &Entry,
    ) -> Option<Entry> {
        let (previous, marker) = self.baseline.get(&entry.path)?;
        if !candidate(entry)
            || previous.size != entry.size
            || previous.times != entry.times
            || self.marker(file, exclusive)? != *marker
        {
            return None;
        }
        Some(previous.clone())
    }

    pub(super) fn record(
        &mut self,
        file: &File,
        exclusive: bool,
        reused: bool,
        at: usize,
        entry: &Entry,
    ) -> io::Result<()> {
        if !candidate(entry) {
            return Ok(());
        }
        let marker = self.marker(file, exclusive);
        if reused {
            let (_, previous) = self
                .baseline
                .get(&entry.path)
                .ok_or_else(|| bad("Missing NTFS reuse proof"))?;
            if marker.as_ref() != Some(previous) {
                return Err(bad("File journal marker changed during capture"));
            }
            self.reused += 1;
        }
        if let Some(marker) = marker {
            self.markers.push((at, marker, reused));
        }
        Ok(())
    }

    // A lost fence after reuse requires a new full scan, even when no indexed
    // metadata would be written. An unavailable journal may still publish an
    // ordinary scan when all source bytes were read.
    pub(super) fn finish(self) -> io::Result<Option<UsnIndex>> {
        use migrasoft_winfs::usn;
        let retained = |after: &usn::Journal, fence| {
            continuous(after, self.journal.id, self.journal.next, fence)
                && (self.reused == 0
                    || self
                        .baseline_window
                        .is_some_and(|(start, end)| continuous(after, self.journal.id, start, end)))
        };
        let expired = || {
            if self.reused > 0 {
                Err(bad("NTFS reuse fence expired"))
            } else {
                Ok(None)
            }
        };
        let Ok(after) = usn::query(&self.volume) else {
            return expired();
        };
        if !retained(&after, after.next) {
            return expired();
        }

        // A file-scoped marker alone cannot show that a writer session closed.
        // Require an actual CLOSE record before indexing freshly read content.
        let close_floor = after
            .first
            .max(after.lowest_valid)
            .max(after.next.saturating_sub(32 * 1024 * 1024));
        let start = self
            .markers
            .iter()
            .filter(|(_, marker, reused)| !reused && marker.usn >= close_floor)
            .map(|(_, marker, _)| marker.usn)
            .filter(|&usn| usn < after.next)
            .min();
        let mut closed = BTreeSet::new();
        if let Some(start) = start {
            let result = usn::observe_range(start, after.next, |cursor| {
                let page = usn::read(&self.volume, after.id, cursor)?;
                closed.extend(
                    page.records
                        .iter()
                        .filter(|record| record.usn < after.next && is_close_reason(record.reason))
                        .map(|record| (record.file_id, record.usn)),
                );
                Ok(page)
            });
            if result.is_err() {
                closed.clear();
            }
        }
        let Ok(final_window) = usn::query(&self.volume) else {
            return expired();
        };
        if !retained(&final_window, after.next) {
            return expired();
        }
        let oldest = final_window.first.max(final_window.lowest_valid);
        let files = self
            .markers
            .into_iter()
            .filter(|(_, marker, reused)| {
                (oldest..after.next).contains(&marker.usn)
                    && (*reused || closed.contains(&(marker.file, marker.usn)))
            })
            .map(|(index, marker, _)| (index, marker))
            .collect();
        Ok(Some(UsnIndex {
            root: self.root,
            journal: self.journal.id,
            start: self.journal.next,
            end: after.next,
            files,
        }))
    }
}

#[cfg(any(windows, test))]
fn is_close_reason(reason: u32) -> bool {
    reason & 0x8000_0000 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_reason_alone_cannot_seed_reuse() {
        assert!(!is_close_reason(1));
        assert!(is_close_reason(0x8000_0001));
    }

    #[test]
    fn journal_reset_wrap_and_future_endpoint_prevent_reuse() {
        assert!(retained_window(4, 20, 100, 4, 20, 90));
        assert!(!retained_window(4, 20, 100, 5, 20, 90));
        assert!(!retained_window(4, 20, 100, 4, 19, 90));
        assert!(!retained_window(4, 20, 100, 4, 20, 101));
        assert!(!retained_window(4, 21, 100, 4, 20, 90));
        assert!(!retained_window(4, 21, 100, 4, 60, 50));
    }
}
