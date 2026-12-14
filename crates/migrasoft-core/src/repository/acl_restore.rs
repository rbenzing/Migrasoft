//! Experimental creation-only recovery of one regular file with a restricted
//! protected DACL. No writes to existing files, no inherited/deny ACLs, no
//! elevation or ownership changes on existing objects. Tree recovery is limited
//! to explicit protected ACLs and the same source owner/group.
use super::*;
use crate::permissions::Ace;
#[cfg(any(windows, test))]
use crate::{permissions::Descriptor, profile_map::valid_account_sid};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AclFilePreview {
    pub generation: String,
    pub source: Vec<String>,
    pub destination: String,
    pub source_owner: String,
    pub source_group: String,
    pub destination_owner: String,
    pub destination_group: String,
    pub trustees: Vec<String>,
    pub entries: Vec<Ace>,
    pub size: u64,
    pub approval: String,
}
#[derive(Debug, Serialize)]
pub struct AclFileReport {
    pub path: String,
    pub bytes: u64,
    pub permissions_verified: bool,
    pub content_verified: bool,
}

#[cfg(any(windows, test))]
fn group_for(owner: &str, group: &str, user: &str, primary: &str) -> io::Result<String> {
    // Explicitly reported mapping of the source owner's primary group, or the
    // same well-known/actual primary group. No name or arbitrary group matching.
    if group == primary || (group == owner && primary == user) {
        return Ok(primary.into());
    }
    let domain_users = |sid: &str| {
        sid.rsplit_once('-')
            .map(|(prefix, _)| format!("{prefix}-513"))
    };
    if domain_users(owner).as_deref() == Some(group)
        && domain_users(user).as_deref() == Some(primary)
    {
        return Ok(primary.into());
    }
    Err(bad(
        "Source group cannot be safely mapped to the verified token primary group",
    ))
}
#[cfg(any(windows, test))]
fn map_protected(
    d: &Descriptor,
    user: &str,
    primary: &str,
    directory: bool,
) -> io::Result<(String, Vec<Ace>)> {
    if !valid_account_sid(&d.owner)
        || !valid_account_sid(user)
        || !d.protected
        || d.entries.is_empty()
        || d.entries.len() > 3
    {
        return Err(bad(
            "Only protected, account-owned allow-only DACLs are supported",
        ));
    }
    let group = group_for(&d.owner, &d.group, user, primary)?;
    let mut entries: Vec<Ace> = Vec::new();
    for a in &d.entries {
        if a.kind != "allow"
            || (!directory && a.flags != 0)
            || (directory && !matches!(a.flags, 0 | 3))
            || !matches!(
                a.mask.as_str(),
                "0x001f01ff" | "0x00120089" | "0x001200a9" | "0x001301bf"
            )
        {
            return Err(bad("Unsupported explicit ACE rights or inheritance"));
        }
        let target = if a.trustee == d.owner {
            user
        } else if matches!(a.trustee.as_str(), "S-1-5-18" | "S-1-5-32-544") {
            a.trustee.as_str()
        } else {
            return Err(bad("Unsupported ACL trustee"));
        };
        if entries.iter().any(|s| s.trustee == target) {
            return Err(bad("Duplicate translated trustee"));
        }
        if target == user && (a.mask != "0x001f01ff" || a.flags != (if directory { 3 } else { 0 }))
        {
            return Err(bad("Destination owner must retain full control"));
        }
        entries.push(Ace {
            trustee: target.to_owned(),
            ..a.clone()
        });
    }
    if !entries.iter().any(|s| s.trustee == user) {
        return Err(bad("Destination user must retain full control"));
    }
    Ok((group, entries))
}
#[cfg(any(windows, test))]
fn matches_protected(d: &Descriptor, user: &str, group: &str, entries: &[Ace]) -> bool {
    d.protected && d.owner == user && d.group == group && d.entries.as_slice() == entries
}
#[cfg(windows)]
fn native_entries(entries: &[Ace]) -> io::Result<Vec<(String, u8, u32)>> {
    entries
        .iter()
        .map(|a| {
            Ok((
                a.trustee.clone(),
                a.flags,
                u32::from_str_radix(
                    a.mask
                        .strip_prefix("0x")
                        .ok_or_else(|| bad("Invalid mask"))?,
                    16,
                )
                .map_err(|_| bad("Invalid mask"))?,
            ))
        })
        .collect()
}
#[cfg(windows)]
fn wrapper_entries(user: &str) -> Vec<Ace> {
    [user, "S-1-5-18"]
        .iter()
        .map(|s| Ace {
            kind: "allow",
            flags: 3,
            mask: "0x001f01ff".into(),
            trustee: (*s).into(),
        })
        .collect()
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AclEntryPreview {
    pub path: Vec<String>,
    pub entries: Vec<Ace>,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AclTreePreview {
    pub generation: String,
    pub destination: String,
    pub source_owner: String,
    pub source_group: String,
    pub destination_owner: String,
    pub destination_group: String,
    pub files: usize,
    pub directories: usize,
    pub bytes: u64,
    pub administrator_files: usize,
    pub permissions: Vec<AclEntryPreview>,
    pub approval: String,
}
#[derive(Debug, Serialize)]
pub struct AclTreeReport {
    pub destination: String,
    pub files: usize,
    pub directories: usize,
    pub bytes: u64,
    pub permissions_verified: bool,
    pub content_verified: bool,
}
#[cfg(any(windows, test))]
#[derive(Debug)]
struct TreePolicy {
    owner: String,
    group: String,
    trustees: Vec<Vec<Ace>>,
    files: usize,
    dirs: usize,
    bytes: u64,
    admin_files: usize,
}
#[cfg(any(windows, test))]
fn tree_policy(g: &Generation, user: &str, primary: &str) -> io::Result<TreePolicy> {
    g.validate(&g.id)?;
    if g.entries.is_empty()
        || g.entries.len() > 1024
        || g.entries.iter().filter(|e| e.path.len() == 1).count() != 1
        || !g.entries[0].directory
    {
        return Err(bad(
            "One nonempty permission-bearing tree, at most 1024 entries, required",
        ));
    }
    let first = crate::permissions::decode_descriptor(
        g.entries[0]
            .permissions
            .as_deref()
            .ok_or_else(|| bad("Missing root permissions"))?,
    )?;
    let mut out = TreePolicy {
        owner: first.owner,
        group: first.group,
        trustees: vec![],
        files: 0,
        dirs: 0,
        bytes: 0,
        admin_files: 0,
    };
    for e in &g.entries {
        if !e.named_streams.is_empty() {
            return Err(bad(
                "Protected tree recovery does not yet support named streams",
            ));
        }
        let d = crate::permissions::decode_descriptor(
            e.permissions
                .as_deref()
                .ok_or_else(|| bad("Missing entry permissions"))?,
        )?;
        if d.owner != out.owner || d.group != out.group {
            return Err(bad(
                "Mixed source owners or groups require general identity mapping",
            ));
        }
        if e.directory {
            out.dirs += 1;
        } else {
            out.files += 1;
            out.bytes = out
                .bytes
                .checked_add(e.size)
                .ok_or_else(|| bad("Tree size overflow"))?;
        }
        let (_, trustees) = map_protected(&d, user, primary, e.directory)?;
        if !e.directory && trustees.iter().any(|s| s.trustee == "S-1-5-32-544") {
            out.admin_files += 1;
        }
        out.trustees.push(trustees);
    }
    Ok(out)
}
#[cfg(windows)]
mod native {
    use super::*;
    use std::io::{Seek, SeekFrom};
    fn absent(path: &Path) -> io::Result<()> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
            Ok(_) => Err(bad("Recovery destination already exists")),
        }
    }
    fn pin(path: &Path) -> io::Result<Vec<File>> {
        let mut p = PathBuf::new();
        let mut held = vec![];
        for c in path.components() {
            match c {
                std::path::Component::Prefix(_) => p.push(c.as_os_str()),
                std::path::Component::RootDir | std::path::Component::Normal(_) => {
                    p.push(c.as_os_str());
                    held.push(migrasoft_winfs::open_directory_guard(&p)?);
                }
                _ => return Err(bad("Unsafe directory component")),
            }
        }
        if held.is_empty() {
            return Err(bad("Missing destination parent"));
        }
        Ok(held)
    }
    fn require_ntfs(parent: &File) -> io::Result<()> {
        let volume = migrasoft_winfs::volume::directory_volume(parent)?;
        if !volume.filesystem.eq_ignore_ascii_case("NTFS") || !matches!(volume.drive_type, 2 | 3) {
            return Err(bad("Protected ACL recovery requires local NTFS"));
        }
        Ok(())
    }
    fn readback(f: &File, user: &str, group: &str, trustees: &[Ace]) -> io::Result<()> {
        let actual =
            crate::permissions::parse_descriptor(&migrasoft_winfs::security_descriptor(f)?)?;
        if !matches_protected(&actual, user, group, trustees) {
            return Err(bad(
                "Security readback differs from approved protected descriptor",
            ));
        }
        Ok(())
    }
    impl Repository {
        fn acl_tree_plan(
            &self,
            g: &Generation,
            destination: &Path,
        ) -> io::Result<(AclTreePreview, PathBuf, Vec<File>, TreePolicy)> {
            let id = crate::profile_identity::current()?;
            if !id.eligible {
                return Err(bad("Verified non-elevated current user required"));
            }
            let group = migrasoft_winfs::current_primary_group()?;
            let policy = tree_policy(g, &id.sid, &group)?;
            let input = destination
                .to_str()
                .ok_or_else(|| bad("Non-Unicode destination"))?;
            if !crate::profile_map::valid_profile_path(input)
                || !migrasoft_winfs::local_drive(input)
            {
                return Err(bad("Ordinary local destination directory required"));
            }
            let dest = selective::destination_path(destination)?;
            let parent = dest
                .parent()
                .ok_or_else(|| bad("Missing destination parent"))?;
            let profile = existing_dir(Path::new(&id.token_profile))?;
            if !within(parent, &profile) || within(&dest, &self.root) || within(&self.root, &dest) {
                return Err(bad(
                    "Choose a new directory inside the verified current profile, separate from the repository",
                ));
            }
            let held = pin(parent)?;
            absent(&dest)?;
            capacity::check_fresh(parent, g.entries.iter())?;
            timestamps::check_storage_destination(parent, g.entries.iter())?;
            let parent_guard = held.last().ok_or_else(|| bad("Missing parent guard"))?;
            require_ntfs(parent_guard)?;
            let parent_id = migrasoft_winfs::inspect(parent_guard)?.0;
            let destination = dest
                .to_str()
                .ok_or_else(|| bad("Non-Unicode destination"))?
                .to_owned();
            let encoded = json(serde_json::to_vec(&(
                "protected-acl-tree-v2",
                &g.id,
                blake3::hash(&json(serde_json::to_vec(g))?)
                    .to_hex()
                    .to_string(),
                &destination,
                parent_id.volume_serial,
                parent_id.file_index,
                &id.sid,
                &group,
                &policy.trustees,
            )))?;
            let approval = blake3::keyed_hash(&self.key, &encoded).to_hex().to_string();
            let p = AclTreePreview {
                generation: g.id.clone(),
                destination,
                source_owner: policy.owner.clone(),
                source_group: policy.group.clone(),
                destination_owner: id.sid,
                destination_group: group,
                files: policy.files,
                directories: policy.dirs,
                bytes: policy.bytes,
                administrator_files: policy.admin_files,
                permissions: g
                    .entries
                    .iter()
                    .zip(&policy.trustees)
                    .map(|(e, entries)| AclEntryPreview {
                        path: e.path.clone(),
                        entries: entries.clone(),
                    })
                    .collect(),
                approval,
            };
            Ok((p, dest, held, policy))
        }
        pub fn preview_acl_tree_restore(
            &self,
            id: &str,
            destination: &Path,
        ) -> io::Result<AclTreePreview> {
            let _lock = Reader::acquire(&self.root)?;
            let g = self.generation_locked(id)?;
            Ok(self.acl_tree_plan(&g, destination)?.0)
        }
        pub fn restore_acl_tree(
            &self,
            id: &str,
            destination: &Path,
            approval: &str,
            confirmed: bool,
        ) -> io::Result<AclTreeReport> {
            if !confirmed {
                return Err(bad("Explicit approval required"));
            }
            let _lock = Reader::acquire(&self.root)?;
            let g = self.generation_locked(id)?;
            let (p, dest, _held, policy) = self.acl_tree_plan(&g, destination)?;
            if p.approval != approval {
                return Err(bad("ACL tree recovery preview changed"));
            }
            self.verify_loaded(&g)?; // no plaintext destination until all content is authenticated
            let wrapper_trustees = wrapper_entries(&p.destination_owner);
            migrasoft_winfs::create_private_recovery_directory(
                &dest,
                &p.destination_owner,
                &p.destination_group,
            )?;
            let wrapper_guard = migrasoft_winfs::open_directory_guard(&dest)?;
            let wrapper = migrasoft_winfs::open_metadata(&dest, true)?;
            readback(
                &wrapper,
                &p.destination_owner,
                &p.destination_group,
                &wrapper_trustees,
            )?;
            let wrapper_id = migrasoft_winfs::inspect(&wrapper)?.0;
            drop(wrapper);
            if fs::read_dir(&dest)?.next().is_some() {
                return Err(bad("New recovery directory is not empty"));
            }
            let mut observed_ids = Vec::with_capacity(g.entries.len());
            let mut directory_ids = std::collections::BTreeMap::new();
            directory_ids.insert(
                Vec::<String>::new(),
                (wrapper_id.volume_serial, wrapper_id.file_index),
            );
            let mut children = std::collections::BTreeMap::<Vec<String>, BTreeSet<String>>::new();
            for (e, trustees) in g.entries.iter().zip(&policy.trustees) {
                let target = e
                    .path
                    .iter()
                    .fold(dest.clone(), |path, part| path.join(part));
                let parent = target.parent().ok_or_else(|| bad("Missing parent"))?;
                let guards = pin(parent)?;
                let parent_id = migrasoft_winfs::inspect(
                    guards.last().ok_or_else(|| bad("Missing parent guard"))?,
                )?
                .0;
                if directory_ids.get(&e.path[..e.path.len() - 1])
                    != Some(&(parent_id.volume_serial, parent_id.file_index))
                {
                    return Err(bad("Recovery parent identity changed"));
                }
                absent(&target)?;
                let f = if e.directory {
                    migrasoft_winfs::create_protected_recovery_directory(
                        &target,
                        &p.destination_owner,
                        &p.destination_group,
                        &native_entries(trustees)?,
                    )?;
                    migrasoft_winfs::open_metadata(&target, true)?
                } else {
                    migrasoft_winfs::create_protected_recovery_file(
                        &target,
                        &p.destination_owner,
                        &p.destination_group,
                        &native_entries(trustees)?,
                    )?
                };
                readback(&f, &p.destination_owner, &p.destination_group, trustees)?;
                let (identity, listed) = migrasoft_winfs::inspect(&f)?;
                if f.metadata()?.is_dir() != e.directory
                    || (!e.directory && identity.links != 1)
                    || migrasoft_winfs::has_extra_streams(&listed)
                {
                    return Err(bad("Unexpected recovery entry type, links or streams"));
                }
                if !e.directory {
                    self.stream_file(e, &f)?;
                    f.sync_all()?;
                }
                readback(&f, &p.destination_owner, &p.destination_group, trustees)?;
                observed_ids.push((identity.volume_serial, identity.file_index));
                drop(f);
                children
                    .entry(e.path[..e.path.len() - 1].to_vec())
                    .or_default()
                    .insert(e.path.last().ok_or_else(|| bad("Missing name"))?.clone());
                if e.directory {
                    children.entry(e.path.clone()).or_default();
                    directory_ids.insert(
                        e.path.clone(),
                        (identity.volume_serial, identity.file_index),
                    );
                }
            }
            // Directory timestamp writes must occur after descendants. Do not hold
            // deny-write guards on archive directories while changing metadata.
            timestamps::finish(&dest, g.entries.iter(), false)?;
            for ((e, trustees), expected_id) in
                g.entries.iter().zip(&policy.trustees).zip(observed_ids)
            {
                let target = e
                    .path
                    .iter()
                    .fold(dest.clone(), |path, part| path.join(part));
                let _pin = pin(target.parent().ok_or_else(|| bad("Missing parent"))?)?;
                let f = migrasoft_winfs::open_metadata(&target, true)?;
                let (identity, listed) = migrasoft_winfs::inspect(&f)?;
                if (identity.volume_serial, identity.file_index) != expected_id
                    || f.metadata()?.is_dir() != e.directory
                    || (!e.directory && identity.links != 1)
                    || migrasoft_winfs::has_extra_streams(&listed)
                {
                    return Err(bad("Recovery entry identity or stream set changed"));
                }
                readback(&f, &p.destination_owner, &p.destination_group, trustees)?;
                if !e.directory {
                    let mut content = migrasoft_winfs::open_content(&target)?;
                    let (cid, streams) = migrasoft_winfs::inspect(&content)?;
                    if (cid.volume_serial, cid.file_index) != expected_id
                        || cid.links != 1
                        || migrasoft_winfs::has_extra_streams(&streams)
                    {
                        return Err(bad("Recovery content identity changed"));
                    }
                    let mut h = blake3::Hasher::new();
                    let mut remaining = e.size;
                    let mut buf = [0u8; 65536];
                    while remaining > 0 {
                        let n = remaining.min(buf.len() as u64) as usize;
                        content.read_exact(&mut buf[..n])?;
                        h.update(&buf[..n]);
                        remaining -= n as u64;
                    }
                    if content.read(&mut [0])? != 0
                        || h.finalize().to_hex().as_str() != e.digest.as_str()
                    {
                        return Err(bad("Recovered content differs"));
                    }
                }
            }
            for (path, expected) in children {
                let target = path.iter().fold(dest.clone(), |path, part| path.join(part));
                let guards = pin(&target)?;
                let id = migrasoft_winfs::inspect(
                    guards
                        .last()
                        .ok_or_else(|| bad("Missing directory guard"))?,
                )?
                .0;
                if directory_ids.get(&path) != Some(&(id.volume_serial, id.file_index)) {
                    return Err(bad("Recovery directory identity changed"));
                }
                let names = fs::read_dir(&target)?
                    .take(expected.len() + 1)
                    .map(|item| {
                        item?
                            .file_name()
                            .into_string()
                            .map_err(|_| bad("Non-Unicode recovery child"))
                    })
                    .collect::<io::Result<BTreeSet<_>>>()?;
                if names != expected {
                    return Err(bad("Unexpected recovery tree contents"));
                }
            }
            let wrapper = migrasoft_winfs::open_metadata(&dest, true)?;
            let actual = migrasoft_winfs::inspect(&wrapper)?.0;
            if actual.volume_serial != wrapper_id.volume_serial
                || actual.file_index != wrapper_id.file_index
            {
                return Err(bad("Recovery root identity changed"));
            }
            readback(
                &wrapper,
                &p.destination_owner,
                &p.destination_group,
                &wrapper_trustees,
            )?;
            drop(wrapper_guard);
            Ok(AclTreeReport {
                destination: p.destination,
                files: p.files,
                directories: p.directories,
                bytes: p.bytes,
                permissions_verified: true,
                content_verified: true,
            })
        }
        fn acl_file_plan(
            &self,
            g: &Generation,
            path: &[String],
            destination: &Path,
        ) -> io::Result<(AclFilePreview, PathBuf, Vec<File>)> {
            if !crate::adapter::valid_relative(path) {
                return Err(bad("Exact archived file path required"));
            }
            let e = g
                .entries
                .iter()
                .find(|e| e.path.as_slice() == path)
                .ok_or_else(|| bad("Archived entry not found"))?;
            if e.directory || !e.named_streams.is_empty() {
                return Err(bad(
                    "Only one ordinary file without named streams is eligible",
                ));
            }
            let d = crate::permissions::decode_descriptor(
                e.permissions
                    .as_deref()
                    .ok_or_else(|| bad("No archived permissions"))?,
            )?;
            let id = crate::profile_identity::current()?;
            if !id.eligible {
                return Err(bad("Verified non-elevated current user required"));
            }
            let group = migrasoft_winfs::current_primary_group()?;
            let (group, entries) = map_protected(&d, &id.sid, &group, false)?;
            let trustees = entries.iter().map(|a| a.trustee.clone()).collect();
            let input = destination
                .to_str()
                .ok_or_else(|| bad("Non-Unicode destination"))?;
            if !crate::profile_map::valid_profile_path(input)
                || !migrasoft_winfs::local_drive(input)
            {
                return Err(bad("Ordinary local destination directory required"));
            }
            let dest = selective::destination_path(destination)?;
            let parent = dest
                .parent()
                .ok_or_else(|| bad("Missing destination parent"))?;
            let profile = existing_dir(Path::new(&id.token_profile))?;
            if !within(parent, &profile) || within(&dest, &self.root) || within(&self.root, &dest) {
                return Err(bad(
                    "Choose a new directory inside the verified current profile, separate from the repository",
                ));
            }
            let held = pin(parent)?;
            absent(&dest)?;
            capacity::check_fresh(parent, [e].into_iter())?;
            timestamps::check_storage_destination(parent, [e].into_iter())?;
            let parent_guard = held.last().ok_or_else(|| bad("Missing parent guard"))?;
            require_ntfs(parent_guard)?;
            let parent_id = migrasoft_winfs::inspect(parent_guard)?.0;
            let destination = dest
                .to_str()
                .ok_or_else(|| bad("Non-Unicode destination"))?
                .to_owned();
            let encoded = json(serde_json::to_vec(&(
                "protected-acl-file-v2",
                &g.id,
                blake3::hash(&json(serde_json::to_vec(g))?)
                    .to_hex()
                    .to_string(),
                path,
                &destination,
                parent_id.volume_serial,
                parent_id.file_index,
                &id.sid,
                &group,
                &entries,
            )))?;
            let approval = blake3::keyed_hash(&self.key, &encoded).to_hex().to_string();
            Ok((
                AclFilePreview {
                    generation: g.id.clone(),
                    source: path.to_vec(),
                    destination,
                    source_owner: d.owner,
                    source_group: d.group,
                    destination_owner: id.sid,
                    destination_group: group,
                    trustees,
                    entries,
                    size: e.size,
                    approval,
                },
                dest,
                held,
            ))
        }
        pub fn preview_acl_file_restore(
            &self,
            id: &str,
            path: &[String],
            destination: &Path,
        ) -> io::Result<AclFilePreview> {
            let _lock = Reader::acquire(&self.root)?;
            let g = self.generation_locked(id)?;
            Ok(self.acl_file_plan(&g, path, destination)?.0)
        }
        pub fn restore_acl_file(
            &self,
            id: &str,
            path: &[String],
            destination: &Path,
            approval: &str,
            confirmed: bool,
        ) -> io::Result<AclFileReport> {
            if !confirmed {
                return Err(bad("Explicit approval required"));
            }
            let _lock = Reader::acquire(&self.root)?;
            let g = self.generation_locked(id)?;
            let (p, dest, _held) = self.acl_file_plan(&g, path, destination)?;
            if p.approval != approval {
                return Err(bad("ACL recovery preview changed"));
            }
            let e = g
                .entries
                .iter()
                .find(|e| e.path.as_slice() == path)
                .ok_or_else(|| bad("Archived file missing"))?;
            self.stream_file(e, io::sink())?; // authenticate all content before destination creation
            migrasoft_winfs::create_private_recovery_directory(
                &dest,
                &p.destination_owner,
                &p.destination_group,
            )?;
            let _directory_guard = migrasoft_winfs::open_directory_guard(&dest)?;
            let directory = migrasoft_winfs::open_metadata(&dest, true)?;
            let directory_trustees = wrapper_entries(&p.destination_owner);
            readback(
                &directory,
                &p.destination_owner,
                &p.destination_group,
                &directory_trustees,
            )?;
            drop(directory);
            if fs::read_dir(&dest)?.next().is_some() {
                return Err(bad("New recovery directory is not empty"));
            }
            let target = dest.join(e.path.last().ok_or_else(|| bad("Missing filename"))?);
            let mut file = migrasoft_winfs::create_protected_recovery_file(
                &target,
                &p.destination_owner,
                &p.destination_group,
                &native_entries(&p.entries)?,
            )?;
            readback(
                &file,
                &p.destination_owner,
                &p.destination_group,
                &p.entries,
            )?;
            let (identity, streams) = migrasoft_winfs::inspect(&file)?;
            if identity.links != 1
                || migrasoft_winfs::has_extra_streams(&streams)
                || file.metadata()?.is_dir()
            {
                return Err(bad("Unsafe fresh recovery file"));
            }
            self.stream_file(e, &mut file)?;
            file.sync_all()?;
            file.seek(SeekFrom::Start(0))?;
            let mut h = blake3::Hasher::new();
            let mut buf = [0u8; 65536];
            let mut size = 0u64;
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                size += n as u64;
                if size > e.size {
                    return Err(bad("Recovered file length differs"));
                }
                h.update(&buf[..n]);
            }
            if size != e.size || h.finalize().to_hex().as_str() != e.digest.as_str() {
                return Err(bad("Recovered file digest differs"));
            }
            readback(
                &file,
                &p.destination_owner,
                &p.destination_group,
                &p.entries,
            )?;
            drop(file);
            let mut metadata = e.clone();
            metadata.path = vec![
                e.path
                    .last()
                    .ok_or_else(|| bad("Missing filename"))?
                    .clone(),
            ];
            timestamps::finish(&dest, [&metadata].into_iter(), false)?;
            let observed = migrasoft_winfs::open_metadata(&target, true)?;
            let actual = migrasoft_winfs::inspect(&observed)?.0;
            if actual.volume_serial != identity.volume_serial
                || actual.file_index != identity.file_index
                || actual.links != 1
            {
                return Err(bad("Recovered file identity changed"));
            }
            readback(
                &observed,
                &p.destination_owner,
                &p.destination_group,
                &p.entries,
            )?;
            selective::file_matches(&target, e)?;
            Ok(AclFileReport {
                path: target
                    .to_str()
                    .ok_or_else(|| bad("Non-Unicode recovered path"))?
                    .into(),
                bytes: size,
                permissions_verified: true,
                content_verified: true,
            })
        }
    }
}
#[cfg(not(windows))]
impl Repository {
    pub fn preview_acl_tree_restore(&self, _: &str, _: &Path) -> io::Result<AclTreePreview> {
        Err(bad("Windows ACL recovery required"))
    }
    pub fn restore_acl_tree(
        &self,
        _: &str,
        _: &Path,
        _: &str,
        _: bool,
    ) -> io::Result<AclTreeReport> {
        Err(bad("Windows ACL recovery required"))
    }
    pub fn preview_acl_file_restore(
        &self,
        _: &str,
        _: &[String],
        _: &Path,
    ) -> io::Result<AclFilePreview> {
        Err(bad("Windows ACL recovery required"))
    }
    pub fn restore_acl_file(
        &self,
        _: &str,
        _: &[String],
        _: &Path,
        _: &str,
        _: bool,
    ) -> io::Result<AclFileReport> {
        Err(bad("Windows ACL recovery required"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "S-1-5-21-1-2-3-1001";
    const B: &str = "S-1-5-21-4-5-6-1002";
    const G: &str = "S-1-5-21-4-5-6-513";
    fn sample() -> Descriptor {
        Descriptor {
            owner: A.into(),
            group: "S-1-5-21-1-2-3-513".into(),
            control: "0x9004".into(),
            protected: true,
            entries: vec![
                Ace {
                    kind: "allow",
                    flags: 0,
                    mask: "0x001f01ff".into(),
                    trustee: A.into(),
                },
                Ace {
                    kind: "allow",
                    flags: 0,
                    mask: "0x001f01ff".into(),
                    trustee: "S-1-5-18".into(),
                },
            ],
        }
    }
    fn descriptor_hex(directory: bool) -> String {
        fn sid(parts: &[u32]) -> Vec<u8> {
            let mut b = vec![1, parts.len() as u8, 0, 0, 0, 0, 0, 5];
            for n in parts {
                b.extend(n.to_le_bytes());
            }
            b
        }
        let owner = sid(&[21, 1, 2, 3, 1001]);
        let group = sid(&[21, 1, 2, 3, 513]);
        let mut acl = vec![2, 0, 0, 0, 2, 0, 0, 0];
        for trustee in [owner.clone(), sid(&[18])] {
            acl.extend([0, if directory { 3 } else { 0 }]);
            acl.extend(((8 + trustee.len()) as u16).to_le_bytes());
            acl.extend(0x001f01ffu32.to_le_bytes());
            acl.extend(trustee);
        }
        let size = acl.len() as u16;
        acl[2..4].copy_from_slice(&size.to_le_bytes());
        let mut b = vec![1, 0, 4, 144];
        b.extend(20u32.to_le_bytes());
        b.extend(((20 + owner.len()) as u32).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(((20 + owner.len() + group.len()) as u32).to_le_bytes());
        b.extend(owner);
        b.extend(group);
        b.extend(acl);
        hex::encode(b)
    }
    fn tree() -> Generation {
        let root = Entry {
            path: vec!["tree".into()],
            directory: true,
            size: 0,
            chunks: vec![],
            digest: String::new(),
            times: None,
            named_streams: vec![],
            permissions: Some(descriptor_hex(true)),
        };
        let mut file = root.clone();
        file.path.push("empty.txt".into());
        file.directory = false;
        file.digest = blake3::hash(b"").to_hex().to_string();
        file.permissions = Some(descriptor_hex(false));
        Generation {
            usn_index: None,
            hard_links: vec![],
            personal_origin: None,
            id: "a".repeat(32),
            timestamp: 1,
            entries: vec![root, file],
        }
    }
    #[test]
    fn tree_accepts_explicit_private_acls() {
        let g = tree();
        let p = tree_policy(&g, B, G).unwrap();
        assert_eq!((p.files, p.dirs, p.bytes), (1, 1, 0));
        assert_eq!(
            p.trustees
                .iter()
                .map(|a| a.iter().map(|x| x.trustee.as_str()).collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            vec![vec![B, "S-1-5-18"]; 2]
        );
    }
    #[test]
    fn tree_rejects_directory_file_acl_mismatch() {
        let mut g = tree();
        g.entries[0].permissions = Some(descriptor_hex(false));
        assert!(tree_policy(&g, B, G).is_err());
        let mut g = tree();
        g.entries[1].permissions = Some(descriptor_hex(true));
        assert!(tree_policy(&g, B, G).is_err());
    }
    #[test]
    fn tree_rejects_mixed_permissions_and_multiple_roots() {
        let mut g = tree();
        g.entries[1].permissions = None;
        assert!(tree_policy(&g, B, G).is_err());
        let mut g = tree();
        let mut second = g.entries[0].clone();
        second.path[0] = "other".into();
        g.entries.push(second);
        assert!(tree_policy(&g, B, G).is_err());
    }
    #[test]
    fn tree_rejects_streams_and_invalid_parent() {
        let mut g = tree();
        g.entries[1].named_streams.push(NamedStream {
            name: "Zone.Identifier".into(),
            data_hex: "ff".into(),
        });
        assert!(tree_policy(&g, B, G).is_err());
        let mut g = tree();
        g.entries[1].path[0] = "missing".into();
        assert!(tree_policy(&g, B, G).is_err());
    }
    #[test]
    fn exact_mapping() {
        let (g, t) = map_protected(&sample(), B, G, false).unwrap();
        assert_eq!(g, G);
        assert_eq!(
            t.iter().map(|a| a.trustee.as_str()).collect::<Vec<_>>(),
            vec![B, "S-1-5-18"]
        );
        let mut actual = sample();
        actual.owner = B.into();
        actual.group = G.into();
        actual.entries[0].trustee = B.into();
        assert!(matches_protected(&actual, B, G, &t));
        actual.entries.reverse();
        assert!(!matches_protected(&actual, B, G, &t));
    }
    #[test]
    fn refuses_broad_or_inherited_permissions() {
        for flag in [1, 2, 16] {
            let mut d = sample();
            d.entries[0].flags = flag;
            assert!(map_protected(&d, B, G, false).is_err());
        }
        let mut d = sample();
        d.entries[1].trustee = "S-1-1-0".into();
        assert!(map_protected(&d, B, G, false).is_err());
        d = sample();
        d.entries[0].kind = "deny";
        assert!(map_protected(&d, B, G, false).is_err());
        d = sample();
        d.entries[0].mask = "0x00120089".into();
        assert!(map_protected(&d, B, G, false).is_err());
    }
    #[test]
    fn preserves_exact_limited_rights_and_order() {
        let mut d = sample();
        d.entries[1].mask = "0x00120089".into();
        d.entries.insert(
            0,
            Ace {
                kind: "allow",
                flags: 0,
                mask: "0x001200a9".into(),
                trustee: "S-1-5-32-544".into(),
            },
        );
        let (_, mapped) = map_protected(&d, B, G, false).unwrap();
        assert_eq!(mapped[0].mask, "0x001200a9");
        assert_eq!(mapped[2].mask, "0x00120089");
        assert_eq!(mapped[1].trustee, B);
    }
    #[test]
    fn protected_directory_preserves_explicit_flags() {
        let mut d = sample();
        d.entries[0].flags = 3;
        d.entries[1].mask = "0x001301bf".into();
        assert!(map_protected(&d, B, G, true).is_ok());
        d.entries[1].flags = 3;
        assert!(map_protected(&d, B, G, true).is_ok());
        d.entries[1].flags = 16;
        assert!(map_protected(&d, B, G, true).is_err());
    }
    #[test]
    fn rejects_generic_and_unknown_rights() {
        for m in ["0x80000000", "0x01000000", "0x00000000", "0xffffffff"] {
            let mut d = sample();
            d.entries[1].mask = m.into();
            assert!(map_protected(&d, B, G, false).is_err());
        }
    }
    #[test]
    fn rejects_unverified_group_missing_owner_duplicate() {
        let mut d = sample();
        d.group = "S-1-5-21-9-8-7-513".into();
        assert!(map_protected(&d, B, G, false).is_err());
        d = sample();
        d.entries.remove(0);
        assert!(map_protected(&d, B, G, false).is_err());
        d = sample();
        d.entries.push(d.entries[0].clone());
        assert!(map_protected(&d, B, G, false).is_err());
        d = sample();
        d.protected = false;
        assert!(map_protected(&d, B, G, false).is_err());
    }
}

#[cfg(all(windows, test))]
mod windows_acceptance {
    use super::*;
    #[test]
    #[ignore = "requires a disposable non-elevated Windows local profile and NTFS"]
    fn protected_tree_roundtrip_manual() -> io::Result<()> {
        let user = crate::profile_identity::current()?;
        assert!(user.eligible);
        let group = migrasoft_winfs::current_primary_group()?;
        let t = tempfile::tempdir_in(&user.token_profile)?;
        let source = t.path().join("source");
        migrasoft_winfs::create_private_recovery_directory(&source, &user.sid, &group)?;
        let nested = source.join("nested");
        migrasoft_winfs::create_private_recovery_directory(&nested, &user.sid, &group)?;
        let trustees = vec![user.sid.clone(), "S-1-5-18".into()];
        for file in [source.join("one.txt"), nested.join("two.txt")] {
            let mut f =
                migrasoft_winfs::create_private_recovery_file(&file, &user.sid, &group, &trustees)?;
            f.write_all(b"protected tree fixture")?;
            f.sync_all()?;
        }
        let (repo, _) = Repository::create(&t.path().join("repo"), b"fixture-password", false)?;
        let g = repo.backup_with_permissions(&source, true)?;
        let id = &g.generation.id;
        let dest = t.path().join("restored");
        let p = repo.preview_acl_tree_restore(id, &dest)?;
        assert_eq!((p.files, p.directories), (2, 2));
        assert!(!dest.exists());
        assert!(
            repo.restore_acl_tree(id, &dest, &p.approval, false)
                .is_err()
        );
        assert!(!dest.exists());
        assert!(repo.restore_acl_tree(id, &dest, "stale", true).is_err());
        assert!(!dest.exists());
        let r = repo.restore_acl_tree(id, &dest, &p.approval, true)?;
        assert!(r.content_verified && r.permissions_verified);
        assert_eq!(
            fs::read(dest.join("source/nested/two.txt"))?,
            b"protected tree fixture"
        );
        assert!(repo.restore_acl_tree(id, &dest, &p.approval, true).is_err());
        assert_eq!(
            fs::read(dest.join("source/one.txt"))?,
            b"protected tree fixture"
        );
        Ok(())
    }
    #[test]
    #[ignore = "requires a disposable non-elevated Windows local profile and NTFS"]
    fn protected_file_roundtrip_manual() -> io::Result<()> {
        let user = crate::profile_identity::current()?;
        assert!(user.eligible);
        let group = migrasoft_winfs::current_primary_group()?;
        let t = tempfile::tempdir_in(&user.token_profile)?;
        let source = t.path().join("source");
        migrasoft_winfs::create_private_recovery_directory(&source, &user.sid, &group)?;
        let trustees = vec![user.sid.clone(), "S-1-5-18".to_string()];
        let file = source.join("fixture.txt");
        let entries = vec![
            (user.sid.clone(), 0, 0x001f01ff),
            ("S-1-5-18".into(), 0, 0x00120089),
        ];
        let mut f =
            migrasoft_winfs::create_protected_recovery_file(&file, &user.sid, &group, &entries)?;
        f.write_all(b"protected fixture")?;
        f.sync_all()?;
        drop(f);
        assert!(
            migrasoft_winfs::create_private_recovery_file(&file, &user.sid, &group, &trustees)
                .is_err()
        );
        assert_eq!(fs::read(&file)?, b"protected fixture");
        let (repo, _) = Repository::create(&t.path().join("repo"), b"fixture-password", false)?;
        let g = repo.backup_with_permissions(&source, true)?;
        let id = &g.generation.id;
        let path = vec!["source".into(), "fixture.txt".into()];
        let dest = t.path().join("restore");
        let preview = repo.preview_acl_file_restore(id, &path, &dest)?;
        assert_eq!(preview.trustees, trustees);
        assert_eq!(preview.entries[1].mask, "0x00120089");
        assert!(!dest.exists());
        assert!(
            repo.restore_acl_file(id, &path, &dest, &preview.approval, false)
                .is_err()
        );
        assert!(!dest.exists());
        assert!(
            repo.restore_acl_file(id, &path, &dest, "stale", true)
                .is_err()
        );
        assert!(!dest.exists());
        let result = repo.restore_acl_file(id, &path, &dest, &preview.approval, true)?;
        assert!(result.content_verified && result.permissions_verified);
        assert_eq!(fs::read(dest.join("fixture.txt"))?, b"protected fixture");
        assert!(
            repo.restore_acl_file(id, &path, &dest, &preview.approval, true)
                .is_err()
        );
        assert_eq!(fs::read(dest.join("fixture.txt"))?, b"protected fixture");
        Ok(())
    }
}
