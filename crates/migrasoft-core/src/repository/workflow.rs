//! Multi-generation, restartable recovery into an isolated review tree.
//! No live settings, installer execution, profile merge, or destructive rollback.
//! Like selective recovery, trusted quiescent local directories only.
use super::*;
const JOURNAL: &str = ".migrasoft-workflow";
const MAX_STEPS: usize = 16;
const PAGE_SIZE: usize = 200;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WorkflowItem {
    pub generation: String,
    pub folder: String,
    pub files: usize,
    pub directories: usize,
    pub bytes: u64,
    pub child_approval: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    repository: String,
    destination: String,
    items: Vec<WorkflowItem>,
}
#[derive(Debug, Serialize)]
pub struct WorkflowPreview {
    pub approval: String,
    pub destination: String,
    pub items: Vec<WorkflowItem>,
    pub total_bytes: u64,
}
#[derive(Debug, Serialize)]
pub struct WorkflowStatus {
    pub preview: WorkflowPreview,
    pub states: Vec<String>,
    pub verified: usize,
    pub pending_files: usize,
    pub abandoned: bool,
}
#[derive(Debug, Serialize)]
pub struct ArchiveEntry {
    pub path: Vec<String>,
    pub directory: bool,
    pub size: u64,
    pub named_streams: usize,
    pub permissions: bool,
}
#[derive(Debug, Serialize)]
pub struct ArchivePage {
    pub entries: Vec<ArchiveEntry>,
    pub total: usize,
    pub next_offset: Option<usize>,
}
fn absent(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}
fn as_text(p: &Path) -> io::Result<String> {
    p.to_str()
        .map(str::to_owned)
        .ok_or_else(|| bad("non-Unicode workflow path"))
}
fn lock(journal: &Path) -> io::Result<File> {
    check_ancestors(journal)?;
    if !checked_meta(journal)?.is_dir() {
        return Err(bad("invalid workflow journal"));
    }
    let p = journal.join("lock");
    if !checked_meta(&p)?.is_file() {
        return Err(bad("invalid workflow lock"));
    }
    let f = OpenOptions::new().read(true).write(true).open(p)?;
    fs2::FileExt::try_lock_exclusive(&f)?;
    Ok(f)
}
impl Repository {
    /// Bounded manifest browsing. Never returns data chunks or raw permission descriptors.
    pub fn archive_page(&self, id: &str, offset: usize) -> io::Result<ArchivePage> {
        let _guard = Reader::acquire(&self.root)?;
        let g = self.generation_locked(id)?;
        let total = g.entries.len();
        if offset > total {
            return Err(bad("archive offset outside manifest"));
        }
        let end = offset.saturating_add(PAGE_SIZE).min(total);
        let entries = g.entries[offset..end]
            .iter()
            .map(|e| ArchiveEntry {
                path: e.path.clone(),
                directory: e.directory,
                size: e.size,
                named_streams: e.named_streams.len(),
                permissions: e.permissions.is_some(),
            })
            .collect();
        Ok(ArchivePage {
            entries,
            total,
            next_offset: (end < total).then_some(end),
        })
    }
    fn workflow_plan(&self, dest: &Path, ids: &[String]) -> io::Result<Plan> {
        if ids.is_empty() || ids.len() > MAX_STEPS {
            return Err(bad("select 1–16 distinct generations"));
        }
        if within(dest, &self.root) || within(&self.root, dest) {
            return Err(bad("workflow destination and repository must be disjoint"));
        }
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        let mut bytes = 0u64;
        for id in ids {
            if !valid_id(id, 32) || !seen.insert(id) {
                return Err(bad("invalid or duplicate workflow generation"));
            }
            let g = self.generation_locked(id)?;
            let folder = format!("generation-{id}");
            let p = selective::workflow_preview(&g, &dest.join(&folder))?;
            bytes = bytes
                .checked_add(p.bytes)
                .filter(|n| *n <= MAX_BYTES)
                .ok_or_else(|| bad("workflow byte limit"))?;
            items.push(WorkflowItem {
                generation: id.clone(),
                folder,
                files: p.files,
                directories: p.directories,
                bytes: p.bytes,
                child_approval: p.plan_id,
            });
        }
        Ok(Plan {
            version: 1,
            repository: as_text(&self.root)?,
            destination: as_text(dest)?,
            items,
        })
    }
    fn workflow_view(&self, p: &Plan) -> io::Result<WorkflowPreview> {
        let data = json(serde_json::to_vec(p))?;
        let mut h = blake3::Hasher::new_keyed(&self.key);
        h.update(b"Migrasoft workflow approval v1\0");
        h.update(&self.repo);
        h.update(&data);
        Ok(WorkflowPreview {
            approval: h.finalize().to_hex().to_string(),
            destination: p.destination.clone(),
            items: p.items.clone(),
            total_bytes: p.items.iter().map(|i| i.bytes).sum(),
        })
    }
    pub fn preview_workflow(
        &self,
        destination: &Path,
        ids: &[String],
    ) -> io::Result<WorkflowPreview> {
        let _guard = Reader::acquire(&self.root)?;
        let dest = selective::destination_path(destination)?;
        if !absent(&dest)? {
            return Err(bad("new workflow destination must not exist"));
        }
        self.workflow_view(&self.workflow_plan(&dest, ids)?)
    }
    /// Verify all source generations before creating any output directory.
    pub fn start_workflow(
        &self,
        destination: &Path,
        ids: &[String],
        approval: &str,
    ) -> io::Result<WorkflowStatus> {
        let _guard = Reader::acquire(&self.root)?;
        let dest = selective::destination_path(destination)?;
        let p = self.workflow_plan(&dest, ids)?;
        let preview = self.workflow_view(&p)?;
        if preview.approval != approval {
            return Err(bad("workflow plan changed or not approved"));
        }
        for id in ids {
            self.verify_locked(id)?;
        }
        let data = crypt(crypto::seal(
            &self.key,
            &self.repo,
            &json(serde_json::to_vec(&p))?,
        ))?;
        fs::create_dir(&dest)?;
        let journal = dest.join(JOURNAL);
        fs::create_dir(&journal)?;
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(journal.join("lock"))?;
        fs2::FileExt::try_lock_exclusive(&f)?;
        f.sync_all()?;
        publish(&journal, "plan", &data)?;
        sync_dir(&dest)?;
        sync_dir(
            dest.parent()
                .ok_or_else(|| bad("missing workflow parent"))?,
        )?;
        Ok(WorkflowStatus {
            states: vec!["pending".into(); p.items.len()],
            preview,
            verified: 0,
            pending_files: 0,
            abandoned: false,
        })
    }
    fn load_workflow(&self, dest: &Path) -> io::Result<Plan> {
        let data = crypt(crypto::open(
            &self.key,
            &self.repo,
            &bounded_read(&dest.join(JOURNAL).join("plan"), MAX_BLOB)?,
        ))?;
        let p: Plan = json(serde_json::from_slice(&data))?;
        if p.version != 1
            || p.repository != as_text(&self.root)?
            || p.destination != as_text(dest)?
            || p.items.is_empty()
            || p.items.len() > MAX_STEPS
        {
            return Err(bad("workflow journal identity mismatch"));
        }
        let ids: Vec<_> = p.items.iter().map(|i| i.generation.clone()).collect();
        if p != self.workflow_plan(dest, &ids)? {
            return Err(bad("workflow source manifest changed"));
        }
        Ok(p)
    }
    fn workflow_status_locked(&self, dest: &Path, p: &Plan) -> io::Result<WorkflowStatus> {
        let preview = self.workflow_view(p)?;
        let journal = dest.join(JOURNAL);
        let marker = journal.join("abandoned");
        let abandoned = if absent(&marker)? {
            false
        } else {
            let data = crypt(crypto::open(
                &self.key,
                &self.repo,
                &bounded_read(&marker, MAX_BLOB)?,
            ))?;
            if &data[..] != format!("abandoned:{}", preview.approval).as_bytes() {
                return Err(bad("invalid abandonment record"));
            }
            true
        };
        for entry in fs::read_dir(dest)? {
            let entry = entry?;
            let n = entry.file_name();
            let n = n
                .to_str()
                .ok_or_else(|| bad("non-Unicode workflow entry"))?;
            if n != JOURNAL && !p.items.iter().any(|i| i.folder == n) {
                return Err(bad(
                    "unexpected workflow destination content; left untouched",
                ));
            }
            if !checked_meta(&entry.path())?.is_dir() {
                return Err(bad("unexpected workflow entry type"));
            }
        }
        let mut states = Vec::new();
        let mut verified = 0;
        let mut pending_files = 0;
        for item in &p.items {
            let child = dest.join(&item.folder);
            let receipt = journal.join(format!("done-{}", item.generation));
            let committed = if absent(&receipt)? {
                false
            } else {
                let data = crypt(crypto::open(
                    &self.key,
                    &self.repo,
                    &bounded_read(&receipt, MAX_BLOB)?,
                ))?;
                if &data[..] != format!("done:{}:{}", preview.approval, item.generation).as_bytes()
                {
                    return Err(bad("invalid workflow step receipt"));
                }
                true
            };
            if absent(&child)? {
                if committed {
                    return Err(bad("committed workflow output missing"));
                }
                states.push("pending".into());
                continue;
            }
            let g = self.generation_locked(&item.generation)?;
            let (complete, pending) =
                self.inspect_workflow_child(&g, &child, &item.child_approval)?;
            pending_files += pending;
            if complete && committed {
                states.push("verified".into());
                verified += 1;
            } else if complete {
                states.push("ready_to_commit".into());
            } else if committed {
                return Err(bad("committed child receipt missing"));
            } else {
                states.push("interrupted".into());
            }
        }
        Ok(WorkflowStatus {
            preview,
            states,
            verified,
            pending_files,
            abandoned,
        })
    }

