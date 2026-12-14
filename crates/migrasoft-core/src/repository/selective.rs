//! Journaled, non-overwriting selective recovery into a dedicated new folder.
//! Only trusted, quiescent local NTFS/Unix directories; not a privileged profile merge.
use super::*;
use std::collections::BTreeMap;
const JOURNAL: &str = ".migrasoft-restore";
const MAX_SELECTION: usize = 1024;
#[derive(Debug, Clone, Serialize)]
pub struct RestorePreview {
    pub generation: String,
    pub plan_id: String,
    pub files: usize,
    pub directories: usize,
    pub bytes: u64,
    pub hard_link_groups: usize,
}
#[derive(Debug, Clone, Serialize)]
pub struct RestoreOutcome {
    pub preview: RestorePreview,
    pub already_verified: usize,
    pub newly_restored: usize,
    pub pending_files: usize,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    generation: String,
    destination: String,
    paths: Vec<Vec<String>>,
    manifest_hash: String,
}

pub(super) fn selected<'a>(g: &'a Generation, paths: &[Vec<String>]) -> io::Result<Vec<&'a Entry>> {
    if paths.len() > MAX_SELECTION {
        return Err(bad("too many selections"));
    }
    // Exact component prefixes, not textual prefixes or case-insensitive matches.
    let index: BTreeSet<&[String]> = g.entries.iter().map(|e| e.path.as_slice()).collect();
    let mut roots: BTreeSet<&[String]> = BTreeSet::new();
    let mut ancestors: BTreeSet<&[String]> = BTreeSet::new();
    for p in paths {
        if !crate::adapter::valid_relative(p)
            || !index.contains(p.as_slice())
            || !roots.insert(p.as_slice())
        {
            return Err(bad("invalid, duplicate or missing selection"));
        }
        for depth in 1..p.len() {
            ancestors.insert(&p[..depth]);
        }
    }
    let entries: Vec<_> = g
        .entries
        .iter()
        .filter(|e| {
            roots.is_empty()
                || (e.directory && ancestors.contains(e.path.as_slice()))
                || (1..=e.path.len()).any(|n| roots.contains(&e.path[..n]))
        })
        .collect();
    if entries
        .iter()
        .any(|e| e.path[0].to_uppercase() == JOURNAL.to_uppercase())
    {
        return Err(bad("reserved restore journal name"));
    }
    Ok(entries)
}
// Compare an ordinary, independently owned output file. A content match is not
// enough if the destination is an alias of a file outside the approved tree.
// Windows read handles deny write/delete sharing; Unix remains a trusted-lab path.
pub(super) fn file_matches(p: &Path, e: &Entry) -> io::Result<()> {
    compare_file(p, e, false, None).map(|_| ())
}

pub(super) fn file_matches_identity(
    p: &Path,
    e: &Entry,
    expected: Option<hard_links::Identity>,
) -> io::Result<hard_links::Identity> {
    compare_file(p, e, true, expected)
}

