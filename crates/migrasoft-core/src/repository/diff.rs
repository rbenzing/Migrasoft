//! Compare authenticated manifest inventories. This is not a file-content audit
//! or a USN change feed; no backup objects are skipped or modified.
use super::*;
use std::collections::BTreeMap;
const MAX_PAGE: usize = 200;
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Change {
    pub path: Vec<String>,
    pub kind: &'static str,
}
#[derive(Debug, Serialize)]
pub struct Difference {
    pub added: usize,
    pub removed: usize,
    pub content_changed: usize,
    pub metadata_changed: usize,
    pub type_changed: usize,
    pub unchanged: usize,
    pub total_changes: usize,
    pub offset: usize,
    pub next_offset: Option<usize>,
    pub changes: Vec<Change>,
}
fn compare(
    old: &Generation,
    new: &Generation,
    offset: usize,
    limit: usize,
) -> io::Result<Difference> {
    if !(1..=MAX_PAGE).contains(&limit) || offset > MAX_ENTRIES * 2 {
        return Err(bad("invalid comparison page"));
    }
    let a: BTreeMap<&[String], &Entry> =
        old.entries.iter().map(|e| (e.path.as_slice(), e)).collect();
    let b: BTreeMap<&[String], &Entry> =
        new.entries.iter().map(|e| (e.path.as_slice(), e)).collect();
    let old_links = hard_links::signatures(old)?;
    let new_links = hard_links::signatures(new)?;
    let keys: BTreeSet<_> = a.keys().chain(b.keys()).copied().collect();
    let mut out = Difference {
        added: 0,
        removed: 0,
        content_changed: 0,
        metadata_changed: 0,
        type_changed: 0,
        unchanged: 0,
        total_changes: 0,
        offset,
        next_offset: None,
        changes: vec![],
    };
    for path in keys {
        let kind = match (a.get(path), b.get(path)) {
            (None, Some(_)) => {
                out.added += 1;
                "added"
            }
            (Some(_), None) => {
                out.removed += 1;
                "removed"
            }
            (Some(x), Some(y)) if x.directory != y.directory => {
                out.type_changed += 1;
                "type_changed"
            }
            (Some(x), Some(y))
                if x.digest != y.digest
                    || x.size != y.size
                    || x.named_streams != y.named_streams =>
            {
                out.content_changed += 1;
                "content_changed"
            }
            (Some(x), Some(y))
                if x.times != y.times
                    || x.permissions != y.permissions
                    || old_links.get(path) != new_links.get(path) =>
            {
                out.metadata_changed += 1;
                "metadata_changed"
            }
            (Some(_), Some(_)) => {
                out.unchanged += 1;
                continue;
            }
            (None, None) => return Err(bad("internal comparison inconsistency")),
        };
        if out.total_changes >= offset && out.changes.len() < limit {
            out.changes.push(Change {
                path: path.to_vec(),
                kind,
            });
        }
        out.total_changes += 1;
    }
    if offset > out.total_changes {
        return Err(bad("comparison offset exceeds changes"));
    }
    let end = offset + out.changes.len();
    if end < out.total_changes {
        out.next_offset = Some(end);
    }
    Ok(out)
}
impl Repository {
    /// Both active manifests are authenticated under one shared repository guard.
    /// Changes are classified by exact path; renames appear as remove/add.
    pub fn compare_generations(
        &self,
        old: &str,
        new: &str,
        offset: usize,
        limit: usize,
    ) -> io::Result<Difference> {
        let _guard = Reader::acquire(&self.root)?;
        let a = self.generation_locked(old)?;
        let b = self.generation_locked(new)?;
        compare(&a, &b, offset, limit)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_authenticated_backups() {
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("a"), b"old").unwrap();
        fs::write(source.join("b"), b"gone").unwrap();
        let (r, _) =
            Repository::create(&d.path().join("repo"), b"fixture-password", false).unwrap();
        let a = r.backup(&source).unwrap();
        fs::write(source.join("a"), b"new").unwrap();
        fs::remove_file(source.join("b")).unwrap();
        fs::write(source.join("c"), b"added").unwrap();
        let b = r.backup(&source).unwrap();
        let diff = r
            .compare_generations(&a.generation.id, &b.generation.id, 0, 2)
            .unwrap();
        assert_eq!(
            (
                diff.added,
                diff.removed,
                diff.content_changed,
                diff.total_changes,
                diff.next_offset
            ),
            (1, 1, 1, 3, Some(2))
        );
        let last = r
            .compare_generations(&a.generation.id, &b.generation.id, 2, 2)
            .unwrap();
        assert_eq!(last.changes.len(), 1);
        assert_eq!(last.changes[0].path, vec!["c"]);
        assert_eq!(last.next_offset, None);
        assert!(
            r.compare_generations(&a.generation.id, &b.generation.id, 4, 2)
                .is_err()
        );
        assert!(
            r.compare_generations(&a.generation.id, &b.generation.id, 0, 0)
                .is_err()
        );
    }
}
