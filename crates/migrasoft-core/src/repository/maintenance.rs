//! Explicit orphan-only cleanup. Active and retired commits are never deleted.
//! Only for a trusted local repository with all older versions closed.
use super::*;
use std::collections::BTreeMap;
const MAX_CANDIDATES: usize = 10_000;
#[derive(Debug, Serialize)]
pub struct CleanupPreview {
    pub plan_id: String,
    pub objects: usize,
    pub bytes: u64,
}
#[derive(Debug, Serialize)]
pub struct CleanupReport {
    pub removed: usize,
    pub bytes: u64,
}
struct Candidate {
    size: u64,
    digest: blake3::Hash,
}
impl Repository {
    fn cleanup_plan_locked(&self) -> io::Result<(CleanupPreview, BTreeMap<String, Candidate>)> {
        let (active, retired) = self.all_commit_sets()?;
        let mut refs = BTreeSet::new();
        let mut h = blake3::Hasher::new_keyed(&self.key);
        h.update(b"Migrasoft orphan cleanup v1\0");
        h.update(&self.repo);
        let root = self
            .root
            .to_str()
            .ok_or_else(|| bad("non-Unicode repository path"))?;
        h.update(&(root.len() as u64).to_be_bytes());
        h.update(root.as_bytes());
        // Refuse incomplete or foreign commit entries, including uncommitted manifests.
        for (dir, rows, tag) in [
            (self.root.join("commits"), &active, b'A'),
            (self.root.join("retired"), &retired, b'R'),
        ] {
            h.update(&[tag]);
            h.update(&(rows.len() as u64).to_be_bytes());
            if !dir.exists() && tag == b'R' {
                continue;
            }
            let mut count = 0usize;
            for e in fs::read_dir(&dir)? {
                let e = e?;
                count += 1;
                if count > MAX_GENERATIONS {
                    return Err(bad("commit scan limit"));
                }
                let name = e.file_name();
                let n = name.to_str().ok_or_else(|| bad("non-Unicode commit"))?;
                if !valid_id(n, 32) || !checked_meta(&e.path())?.is_file() {
                    return Err(bad(
                        "incomplete or unexpected commit; investigate before cleanup",
                    ));
                }
            }
            if count != rows.len() {
                return Err(bad("commit set changed"));
            }
            for row in rows {
                let g = if tag == b'A' {
                    self.generation_locked(&row.id)?
                } else {
                    self.read_retired(&row.id)?
                };
                for e in &g.entries {
                    if !e.directory {
                        self.stream_file(e, io::sink())?;
                    }
                }
                refs.extend(Self::referenced(&g));
                if refs.len() > 1_000_000 {
                    return Err(bad("cleanup reference limit"));
                }
                h.update(row.id.as_bytes());
                h.update(blake3::hash(&bounded_read(&dir.join(&row.id), MAX_BLOB)?).as_bytes());
            }
        }
        let dir = self.root.join("objects");
        checked_meta(&dir)?;
        let mut candidates = BTreeMap::new();
        let mut bytes = 0u64;
        for (i, e) in fs::read_dir(&dir)?.enumerate() {
            if i >= 2_000_000 {
                return Err(bad("cleanup scan limit"));
            }
            let e = e?;
            let name = e.file_name();
            let id = name.to_str().ok_or_else(|| bad("non-Unicode object"))?;
            if !valid_id(id, 64) || !checked_meta(&e.path())?.is_file() {
                return Err(bad(
                    "pending or unexpected object; investigate before cleanup",
                ));
            }
            if refs.contains(id) {
                continue;
            }
            if candidates.len() >= MAX_CANDIDATES {
                return Err(bad("cleanup candidate limit"));
            }
            // Only authentic, repository-owned orphan objects may be deleted.
            let blob = bounded_read(&e.path(), MAX_BLOB)?;
            let plain = crate::compression::decode(&self.key, &self.repo, &blob)?;
            if self.chunk_id(&plain) != id {
                return Err(bad("orphan identity mismatch"));
            }
            let size = blob.len() as u64;
            bytes = bytes
                .checked_add(size)
                .ok_or_else(|| bad("cleanup bytes overflow"))?;
            candidates.insert(
                id.to_string(),
                Candidate {
                    size,
                    digest: blake3::hash(&blob),
                },
            );
        }
        h.update(&(candidates.len() as u64).to_be_bytes());
        for (id, c) in &candidates {
            h.update(id.as_bytes());
            h.update(&c.size.to_be_bytes());
            h.update(c.digest.as_bytes());
        }
        Ok((
            CleanupPreview {
                plan_id: h.finalize().to_hex().to_string(),
                objects: candidates.len(),
                bytes,
            },
            candidates,
        ))
    }
    pub fn preview_cleanup(&self) -> io::Result<CleanupPreview> {
        let _guard = Reader::acquire(&self.root)?;
        Ok(self.cleanup_plan_locked()?.0)
    }
    /// Deletion of authenticated unreachable objects only. A failed operation may have
    /// deleted a subset of the approved orphans; re-preview, never replay a stale approval.
    pub fn cleanup_orphans(&self, approval: &str, confirmed: bool) -> io::Result<CleanupReport> {
        if !confirmed {
            return Err(bad("explicit cleanup confirmation required"));
        }
        let _guard = Writer::acquire(&self.root)?;
        let (plan, candidates) = self.cleanup_plan_locked()?;
        if plan.plan_id != approval {
            return Err(bad("cleanup plan changed; preview and approve again"));
        }
        let dir = self.root.join("objects");
        let mut report = CleanupReport {
            removed: 0,
            bytes: 0,
        };
        for (id, c) in candidates {
            let path = dir.join(id);
            let blob = bounded_read(&path, MAX_BLOB)?;
            if blake3::hash(&blob) != c.digest {
                return Err(bad("orphan changed during cleanup; re-preview"));
            }
            fs::remove_file(&path)?;
            report.removed += 1;
            report.bytes += c.size;
        }
        sync_dir(&dir)?;
        Ok(report)
    }
}