fn compare_file(
    p: &Path,
    e: &Entry,
    allow_group: bool,
    expected: Option<hard_links::Identity>,
) -> io::Result<hard_links::Identity> {
    let observed = hard_links::path_stamp(p)?;
    if observed.size != e.size {
        return Err(bad("existing restore file length differs; leave untouched"));
    }
    if (!allow_group && observed.identity.count != 1)
        || expected.is_some_and(|id| id != observed.identity)
    {
        return Err(bad(
            "restore file has unexpected aliases or identity; leave untouched",
        ));
    }
    #[cfg(windows)]
    let mut f = migrasoft_winfs::open_content(p)?;
    #[cfg(not(windows))]
    let mut f = File::open(p)?;
    if hard_links::stamp(&f)? != observed {
        return Err(bad("restore file changed before open"));
    }
    #[cfg(windows)]
    let original = {
        let (id, listing) = migrasoft_winfs::inspect(&f)?;
        check_capture_attributes(id.attributes)?;
        if (id.attributes & 0x200 != 0 && sparse::ranges(e).is_none())
            || !migrasoft_winfs::match_named_streams(&listing, &streams::expected(e))
        {
            return Err(bad(
                "restore file has unsupported storage or streams; leave untouched",
            ));
        }
        if allow_group {
            hard_links::verify_storage(&f, &id, e.times.as_ref())?;
        }
        id
    };
    let mut h = blake3::Hasher::new();
    let mut buf = [0u8; 65536];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > e.size {
            return Err(bad("restore file grew"));
        }
        h.update(&buf[..n]);
    }
    if total != e.size || h.finalize().to_hex().as_str() != e.digest.as_str() {
        return Err(bad("existing restore file differs; leave untouched"));
    }
    streams::verify(p, e)?;
    if hard_links::stamp(&f)? != observed || hard_links::path_stamp(p)? != observed {
        return Err(bad("restore file changed during verification"));
    }
    #[cfg(windows)]
    if migrasoft_winfs::inspect(&f)?.0 != original {
        return Err(bad("restore file attributes changed during verification"));
    }
    Ok(observed.identity)
}
fn ordinary_directory(p: &Path) -> io::Result<()> {
    if !checked_meta(p)?.is_dir() {
        return Err(bad("directory conflict"));
    }
    #[cfg(windows)]
    {
        let f = migrasoft_winfs::open_metadata(p, false)?;
        let (id, listing) = migrasoft_winfs::inspect(&f)?;
        check_capture_attributes(id.attributes)?;
        if !f.metadata()?.is_dir() || migrasoft_winfs::has_extra_streams(&listing) {
            return Err(bad(
                "unsupported destination directory streams or attributes",
            ));
        }
    }
    Ok(())
}
// Validate both file and directory counts, including empty directories.
#[derive(Debug, Default)]
struct TreeCount {
    files: usize,
    directories: usize,
    links: hard_links::OutputLinks,
}
fn inspect_tree(
    root: &Path,
    entries: &[&Entry],
    groups: &hard_links::Groups<'_>,
    reserved: &str,
) -> io::Result<TreeCount> {
    let index: BTreeMap<_, _> = entries.iter().map(|e| (e.path.clone(), *e)).collect();
    let mut stack = vec![(root.to_path_buf(), Vec::<String>::new())];
    let mut found = TreeCount::default();
    let mut count = 0usize;
    while let Some((dir, relative)) = stack.pop() {
        ordinary_directory(&dir)?;
        for child in fs::read_dir(dir)? {
            let child = child?;
            count += 1;
            if count > MAX_ENTRIES + 1 {
                return Err(bad("unexpected restore tree size"));
            }
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| bad("non-Unicode restore name"))?;
            if relative.is_empty() && name == reserved {
                continue;
            }
            let mut path = relative.clone();
            path.push(name);
            let e = index
                .get(&path)
                .ok_or_else(|| bad("unexpected destination entry; leave untouched"))?;
            if e.directory {
                ordinary_directory(&child.path())?;
                stack.push((child.path(), path));
                found.directories += 1;
            } else {
                let path = child.path();
                if let Some(&group) = groups.get(e.path.as_slice()) {
                    let identity = file_matches_identity(&path, e, None)?;
                    found.links.observe(group, &path, identity)?;
                } else {
                    file_matches(&path, e)?;
                }
                found.files += 1;
            }
        }
    }
    found.links.verify()?;
    Ok(found)
}
pub(super) fn verify_full_tree(root: &Path, g: &Generation, marker: &str) -> io::Result<()> {
    let entries: Vec<_> = g.entries.iter().collect();
    let found = inspect_tree(root, &entries, &hard_links::groups(g), marker)?;
    let summary = g.summary();
    if found.files != summary.files || found.directories != summary.directories {
        return Err(bad("incomplete full restore tree"));
    }
    Ok(())
}
fn complete_tree(found: &TreeCount, preview: &RestorePreview) -> bool {
    found.files == preview.files && found.directories == preview.directories
}
// Journal names are strictly bounded. Never delete unexpected data, including
// unrecognized plaintext remnants. Valid pending files are reported, not reused.
fn pending_count(journal: &Path) -> io::Result<usize> {
    ordinary_directory(journal)?;
    let mut pending = 0usize;
    for item in fs::read_dir(journal)? {
        let item = item?;
        let n = item.file_name();
        let n = n
            .to_str()
            .ok_or_else(|| bad("invalid restore journal entry"))?;
        if !checked_meta(&item.path())?.is_file() {
            return Err(bad("invalid restore journal file"));
        }
        if let Some(suffix) = n.strip_prefix("pending-") {
            if !valid_id(suffix, 32) {
                return Err(bad("unrecognized recovery remnant; leave untouched"));
            }
            pending += 1;
            if pending > MAX_ENTRIES {
                return Err(bad("restore staging limit"));
            }
        } else if !["plan", "lock", "complete"].contains(&n) {
            return Err(bad("unexpected restore journal content; leave untouched"));
        }
    }
    Ok(pending)
}
pub(super) fn destination_path(p: &Path) -> io::Result<PathBuf> {
    let parent = existing_dir(
        p.parent()
            .ok_or_else(|| bad("destination parent required"))?,
    )?;
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| valid_component(n))
        .ok_or_else(|| bad("invalid destination name"))?;
    Ok(parent.join(name))
}
fn make_plan(
    g: &Generation,
    p: &Path,
    paths: &[Vec<String>],
) -> io::Result<(Plan, RestorePreview)> {
    let entries = selected(g, paths)?;
    let mut paths = paths.to_vec();
    paths.sort();
    let plan = Plan {
        version: 1,
        generation: g.id.clone(),
        destination: p
            .to_str()
            .ok_or_else(|| bad("non-Unicode destination"))?
            .into(),
        paths,
        manifest_hash: blake3::hash(&json(serde_json::to_vec(g))?)
            .to_hex()
            .to_string(),
    };
    let encoded = json(serde_json::to_vec(&plan))?;
    if encoded.len() > crypto::MAX_OBJECT {
        return Err(bad("restore plan size limit"));
    }
    let plan_id = blake3::hash(&encoded).to_hex().to_string();
    let preview = RestorePreview {
        generation: g.id.clone(),
        plan_id,
        files: entries.iter().filter(|e| !e.directory).count(),
        directories: entries.iter().filter(|e| e.directory).count(),
        bytes: entries
            .iter()
            .map(|e| e.size + streams::byte_count(e))
            .sum(),
        hard_link_groups: hard_links::selected_group_count(&entries, &hard_links::groups(g)),
    };
    Ok((plan, preview))
}
// Hard-link publication is atomic and refuses an existing target. No unsafe rename fallback.
fn publish_new(journal: &Path, dest: &Path, data: &[u8]) -> io::Result<()> {
    let p = journal.join(format!(
        "pending-{}",
        hex::encode(crypt(crypto::random::<16>())?)
    ));
    let mut f = OpenOptions::new().write(true).create_new(true).open(&p)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    fs::hard_link(&p, dest)?;
    sync_dir(dest.parent().ok_or_else(|| bad("missing parent"))?)?;
    fs::remove_file(p)?;
    sync_dir(journal)
}
impl Repository {
    pub fn preview_restore(
        &self,
        id: &str,
        destination: &Path,
        paths: &[Vec<String>],
    ) -> io::Result<RestorePreview> {
        let _guard = Reader::acquire(&self.root)?;
        let p = destination_path(destination)?;
        if within(&p, &self.root) || within(&self.root, &p) {
            return Err(bad("repository and destination must be disjoint"));
        }
        let g = self.generation_locked(id)?;
        let entries = selected(&g, paths)?;
        hard_links::check_destination(
            p.parent().ok_or_else(|| bad("missing parent"))?,
            &entries,
            &hard_links::groups(&g),
        )?;
        timestamps::preflight(entries.iter().copied())?;
        timestamps::check_storage_destination(
            p.parent().ok_or_else(|| bad("missing parent"))?,
            entries.into_iter(),
        )?;
        let (_, preview) = make_plan(&g, &p, paths)?;
        Ok(preview)
    }
    /// Requires explicit approval of exact preview ID. Resume only a matching authenticated journal.
    pub fn restore_selected(
        &self,
        id: &str,
        destination: &Path,
        paths: &[Vec<String>],
        approval: &str,
        resume: bool,
    ) -> io::Result<RestoreOutcome> {
        let _guard = Reader::acquire(&self.root)?;
        self.restore_selected_locked(id, destination, paths, approval, resume)
    }
    pub(super) fn restore_selected_locked(
        &self,
        id: &str,
        destination: &Path,
        paths: &[Vec<String>],
        approval: &str,
        resume: bool,
    ) -> io::Result<RestoreOutcome> {
        let dest = destination_path(destination)?;
        if within(&dest, &self.root) || within(&self.root, &dest) {
            return Err(bad("repository and destination must be disjoint"));
        }
        let g = self.generation_locked(id)?;
        let entries = selected(&g, paths)?;
        let groups = hard_links::groups(&g);
        hard_links::check_destination(
            dest.parent().ok_or_else(|| bad("missing parent"))?,
            &entries,
            &groups,
        )?;
        timestamps::preflight(entries.iter().copied())?;
        let (plan, preview) = make_plan(&g, &dest, paths)?;
        if approval != preview.plan_id {
            return Err(bad("restore plan changed or was not approved"));
        }
        timestamps::check_storage_destination(
            dest.parent().ok_or_else(|| bad("missing parent"))?,
            entries.iter().copied(),
        )?;
        if !resume {
            capacity::check_fresh(
                dest.parent().ok_or_else(|| bad("missing parent"))?,
                entries.iter().copied(),
            )?;
        }
        // Authenticate every selected file before the first destination change.
        for e in &entries {
            if !e.directory {
                self.stream_file(e, io::sink())?;
            }
        }
        let journal = dest.join(JOURNAL);
        if !resume {
            fs::create_dir(&dest)?;
            sync_dir(dest.parent().ok_or_else(|| bad("missing parent"))?)?;
            fs::create_dir(&journal)?;
            sync_dir(&dest)?;
            let data = crypt(crypto::seal(
                &self.key,
                &self.repo,
                &json(serde_json::to_vec(&plan))?,
            ))?;
            publish_new(&journal, &journal.join("plan"), &data)?;
        }
        check_ancestors(&journal)?;
        if !checked_meta(&journal)?.is_dir() {
            return Err(bad("missing restore journal"));
        }
        let saved = crypt(crypto::open(
            &self.key,
            &self.repo,
            &bounded_read(&journal.join("plan"), MAX_BLOB)?,
        ))?;
        let saved: Plan = json(serde_json::from_slice(&saved))?;
        if saved != plan {
            return Err(bad("restore journal does not match approved plan"));
        }
        let lock_path = journal.join("lock");
        let lock = match fs::symlink_metadata(&lock_path) {
            Ok(_) => {
                if !checked_meta(&lock_path)?.is_file() {
                    return Err(bad("invalid restore lock"));
                }
                OpenOptions::new().read(true).write(true).open(&lock_path)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&lock_path)?,
            Err(e) => return Err(e),
        };
        fs2::FileExt::try_lock_exclusive(&lock)?;
        let _pending_before = pending_count(&journal)?;
        let mut observed = inspect_tree(&dest, &entries, &groups, JOURNAL)?;
        let already_verified = observed.files;
        let receipt = journal.join("complete");
        let completed = match fs::symlink_metadata(&receipt) {
            Ok(_) => {
                let b = crypt(crypto::open(
                    &self.key,
                    &self.repo,
                    &bounded_read(&receipt, MAX_BLOB)?,
                ))?;
                if &b[..] != preview.plan_id.as_bytes() || !complete_tree(&observed, &preview) {
                    return Err(bad("completed restore no longer matches plan"));
                }
                true
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e),
        };
        let mut newly_restored = 0;
        if !completed {
            for e in &entries {
                let p = dest.join(e.path.iter().fold(PathBuf::new(), |mut p, c| {
                    p.push(c);
                    p
                }));
                check_ancestors(p.parent().ok_or_else(|| bad("missing parent"))?)?;
                let group = groups.get(e.path.as_slice()).copied();
                match fs::symlink_metadata(&p) {
                    Ok(_) => {
                        if e.directory {
                            ordinary_directory(&p)?;
                            timestamps::prepare_directory(&p, e, false)?;
                        } else if let Some(group) = group {
                            let expected = observed
                                .links
                                .expected(group)
                                .ok_or_else(|| bad("Unplanned file appeared during recovery"))?;
                            file_matches_identity(&p, e, Some(expected))?;
                        } else {
                            file_matches(&p, e)?;
                        }
                        continue;
                    }
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                    Err(err) => return Err(err),
                }
                if e.directory {
                    fs::create_dir(&p)?;
                    timestamps::prepare_directory(&p, e, false)?;
                    sync_dir(p.parent().ok_or_else(|| bad("missing parent"))?)?;
                } else {
                    if let Some(group) = group
                        && observed.links.create_alias(group, &p, e)?
                    {
                        newly_restored += 1;
                        continue;
                    }
                    let temp = journal.join(format!(
                        "pending-{}",
                        hex::encode(crypt(crypto::random::<16>())?)
                    ));
                    let mut f = OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&temp)?;
                    self.stream_file(e, &mut f)?;
                    f.sync_all()?;
                    drop(f);
                    timestamps::prepare_file_storage(&temp, e)?;
                    streams::restore_new(&temp, e)?;
                    file_matches(&temp, e)?;
                    fs::hard_link(&temp, &p)?;
                    sync_dir(p.parent().ok_or_else(|| bad("missing parent"))?)?;
                    fs::remove_file(temp)?;
                    sync_dir(&journal)?;
                    file_matches(&p, e)?;
                    if let Some(group) = group {
                        observed
                            .links
                            .observe(group, &p, file_matches_identity(&p, e, None)?)?;
                    }
                    newly_restored += 1;
                }
            }
            observed = inspect_tree(&dest, &entries, &groups, JOURNAL)?;
            if !complete_tree(&observed, &preview) {
                return Err(bad("incomplete final restore verification"));
            }
            timestamps::finish_with_links(
                &dest,
                entries.iter().copied(),
                false,
                &groups,
                &observed.links,
            )?;
            let data = crypt(crypto::seal(
                &self.key,
                &self.repo,
                preview.plan_id.as_bytes(),
            ))?;
            publish_new(&journal, &receipt, &data)?;
        }
        timestamps::finish_with_links(
            &dest,
            entries.iter().copied(),
            true,
            &groups,
            &observed.links,
        )?;
        let pending_files = pending_count(&journal)?;
        Ok(RestoreOutcome {
            preview,
            already_verified,
            newly_restored,
            pending_files,
        })
    }
}

