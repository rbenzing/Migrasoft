//! Restricted current-user known-folder merge. No account/ACL changes, overwrites,
//! deletions of existing data or directory metadata changes. Existing files can be
//! skipped by content or preserved beside a deterministic alternate name. Native
//! Windows acceptance is mandatory; do not use on actual profiles before validation.
use super::*;
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MergeItem {
    pub source: Vec<String>,
    pub destination: Vec<String>,
    pub action: &'static str,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MergePreview {
    pub folder: String,
    pub source_sid: String,
    pub source_profile: String,
    pub sid: String,
    pub root: String,
    pub approval: String,
    pub items: Vec<MergeItem>,
    pub new_files: usize,
    pub existing_files: usize,
    pub renamed_files: usize,
    pub new_dirs: usize,
}
#[derive(Debug, Serialize)]
pub struct MergeReport {
    pub created_files: usize,
    pub created_dirs: usize,
    pub existing_files: usize,
    pub completed: bool,
    pub error: Option<String>,
}
#[cfg(any(windows, test))]
fn conflict_name(name: &str, id: &str, path: &[String]) -> io::Result<String> {
    let suffix = format!(
        ".migrasoft-{}-{}",
        &id[..8],
        &blake3::hash(&json(serde_json::to_vec(path))?).to_hex()[..8]
    );
    let mut truncated = String::new();
    let mut n = suffix.encode_utf16().count();
    for c in name.chars() {
        if n + c.len_utf16() > 255 {
            break;
        }
        n += c.len_utf16();
        truncated.push(c);
    }
    let result = format!("{}{suffix}", truncated.trim_end_matches([' ', '.']));
    if !valid_component(&result) {
        return Err(bad("No safe conflict filename"));
    }
    Ok(result)
}
#[cfg(windows)]
mod native {
    use super::*;
    use std::{collections::BTreeMap, os::windows::fs::OpenOptionsExt};
    fn exact_file(p: &Path, e: &Entry) -> io::Result<()> {
        selective::file_matches(p, e)?;
        let mut local = e.clone();
        local.path = vec![
            p.file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| bad("Missing file name"))?
                .into(),
        ];
        timestamps::finish(
            p.parent().ok_or_else(|| bad("Missing file parent"))?,
            [&local].into_iter(),
            true,
        )
    }
    // Open from the volume root downward. Each held parent denies write/delete
    // sharing; reparse points are rejected by the Win32 handle boundary.
    fn pin_dir(path: &Path) -> io::Result<Vec<File>> {
        use std::path::Component;
        let mut current = PathBuf::new();
        let mut held = Vec::new();
        for c in path.components() {
            match c {
                Component::Prefix(_) => current.push(c.as_os_str()),
                Component::RootDir | Component::Normal(_) => {
                    current.push(c.as_os_str());
                    held.push(migrasoft_winfs::open_directory_guard(&current)?);
                }
                _ => return Err(bad("Unsafe directory component")),
            }
        }
        if held.is_empty() {
            return Err(bad("Absolute local directory required"));
        }
        Ok(held)
    }
    fn at(root: &Path, components: &[String]) -> PathBuf {
        let mut p = root.to_path_buf();
        for c in components {
            p.push(c);
        }
        p
    }
    fn stat(p: &Path) -> io::Result<Option<Metadata>> {
        match fs::symlink_metadata(p) {
            Ok(m) => {
                if unsafe_meta(&m) {
                    Err(bad("Unsafe destination entry"))
                } else {
                    Ok(Some(m))
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn destination(folder: &str) -> io::Result<(String, PathBuf, PathBuf)> {
        crate::known_folders::selected_ids(&[folder.into()])?;
        let id = crate::profile_identity::current()?;
        if !id.eligible {
            return Err(bad("Verified non-elevated current-user profile required"));
        }
        let profile = existing_dir(Path::new(&id.token_profile))?;
        let found = crate::known_folders::discover()
            .into_iter()
            .find(|f| f.id == folder)
            .and_then(|f| f.path)
            .ok_or_else(|| bad("Known folder unavailable"))?;
        let root = crate::known_folders::resolve_root(&found)?;
        if !within(&root, &profile) || root == profile {
            return Err(bad(
                "Redirected folders outside the verified profile are not supported by live merge",
            ));
        }
        Ok((id.sid, root, profile))
    }
    impl Repository {
        fn personal_merge_plan(
            &self,
            g: &Generation,
            folder: &str,
            mapping: Option<&str>,
        ) -> io::Result<(MergePreview, PathBuf, Vec<File>)> {
            let origin = g.personal_origin.as_ref().ok_or_else(|| {
                bad("No authenticated personal capture provenance; use dedicated recovery")
            })?;
            if !origin.folders.iter().any(|id| id == folder) {
                return Err(bad("Folder absent from authenticated personal capture"));
            }
            let (sid, root, profile) = destination(folder)?;
            if within(&root, &self.root) || within(&self.root, &root) {
                return Err(bad("Repository and personal folder must be disjoint"));
            }
            let held = pin_dir(&root)?;
            if let Some(mapping) = mapping {
                self.verify_merge_mapping(g, mapping, &sid, &profile)?;
            }
            let root_entry = g
                .entries
                .iter()
                .find(|e| e.path.len() == 1 && e.path[0] == folder && e.directory)
                .ok_or_else(|| bad("Generation has no matching personal folder root"))?;
            let selected: Vec<_> = g
                .entries
                .iter()
                .filter(|e| e.path.first().is_some_and(|n| n == folder))
                .collect();
            if root_entry.permissions.is_some() || selected.len() > 2001 {
                return Err(bad(
                    "ACL-bearing or oversized live merge selection; use dedicated recovery",
                ));
            }
            if selected.iter().any(|e| {
                e.directory
                    && e.times
                        .as_ref()
                        .is_some_and(|t| t.ntfs_compressed == Some(true))
            }) {
                return Err(bad("Compressed directories require dedicated recovery"));
            }
            timestamps::preflight(selected.iter().copied())?;
            timestamps::check_storage_destination(&root, selected.iter().copied())?;
            let archived: BTreeSet<Vec<String>> = selected
                .iter()
                .map(|e| e.path[1..].iter().map(|n| n.to_uppercase()).collect())
                .collect();
            let mut names = BTreeSet::new();
            let mut dirs: BTreeMap<Vec<String>, bool> = BTreeMap::new();
            dirs.insert(vec![], true);
            let mut items = Vec::new();
            let mut new_files = 0;
            let mut existing_files = 0;
            let mut renamed_files = 0;
            let mut new_dirs = 0;
            for e in selected.into_iter().filter(|e| e.path.len() > 1) {
                let mut rel = e.path[1..].to_vec();
                let parent = &rel[..rel.len() - 1];
                let parent_exists = *dirs
                    .get(parent)
                    .ok_or_else(|| bad("Missing archived directory parent"))?;
                let parent_path = at(&root, parent);
                let _parent_guard = if parent_exists {
                    Some(pin_dir(&parent_path)?)
                } else {
                    None
                };
                let current = if parent_exists {
                    stat(&at(&root, &rel))?
                } else {
                    None
                };
                let action = if e.directory {
                    let exists = match current {
                        Some(m) if m.is_dir() => true,
                        Some(_) => {
                            return Err(bad(
                                "Existing file blocks archived directory; use dedicated recovery",
                            ));
                        }
                        None => false,
                    };
                    dirs.insert(rel.clone(), exists);
                    if exists {
                        "existing_directory"
                    } else {
                        new_dirs += 1;
                        "create_directory"
                    }
                } else if current.as_ref().is_some_and(|m| m.is_file())
                    && exact_file(&at(&root, &rel), e).is_ok()
                {
                    existing_files += 1;
                    "existing_file"
                } else if current.is_some() {
                    let last = rel.len() - 1;
                    rel[last] = conflict_name(&rel[last], &g.id, &e.path)?;
                    let key: Vec<_> = rel.iter().map(|n| n.to_uppercase()).collect();
                    if archived.contains(&key) {
                        return Err(bad("Conflict name collides with archived entry"));
                    }
                    match stat(&at(&root, &rel))? {
                        Some(m) if m.is_file() && exact_file(&at(&root, &rel), e).is_ok() => {
                            existing_files += 1;
                            "existing_file"
                        }
                        Some(_) => {
                            return Err(bad(
                                "Alternate destination occupied; use dedicated recovery",
                            ));
                        }
                        None => {
                            new_files += 1;
                            renamed_files += 1;
                            "preserve_both"
                        }
                    }
                } else {
                    new_files += 1;
                    "create_file"
                };
                if !names.insert(rel.iter().map(|n| n.to_uppercase()).collect::<Vec<_>>()) {
                    return Err(bad("Ambiguous merge destination"));
                }
                items.push(MergeItem {
                    source: e.path.clone(),
                    destination: rel,
                    action,
                });
            }
            let root_text = root
                .to_str()
                .ok_or_else(|| bad("Non-Unicode destination"))?
                .to_owned();
            let identity =
                migrasoft_winfs::inspect(held.last().ok_or_else(|| bad("Missing root handle"))?)?.0;
            let manifest_hash = blake3::hash(&json(serde_json::to_vec(g))?)
                .to_hex()
                .to_string();
            let encoded = json(serde_json::to_vec(&(
                "personal-merge-v4",
                mapping,
                &origin.source_sid,
                &origin.source_profile,
                &sid,
                &root_text,
                identity.volume_serial,
                identity.file_index,
                &g.id,
                manifest_hash,
                folder,
                &items,
            )))?;
            let approval = blake3::keyed_hash(&self.key, &encoded).to_hex().to_string();
            Ok((
                MergePreview {
                    folder: folder.into(),
                    source_sid: origin.source_sid.clone(),
                    source_profile: origin.source_profile.clone(),
                    sid,
                    root: root_text,
                    approval,
                    items,
                    new_files,
                    existing_files,
                    renamed_files,
                    new_dirs,
                },
                root,
                held,
            ))
        }
        pub fn preview_personal_merge(&self, id: &str, folder: &str) -> io::Result<MergePreview> {
            self.preview_personal_merge_mapped(id, folder, None)
        }

        pub fn preview_personal_merge_mapped(
            &self,
            id: &str,
            folder: &str,
            mapping: Option<&str>,
        ) -> io::Result<MergePreview> {
            let _lock = Reader::acquire(&self.root)?;
            let generation = self.generation_locked(id)?;
            Ok(self.personal_merge_plan(&generation, folder, mapping)?.0)
        }
        /// Re-preview after interruption; deterministic alternate names and exact
        /// file-content and archived-metadata matches let a retry skip verified files. Existing files and
        /// directory metadata are never changed. No general rollback is promised.
        pub fn execute_personal_merge(
            &self,
            id: &str,
            folder: &str,
            approval: &str,
            confirmed: bool,
        ) -> io::Result<MergeReport> {
            self.execute_personal_merge_mapped(id, folder, None, approval, confirmed)
        }

        pub fn execute_personal_merge_mapped(
            &self,
            id: &str,
            folder: &str,
            mapping: Option<&str>,
            approval: &str,
            confirmed: bool,
        ) -> io::Result<MergeReport> {
            if !confirmed {
                return Err(bad("Explicit live-folder merge approval required"));
            }
            let _lock = Reader::acquire(&self.root)?;
            let g = self.generation_locked(id)?;
            let (plan, root, _held) = self.personal_merge_plan(&g, folder, mapping)?;
            if approval != plan.approval {
                return Err(bad("Destination or selection changed; preview again"));
            }
            let entries: BTreeMap<_, _> =
                g.entries.iter().map(|e| (e.path.as_slice(), e)).collect();
            capacity::check_fresh(
                &root,
                plan.items
                    .iter()
                    .filter(|i| matches!(i.action, "create_file" | "preserve_both"))
                    .map(|i| entries[i.source.as_slice()]),
            )?;
            for i in &plan.items {
                let e = entries[i.source.as_slice()];
                if !e.directory {
                    self.stream_file(e, io::sink())?;
                }
            }
            let mut report = MergeReport {
                created_files: 0,
                created_dirs: 0,
                existing_files: 0,
                completed: false,
                error: None,
            };
            let result = (|| -> io::Result<()> {
                for i in &plan.items {
                    let e = entries[i.source.as_slice()];
                    let p = at(&root, &i.destination);
                    let parent = p
                        .parent()
                        .ok_or_else(|| bad("Missing destination parent"))?;
                    let _guards = pin_dir(parent)?;
                    match i.action {
                        "existing_directory" => {
                            let _guard = pin_dir(&p)?;
                        }
                        "create_directory" => {
                            fs::create_dir(&p)?;
                            let _guard = pin_dir(&p)?;
                            report.created_dirs += 1;
                        }
                        "existing_file" => {
                            exact_file(&p, e)?;
                            report.existing_files += 1;
                        }
                        "create_file" | "preserve_both" => {
                            if stat(&p)?.is_some() {
                                return Err(bad("Destination appeared; preview again"));
                            }
                            let leaf = format!(
                                ".migrasoft-merge-{}.tmp",
                                hex::encode(crypt(crypto::random::<16>())?)
                            );
                            let stage = parent.join(&leaf);
                            // The stage remains unpublished until bytes, streams and metadata verify.
                            let mut file = OpenOptions::new()
                                .read(true)
                                .write(true)
                                .create_new(true)
                                .share_mode(1)
                                .custom_flags(0x00200000)
                                .open(&stage)?;
                            let owned = migrasoft_winfs::inspect(&file)?.0;
                            let staged = (|| -> io::Result<()> {
                                self.stream_file(e, &mut file)?;
                                file.sync_all()?;
                                drop(file);
                                timestamps::prepare_file_storage(&stage, e)?;
                                streams::restore_new(&stage, e)?;
                                selective::file_matches(&stage, e)?;
                                let mut metadata = e.clone();
                                metadata.path = vec![leaf.clone()];
                                timestamps::finish(parent, [&metadata].into_iter(), false)?;
                                exact_file(&stage, e)?;
                                let verified = migrasoft_winfs::open_content(&stage)?;
                                let ready = migrasoft_winfs::inspect(&verified)?.0;
                                if ready.volume_serial != owned.volume_serial
                                    || ready.file_index != owned.file_index
                                    || ready.links != 1
                                {
                                    return Err(bad("Stage identity changed"));
                                }
                                let modified = verified.metadata()?.modified()?;
                                drop(verified);
                                migrasoft_winfs::publish_owned_stage(&stage, &p, &ready, modified)?;
                                report.created_files += 1;
                                sync_dir(parent)?;
                                exact_file(&p, e)
                            })();
                            if let Err(err) = staged {
                                // No path-only cleanup, and never delete a published destination.
                                if let Err(cleanup) =
                                    migrasoft_winfs::discard_owned_stage(&stage, &owned)
                                    && cleanup.kind() != io::ErrorKind::NotFound
                                {
                                    return Err(io::Error::other(format!(
                                        "{err}; stage cleanup failed at {}: {cleanup}",
                                        stage.display()
                                    )));
                                }
                                return Err(err);
                            }
                        }
                        _ => return Err(bad("Unknown merge operation")),
                    }
                }
                // A final independent readback checks all planned outputs, including skips.
                for i in &plan.items {
                    let e = entries[i.source.as_slice()];
                    let p = at(&root, &i.destination);
                    let _guards = pin_dir(
                        p.parent()
                            .ok_or_else(|| bad("Missing destination parent"))?,
                    )?;
                    if e.directory {
                        let _dir = pin_dir(&p)?;
                    } else {
                        exact_file(&p, e)?;
                    }
                }
                Ok(())
            })();
            match result {
                Ok(()) => report.completed = true,
                Err(e) => report.error = Some(e.to_string()),
            };
            Ok(report)
        }
    }
}
#[cfg(not(windows))]
impl Repository {
    pub fn preview_personal_merge(&self, _id: &str, _folder: &str) -> io::Result<MergePreview> {
        Err(bad("Windows current-user profile required"))
    }
    pub fn execute_personal_merge(
        &self,
        _id: &str,
        _folder: &str,
        _approval: &str,
        _confirmed: bool,
    ) -> io::Result<MergeReport> {
        Err(bad("Windows current-user profile required"))
    }
    pub fn preview_personal_merge_mapped(
        &self,
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> io::Result<MergePreview> {
        Err(bad("Windows current-user profile required"))
    }
    pub fn execute_personal_merge_mapped(
        &self,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: &str,
        _: bool,
    ) -> io::Result<MergeReport> {
        Err(bad("Windows current-user profile required"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflict_names_are_bounded_and_deterministic() {
        let id = "a".repeat(32);
        let path = vec!["Documents".into(), "😀".repeat(127)];
        let name = conflict_name(&path[1], &id, &path).unwrap();
        assert!(valid_component(&name));
        assert!(name.encode_utf16().count() <= 255);
        assert_eq!(name, conflict_name(&path[1], &id, &path).unwrap());
    }
}
