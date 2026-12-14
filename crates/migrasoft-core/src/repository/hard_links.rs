//! Authenticated hard-link groups within ordinary folder captures.
use super::*;
use std::{
    collections::{BTreeMap, HashMap},
    time::SystemTime,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct FileKey(u64, u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Identity {
    key: FileKey,
    pub(super) count: u64,
}

pub(super) fn identity(file: &File) -> io::Result<Identity> {
    #[cfg(windows)]
    {
        let id = migrasoft_winfs::inspect(file)?.0;
        Ok(Identity {
            key: FileKey(u64::from(id.volume_serial), id.file_index),
            count: u64::from(id.links),
        })
    }
    #[cfg(unix)]
    {
        identity_unix(&file.metadata()?)
    }
}

#[cfg(unix)]
pub(super) fn identity_unix(metadata: &Metadata) -> io::Result<Identity> {
    use std::os::unix::fs::MetadataExt;
    if !metadata.is_file() || metadata.nlink() == 0 {
        return Err(bad("Expected a linked regular file"));
    }
    Ok(Identity {
        key: FileKey(metadata.dev(), metadata.ino()),
        count: metadata.nlink(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    pub(super) identity: Identity,
    pub(super) size: u64,
    pub(super) modified: SystemTime,
}

pub(super) fn stamp(file: &File) -> io::Result<Stamp> {
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(bad("Hard-link member is not an ordinary file"));
    }
    Ok(Stamp {
        identity: identity(file)?,
        size: metadata.len(),
        modified: metadata.modified()?,
    })
}

pub(super) fn path_stamp(path: &Path) -> io::Result<Stamp> {
    check_ancestors(path.parent().ok_or_else(|| bad("Missing file parent"))?)?;
    stamp_checked_path(path)
}

fn stamp_checked_path(path: &Path) -> io::Result<Stamp> {
    let metadata = checked_meta(path)?;
    if !metadata.is_file() {
        return Err(bad("Hard-link path is not an ordinary file"));
    }
    #[cfg(windows)]
    let file = migrasoft_winfs::open_metadata(path, false)?;
    #[cfg(unix)]
    let file = File::open(path)?;
    let observed = stamp(&file)?;
    #[cfg(unix)]
    if observed.identity != identity_unix(&metadata)? {
        return Err(bad("Hard-link path changed during inspection"));
    }
    if observed.size != metadata.len() || observed.modified != metadata.modified()? {
        return Err(bad("Hard-link path changed during inspection"));
    }
    Ok(observed)
}

pub(super) struct Census<T> {
    groups: HashMap<FileKey, (u64, Vec<T>)>,
}

impl<T> Default for Census<T> {
    fn default() -> Self {
        Self {
            groups: HashMap::new(),
        }
    }
}

impl<T> Census<T> {
    pub(super) fn record(&mut self, identity: Identity, member: T) -> io::Result<()> {
        if identity.count > MAX_ENTRIES as u64 {
            return Err(bad("Hard-link group exceeds the capture limit"));
        }
        if identity.count > 1 {
            let (count, members) = self
                .groups
                .entry(identity.key)
                .or_insert_with(|| (identity.count, Vec::new()));
            if *count != identity.count || members.len() as u64 >= *count {
                return Err(bad("Hard-link count changed during the scan"));
            }
            members.push(member);
        }
        Ok(())
    }

    pub(super) fn groups(self) -> impl Iterator<Item = (u64, Vec<T>)> {
        self.groups.into_values()
    }
}

#[derive(Default)]
pub(super) struct Capture {
    census: Census<(usize, Stamp)>,
}

impl Capture {
    pub(super) fn record(&mut self, index: usize, observed: Stamp) -> io::Result<()> {
        self.census.record(observed.identity, (index, observed))
    }

    pub(super) fn finish(self, root: &Path, entries: &[Entry]) -> io::Result<Vec<Vec<usize>>> {
        self.finish_using(entries, |parts| {
            path_stamp(&root.join(parts.iter().collect::<PathBuf>()))
        })
    }

    #[cfg(all(windows, feature = "vss-production"))]
    pub(super) fn finish_shadow(
        self,
        roots: &[PathBuf],
        wrapped: bool,
        entries: &[Entry],
    ) -> io::Result<Vec<Vec<usize>>> {
        self.finish_using(entries, |parts| {
            let (root, relative) = if wrapped {
                let (label, relative) = parts
                    .split_first()
                    .ok_or_else(|| bad("Missing snapshot root label"))?;
                let index = label
                    .strip_prefix("Source-")
                    .and_then(|number| number.parse::<usize>().ok())
                    .and_then(|number| number.checked_sub(1))
                    .ok_or_else(|| bad("Invalid snapshot root label"))?;
                (
                    roots
                        .get(index)
                        .ok_or_else(|| bad("Snapshot root index exceeds plan"))?,
                    relative,
                )
            } else {
                (&roots[0], parts)
            };
            let path = root.join(relative.iter().collect::<PathBuf>());
            for ancestor in path
                .ancestors()
                .skip(1)
                .take_while(|ancestor| ancestor.starts_with(root))
            {
                checked_meta(ancestor)?;
            }
            stamp_checked_path(&path)
        })
    }

    fn finish_using(
        self,
        entries: &[Entry],
        read: impl Fn(&[String]) -> io::Result<Stamp>,
    ) -> io::Result<Vec<Vec<usize>>> {
        let mut result = Vec::new();
        for (expected, members) in self.census.groups() {
            if members.len() as u64 != expected {
                return Err(bad("Hard-link group crosses the selected backup root"));
            }
            let mut group = Vec::with_capacity(members.len());
            for (index, observed) in members {
                if read(&entries[index].path)? != observed {
                    return Err(bad("Hard-link member changed before commit"));
                }
                group.push(index);
            }
            result.push(group);
        }
        result.sort_unstable_by_key(|group| group[0]);
        Ok(result)
    }
}

pub(super) fn supported(entry: &Entry) -> bool {
    !entry.directory
        && entry.permissions.is_none()
        && entry
            .times
            .as_ref()
            .is_none_or(|times| times.attributes.is_some() && times.ntfs_compressed.is_some())
}

pub(super) fn validate(generation: &Generation) -> io::Result<()> {
    if !generation.hard_links.is_empty() && generation.personal_origin.is_some() {
        return Err(bad(
            "Hard-link groups require an ordinary folder generation",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut previous = None;
    for group in &generation.hard_links {
        let [first, _, ..] = group.as_slice() else {
            return Err(bad("Hard-link groups need at least two entries"));
        };
        if previous.is_some_and(|index| index >= *first)
            || !group.windows(2).all(|pair| pair[0] < pair[1])
        {
            return Err(bad("Hard-link groups are not in canonical order"));
        }
        previous = Some(*first);
        let canonical = generation
            .entries
            .get(*first)
            .ok_or_else(|| bad("Hard-link entry index out of range"))?;
        for index in group {
            let entry = generation
                .entries
                .get(*index)
                .ok_or_else(|| bad("Hard-link entry index out of range"))?;
            if !seen.insert(*index)
                || !supported(entry)
                || entry.size != canonical.size
                || entry.digest != canonical.digest
                || entry.chunks != canonical.chunks
                || entry.times != canonical.times
                || entry.named_streams != canonical.named_streams
            {
                return Err(bad(
                    "Hard-link group contains duplicate or inconsistent entries",
                ));
            }
        }
    }
    Ok(())
}

pub(super) type Groups<'a> = BTreeMap<&'a [String], usize>;

pub(super) fn groups(generation: &Generation) -> Groups<'_> {
    generation
        .hard_links
        .iter()
        .flat_map(|group| {
            group
                .iter()
                .map(|&index| (generation.entries[index].path.as_slice(), group[0]))
        })
        .collect()
}

pub(super) fn selected_group_count(entries: &[&Entry], groups: &Groups<'_>) -> usize {
    let mut seen = BTreeSet::new();
    let mut linked = BTreeSet::new();
    for group in entries
        .iter()
        .filter_map(|entry| groups.get(entry.path.as_slice()))
    {
        if !seen.insert(*group) {
            linked.insert(*group);
        }
    }
    linked.len()
}

pub(super) fn check_destination(
    parent: &Path,
    entries: &[&Entry],
    groups: &Groups<'_>,
) -> io::Result<()> {
    #[cfg(windows)]
    if selected_group_count(entries, groups) > 0 {
        let handle = migrasoft_winfs::open_directory_guard(parent)?;
        let volume = migrasoft_winfs::volume::directory_volume(&handle)?;
        if !matches!(volume.drive_type, 2 | 3) || !volume.filesystem.eq_ignore_ascii_case("NTFS") {
            return Err(bad("Hard-link recovery requires a local NTFS destination"));
        }
    }
    #[cfg(not(windows))]
    let _ = (parent, entries, groups);
    Ok(())
}

/// Compare group membership independently of the order entries were scanned.
pub(super) fn signatures(generation: &Generation) -> io::Result<BTreeMap<&[String], blake3::Hash>> {
    let mut result = BTreeMap::new();
    for group in &generation.hard_links {
        let mut paths: Vec<_> = group
            .iter()
            .map(|&index| generation.entries[index].path.as_slice())
            .collect();
        paths.sort_unstable();
        let signature = blake3::hash(&json(serde_json::to_vec(&paths))?);
        result.extend(paths.into_iter().map(|path| (path, signature)));
    }
    Ok(result)
}

#[derive(Debug)]
struct OutputGroup {
    first: PathBuf,
    identity: Identity,
    observed_names: u64,
}

#[derive(Debug, Default)]
pub(super) struct OutputLinks {
    groups: HashMap<usize, OutputGroup>,
}

impl OutputLinks {
    // During scanning the observed link count may exceed the number of names
    // visited so far. The caller must check completeness before using the group.
    pub(super) fn observe(
        &mut self,
        group: usize,
        path: &Path,
        identity: Identity,
    ) -> io::Result<()> {
        let existing = self.groups.entry(group).or_insert_with(|| OutputGroup {
            first: path.to_owned(),
            identity,
            observed_names: 0,
        });
        if existing.identity != identity {
            return Err(bad("Restored hard-link names refer to different files"));
        }
        existing.observed_names += 1;
        Ok(())
    }

    pub(super) fn verify(&self) -> io::Result<()> {
        if self
            .groups
            .values()
            .any(|group| group.observed_names != group.identity.count)
        {
            return Err(bad(
                "Restore file has hard links outside the approved output; leave untouched",
            ));
        }
        Ok(())
    }

    pub(super) fn expected(&self, group: usize) -> Option<Identity> {
        self.groups.get(&group).map(|group| group.identity)
    }

    pub(super) fn create_alias(
        &mut self,
        group: usize,
        path: &Path,
        entry: &Entry,
    ) -> io::Result<bool> {
        let Some(observed) = self.groups.get_mut(&group) else {
            return Ok(false);
        };
        let parent = path
            .parent()
            .ok_or_else(|| bad("Missing link destination parent"))?;
        check_ancestors(parent)?;
        // Revalidate the already verified source just before creating an alias.
        let before =
            selective::file_matches_identity(&observed.first, entry, Some(observed.identity))?;
        fs::hard_link(&observed.first, path)?;
        let expected = Identity {
            count: before.count + 1,
            ..before
        };
        selective::file_matches_identity(path, entry, Some(expected))?;
        if path_stamp(&observed.first)?.identity != expected {
            return Err(bad("Hard-link source changed during publication"));
        }
        sync_dir(parent)?;
        observed.identity = expected;
        observed.observed_names += 1;
        Ok(true)
    }
}

#[cfg(windows)]
pub(super) fn verify_storage(
    file: &File,
    id: &migrasoft_winfs::FileIdentity,
    times: Option<&BasicTimes>,
) -> io::Result<()> {
    let compression = times
        .and_then(|times| times.ntfs_compressed)
        .unwrap_or(false);
    let sparse_ranges = times.and_then(|times| times.sparse_ranges.as_deref());
    if compression != (id.attributes & 0x800 != 0)
        || sparse_ranges.is_some() != (id.attributes & 0x200 != 0)
    {
        return Err(bad(
            "Hard-link compression or sparse state differs; leave untouched",
        ));
    }
    if let Some(expected) = sparse_ranges
        && migrasoft_winfs::sparse_ranges(file)? != expected
    {
        return Err(bad("Hard-link sparse allocation differs; leave untouched"));
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn finish_metadata(
    path: &Path,
    times: &BasicTimes,
    entry: &Entry,
    expected: Identity,
    verify_only: bool,
) -> io::Result<()> {
    let named_streams = streams::expected(entry);
    let attributes = times
        .attributes
        .ok_or_else(|| bad("Missing linked file attributes"))?;
    let inspect = || -> io::Result<(migrasoft_winfs::FileIdentity, Option<BasicTimes>)> {
        let file = migrasoft_winfs::open_content(path)?;
        let (id, listed) = migrasoft_winfs::inspect(&file)?;
        let observed = Identity {
            key: FileKey(u64::from(id.volume_serial), id.file_index),
            count: u64::from(id.links),
        };
        if observed != expected || !migrasoft_winfs::match_named_streams(&listed, &named_streams) {
            return Err(bad(
                "Linked metadata target differs from the verified output group",
            ));
        }
        verify_storage(&file, &id, Some(times))?;
        let mut actual = timestamps::capture(&file.metadata()?)?;
        if let Some(actual) = &mut actual {
            // verify_storage already checked the allocated ranges on this handle.
            actual.sparse_ranges.clone_from(&times.sparse_ranges);
        }
        Ok((id, actual))
    };
    let (id, observed) = inspect()?;
    if !verify_only && observed.as_ref() != Some(times) {
        migrasoft_winfs::set_linked_basic_metadata(
            path,
            times.created,
            times.modified,
            attributes,
            &named_streams,
            &id,
        )?;
    }
    if inspect()?.1.as_ref() != Some(times) {
        return Err(bad("Restored hard-link metadata differs"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_and_restore_preserve_links_without_linking_equal_independent_files() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::write(source.join("one"), b"same bytes").unwrap();
        #[cfg(windows)]
        fs::write(source.join("one:ExampleStream"), b"stream bytes").unwrap();
        fs::hard_link(source.join("one"), source.join("nested/two")).unwrap();
        fs::hard_link(source.join("one"), source.join("nested/three")).unwrap();
        fs::write(source.join("copy"), b"same bytes").unwrap();
        let repo_path = temp.path().join("repo");
        let password = b"hard link round-trip password";
        let (repo, _) = Repository::create(&repo_path, password, false).unwrap();
        let backed_up = repo.backup(&source).unwrap().generation.id;
        let archived = repo.generation(&backed_up).unwrap();
        assert_eq!(archived.hard_links.len(), 1);
        assert_eq!(archived.hard_links[0].len(), 3);
        let mut invalid = archived.clone();
        invalid.hard_links[0].push(usize::MAX);
        assert!(invalid.validate(&backed_up).is_err());
        let mut invalid = archived.clone();
        let index = invalid.hard_links[0][1];
        invalid.entries[index].digest = "1".repeat(64);
        assert!(invalid.validate(&backed_up).is_err());
        let archive = temp.path().join("linked-backup.ma02");
        repo.export(&backed_up, &archive).unwrap();
        let imported_path = temp.path().join("imported");
        Repository::import(&archive, &imported_path, password, false).unwrap();
        let imported = Repository::open(&imported_path, password, false).unwrap();
        let restored = temp.path().join("restored");
        imported.restore_new(&backed_up, &restored).unwrap();
        let one = path_stamp(&restored.join("one")).unwrap().identity;
        assert_eq!(one.count, 3);
        assert_eq!(
            path_stamp(&restored.join("nested/two")).unwrap().identity,
            one
        );
        assert_eq!(
            path_stamp(&restored.join("nested/three")).unwrap().identity,
            one
        );
        assert_eq!(
            path_stamp(&restored.join("copy")).unwrap().identity.count,
            1
        );
        #[cfg(windows)]
        assert_eq!(
            fs::read(restored.join("nested/two:ExampleStream")).unwrap(),
            b"stream bytes"
        );

        let selected = temp.path().join("selected");
        let paths = vec![vec!["nested".into()]];
        let preview = imported
            .preview_restore(&backed_up, &selected, &paths)
            .unwrap();
        imported
            .restore_selected(&backed_up, &selected, &paths, &preview.plan_id, false)
            .unwrap();
        let two = path_stamp(&selected.join("nested/two")).unwrap().identity;
        assert_eq!(two.count, 2);
        assert_eq!(
            path_stamp(&selected.join("nested/three")).unwrap().identity,
            two
        );
        assert!(!selected.join("one").exists());
        imported
            .restore_selected(&backed_up, &selected, &paths, &preview.plan_id, true)
            .unwrap();

        let single = temp.path().join("single");
        let subset = vec![vec!["one".into()]];
        let preview_single = imported
            .preview_restore(&backed_up, &single, &subset)
            .unwrap();
        imported
            .restore_selected(&backed_up, &single, &subset, &preview_single.plan_id, false)
            .unwrap();
        assert_eq!(path_stamp(&single.join("one")).unwrap().identity.count, 1);

        let outside = temp.path().join("outside");
        fs::hard_link(selected.join("nested/two"), &outside).unwrap();
        assert!(
            imported
                .restore_selected(&backed_up, &selected, &paths, &preview.plan_id, true)
                .is_err()
        );
        assert_eq!(fs::read(&outside).unwrap(), b"same bytes");
        fs::remove_file(outside).unwrap();

        // Resume an incomplete known group after one of its output names disappeared.
        fs::remove_file(selected.join(".migrasoft-restore/complete")).unwrap();
        fs::remove_file(selected.join("nested/three")).unwrap();
        let repaired = imported
            .restore_selected(&backed_up, &selected, &paths, &preview.plan_id, true)
            .unwrap();
        assert_eq!((repaired.already_verified, repaired.newly_restored), (1, 1));
        let two = path_stamp(&selected.join("nested/two")).unwrap().identity;
        assert_eq!(two.count, 2);
        assert_eq!(
            path_stamp(&selected.join("nested/three")).unwrap().identity,
            two
        );

        // A content-identical but unrelated file never substitutes for the alias.
        fs::remove_file(selected.join("nested/three")).unwrap();
        fs::write(selected.join("nested/three"), b"same bytes").unwrap();
        #[cfg(windows)]
        fs::write(selected.join("nested/three:ExampleStream"), b"stream bytes").unwrap();
        assert!(
            imported
                .restore_selected(&backed_up, &selected, &paths, &preview.plan_id, true)
                .is_err()
        );
    }

    #[test]
    fn old_generation_without_link_metadata_round_trips_unchanged() {
        let raw = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","timestamp":10,"entries":[]}"#;
        let old: Generation = serde_json::from_str(raw).unwrap();
        assert!(old.hard_links.is_empty());
        assert_eq!(serde_json::to_string(&old).unwrap(), raw);
    }
}