/// Derive the exact child approval without requiring a not-yet-created parent.
pub(super) fn workflow_preview(g: &Generation, destination: &Path) -> io::Result<RestorePreview> {
    timestamps::preflight(selected(g, &[])?.into_iter())?;
    Ok(make_plan(g, destination, &[])?.1)
}
impl Repository {
    /// Verify a completed child without changing any content or metadata. An incomplete
    /// child is resumable only if its authenticated plan matches the approved workflow.
    pub(super) fn inspect_workflow_child(
        &self,
        g: &Generation,
        dest: &Path,
        approval: &str,
    ) -> io::Result<(bool, usize)> {
        check_ancestors(dest)?;
        let journal = dest.join(JOURNAL);
        check_ancestors(&journal)?;
        if !checked_meta(&journal)?.is_dir() {
            return Err(bad("missing child journal"));
        }
        let lock_path = journal.join("lock");
        let _child_lock = match fs::symlink_metadata(&lock_path) {
            Ok(_) => {
                if !checked_meta(&lock_path)?.is_file() {
                    return Err(bad("invalid child lock"));
                }
                let f = OpenOptions::new().read(true).write(true).open(&lock_path)?;
                fs2::FileExt::try_lock_exclusive(&f)?;
                Some(f)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let (plan, preview) = make_plan(g, dest, &[])?;
        if preview.plan_id != approval {
            return Err(bad("child approval changed"));
        }
        let saved: Plan = json(serde_json::from_slice(&crypt(crypto::open(
            &self.key,
            &self.repo,
            &bounded_read(&journal.join("plan"), MAX_BLOB)?,
        ))?))?;
        if saved != plan {
            return Err(bad("child journal differs from workflow"));
        }
        let pending = pending_count(&journal)?;
        let receipt = journal.join("complete");
        match fs::symlink_metadata(&receipt) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok((false, pending)),
            Err(e) => Err(e),
            Ok(_) => {
                if _child_lock.is_none() {
                    return Err(bad("completed child lock missing"));
                }
                let data = crypt(crypto::open(
                    &self.key,
                    &self.repo,
                    &bounded_read(&receipt, MAX_BLOB)?,
                ))?;
                if &data[..] != approval.as_bytes() {
                    return Err(bad("child receipt differs"));
                }
                let entries = selected(g, &[])?;
                let groups = hard_links::groups(g);
                let observed = inspect_tree(dest, &entries, &groups, JOURNAL)?;
                if !complete_tree(&observed, &preview) {
                    return Err(bad("completed child no longer matches workflow"));
                }
                timestamps::finish_with_links(
                    dest,
                    entries.into_iter(),
                    true,
                    &groups,
                    &observed.links,
                )?;
                Ok((true, pending))
            }
        }
    }
}