    pub fn inspect_workflow(&self, destination: &Path) -> io::Result<WorkflowStatus> {
        let _guard = Reader::acquire(&self.root)?;
        let dest = existing_dir(destination)?;
        let _job = lock(&dest.join(JOURNAL))?;
        let p = self.load_workflow(&dest)?;
        self.workflow_status_locked(&dest, &p)
    }
    /// Execute at most one generation. Completed generations are only verified;
    /// pause by not calling again. Source and destination are rechecked each time.
    pub fn step_workflow(&self, destination: &Path, approval: &str) -> io::Result<WorkflowStatus> {
        let _guard = Reader::acquire(&self.root)?;
        let dest = existing_dir(destination)?;
        let _job = lock(&dest.join(JOURNAL))?;
        let p = self.load_workflow(&dest)?;
        let status = self.workflow_status_locked(&dest, &p)?;
        if status.preview.approval != approval || status.abandoned {
            return Err(bad("workflow not approved or abandoned"));
        }
        if let Some(index) = status.states.iter().position(|s| s != "verified") {
            let item = &p.items[index];
            let child = dest.join(&item.folder);
            if status.states[index] != "ready_to_commit" {
                self.restore_selected_locked(
                    &item.generation,
                    &child,
                    &[],
                    &item.child_approval,
                    status.states[index] == "interrupted",
                )?;
            }
            let g = self.generation_locked(&item.generation)?;
            if !self
                .inspect_workflow_child(&g, &child, &item.child_approval)?
                .0
            {
                return Err(bad("child not verified"));
            }
            let data = crypt(crypto::seal(
                &self.key,
                &self.repo,
                format!("done:{approval}:{}", item.generation).as_bytes(),
            ))?;
            publish(
                &dest.join(JOURNAL),
                &format!("done-{}", item.generation),
                &data,
            )?;
        }
        self.workflow_status_locked(&dest, &p)
    }
    /// Terminal, non-destructive stop; never remove restored or staged files.
    pub fn abandon_workflow(
        &self,
        destination: &Path,
        approval: &str,
    ) -> io::Result<WorkflowStatus> {
        let _guard = Reader::acquire(&self.root)?;
        let dest = existing_dir(destination)?;
        let journal = dest.join(JOURNAL);
        let _job = lock(&journal)?;
        let p = self.load_workflow(&dest)?;
        let status = self.workflow_status_locked(&dest, &p)?;
        if status.preview.approval != approval {
            return Err(bad("workflow abandonment not approved"));
        }
        if !status.abandoned {
            let data = crypt(crypto::seal(
                &self.key,
                &self.repo,
                format!("abandoned:{approval}").as_bytes(),
            ))?;
            publish(&journal, "abandoned", &data)?;
        }
        self.workflow_status_locked(&dest, &p)
    }
}
