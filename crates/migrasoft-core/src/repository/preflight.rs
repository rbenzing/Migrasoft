//! Bounded, read-only ordinary backup compatibility scan. No snapshot or promise
//! of future capture success; the real backup must independently validate again.
use super::*;

const MAX_ISSUES: usize = 100;
#[derive(Debug, Serialize)]
pub struct Issue {
    pub path: Vec<String>,
    pub reason: String,
}
#[derive(Debug, Serialize)]
pub struct PreflightReport {
    pub files: usize,
    pub directories: usize,
    pub entries_examined: usize,
    pub logical_bytes: String,
    pub chunk_references: u64,
    pub issues: Vec<Issue>,
    pub issue_count: usize,
    pub complete: bool,
    pub candidate: bool,
    pub hard_link_groups: usize,
}
struct Scan {
    report: PreflightReport,
    bytes: u64,
    seen: HashSet<Vec<String>>,
    links: hard_links::Census<Vec<String>>,
}
impl Scan {
    fn issue(&mut self, path: &[String], reason: impl Into<String>) {
        self.report.issue_count += 1;
        if self.report.issues.len() < MAX_ISSUES {
            self.report.issues.push(Issue {
                path: path.to_vec(),
                reason: reason.into(),
            });
        }
    }
    fn inspect(&mut self, path: &Path, relative: &mut Vec<String>) {
        if self.report.entries_examined >= MAX_ENTRIES {
            self.report.complete = false;
            return;
        }
        self.report.entries_examined += 1;
        let m = match capture_meta(path) {
            Ok(m) => m,
            Err(e) => {
                self.issue(relative, e.to_string());
                self.report.complete = false;
                return;
            }
        };
        if m.is_dir() {
            self.report.directories += 1;
        } else if m.is_file() {
            self.report.files += 1;
            self.bytes = match self.bytes.checked_add(m.len()) {
                Some(n) => n,
                None => {
                    self.issue(relative, "logical size overflow");
                    self.report.complete = false;
                    return;
                }
            };
            self.report.chunk_references = self
                .report
                .chunk_references
                .saturating_add(m.len().div_ceil(crypto::MAX_OBJECT as u64));
        } else {
            self.issue(relative, "unsupported filesystem entry");
            return;
        }
        #[cfg(windows)]
        {
            let observation = (|| -> io::Result<u64> {
                let f = migrasoft_winfs::open_metadata(path, false)?;
                let (identity, listing) = migrasoft_winfs::inspect(&f)?;
                check_capture_attributes(identity.attributes)?;
                if f.metadata()?.is_dir() != m.is_dir() || f.metadata()?.len() != m.len() {
                    return Err(bad("entry changed during scan"));
                }
                if m.is_dir() {
                    if migrasoft_winfs::has_extra_streams(&listing) {
                        return Err(bad("directory has unsupported named streams"));
                    }
                    Ok(0)
                } else {
                    let names = streams::check_listing(&listing)?;
                    streams::check_layouts(path, &names)?;
                    self.links
                        .record(hard_links::identity(&f)?, relative.clone())?;
                    if identity.attributes & 0x200 != 0 {
                        let content = migrasoft_winfs::open_content(path)?;
                        if migrasoft_winfs::inspect(&content)?.0 != identity {
                            return Err(bad("sparse file identity changed"));
                        }
                        let ranges = migrasoft_winfs::sparse_ranges(&content)?;
                        sparse::validate(&ranges, m.len())?;
                    }
                    Ok(names.iter().map(|(_, size)| *size).sum())
                }
            })();
            match observation {
                Ok(n) => self.bytes = self.bytes.saturating_add(n),
                Err(e) => {
                    self.issue(relative, e.to_string());
                    self.report.complete = false;
                    if m.is_dir() {
                        return;
                    }
                }
            }
        }
        #[cfg(unix)]
        if m.is_file() {
            let observation = hard_links::identity_unix(&m)
                .and_then(|id| self.links.record(id, relative.clone()));
            if let Err(error) = observation {
                self.issue(relative, error.to_string());
                self.report.complete = false;
            }
        }
        if !m.is_dir() {
            return;
        }
        let entries = match fs::read_dir(path) {
            Ok(e) => e,
            Err(e) => {
                self.issue(relative, e.to_string());
                self.report.complete = false;
                return;
            }
        };
        for child in entries {
            if self.report.entries_examined >= MAX_ENTRIES {
                self.report.complete = false;
                return;
            }
            if relative.len() >= MAX_DEPTH {
                self.issue(relative, "maximum capture depth exceeded");
                self.report.complete = false;
                return;
            }
            let child = match child {
                Ok(c) => c,
                Err(e) => {
                    self.report.entries_examined += 1;
                    self.issue(relative, e.to_string());
                    self.report.complete = false;
                    continue;
                }
            };
            let name = match child.file_name().into_string() {
                Ok(n) if valid_component(&n) => n,
                _ => {
                    self.report.entries_examined += 1;
                    self.issue(relative, "unsupported child filename");
                    self.report.complete = false;
                    continue;
                }
            };
            relative.push(name);
            let folded = relative.iter().map(|s| s.to_uppercase()).collect();
            if !self.seen.insert(folded) {
                self.report.entries_examined += 1;
                self.issue(relative, "case-colliding path");
                self.report.complete = false;
            } else {
                self.inspect(&child.path(), relative);
            }
            relative.pop();
        }
        match capture_meta(path) {
            Ok(after)
                if after.is_dir()
                    && m.modified().is_ok()
                    && m.modified().ok() == after.modified().ok() => {}
            _ => {
                self.issue(relative, "directory changed during scan");
                self.report.complete = false;
            }
        }
    }
}
/// Does not open repository, file content, cloud placeholders or unsupported links.
/// Paths and reasons are returned to local UI only; nothing is persisted.
pub fn inspect_source(source: &Path) -> io::Result<PreflightReport> {
    let root = existing_dir(source)?;
    let mut scan = Scan {
        report: PreflightReport {
            files: 0,
            directories: 0,
            entries_examined: 0,
            logical_bytes: String::new(),
            chunk_references: 0,
            issues: vec![],
            issue_count: 0,
            complete: true,
            candidate: false,
            hard_link_groups: 0,
        },
        bytes: 0,
        seen: HashSet::new(),
        links: hard_links::Census::default(),
    };
    scan.inspect(&root, &mut vec![]);
    for (expected, paths) in std::mem::take(&mut scan.links).groups() {
        if paths.len() as u64 == expected {
            scan.report.hard_link_groups += 1;
        } else {
            scan.issue(
                &paths[0],
                "Hard-link group crosses the selected backup root",
            );
        }
    }
    if scan.bytes > MAX_BYTES {
        scan.issue(&[], "logical size exceeds backup limit");
    }
    if scan.report.chunk_references > MAX_CHUNK_REFS {
        scan.issue(&[], "chunk-reference count exceeds backup limit");
    }
    scan.report.logical_bytes = scan.bytes.to_string();
    scan.report.candidate = scan.report.complete && scan.report.issue_count == 0;
    Ok(scan.report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_tree_and_no_writes() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("dir")).unwrap();
        fs::write(root.join("dir/file.txt"), b"abc").unwrap();
        let r = inspect_source(&root).unwrap();
        assert!(r.candidate);
        assert_eq!(
            (
                r.files,
                r.directories,
                r.entries_examined,
                r.chunk_references
            ),
            (1, 2, 3, 1)
        );
        assert_eq!(r.logical_bytes, "3");
        assert_eq!(fs::read(root.join("dir/file.txt")).unwrap(), b"abc");
    }
    #[cfg(unix)]
    #[test]
    fn symlink_and_case_collision_rejected() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("a"), b"a").unwrap();
        fs::write(d.path().join("A"), b"b").unwrap();
        std::os::unix::fs::symlink("a", d.path().join("link")).unwrap();
        let r = inspect_source(d.path()).unwrap();
        assert!(!r.candidate);
        assert!(r.issue_count >= 2);
    }
    #[test]
    fn scan_accepts_internal_links_and_refuses_external_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("a"), b"fixture").unwrap();
        fs::hard_link(root.join("a"), root.join("b")).unwrap();
        let internal = inspect_source(&root).unwrap();
        assert!(internal.candidate);
        assert_eq!(internal.hard_link_groups, 1);
        fs::hard_link(root.join("a"), temp.path().join("outside")).unwrap();
        let external = inspect_source(&root).unwrap();
        assert!(!external.candidate);
        assert_eq!(external.hard_link_groups, 0);
        let (repo, _) =
            Repository::create(&temp.path().join("repo"), b"fixture-password", false).unwrap();
        assert!(repo.backup(&root).is_err());
        assert!(repo.list().unwrap().is_empty());
    }
    #[test]
    fn bounded_issue_output() {
        let mut scan = Scan {
            report: PreflightReport {
                files: 0,
                directories: 0,
                entries_examined: 0,
                logical_bytes: String::new(),
                chunk_references: 0,
                issues: vec![],
                issue_count: 0,
                complete: true,
                candidate: false,
                hard_link_groups: 0,
            },
            bytes: 0,
            seen: HashSet::new(),
            links: hard_links::Census::default(),
        };
        for _ in 0..120 {
            scan.issue(&[], "fixture");
        }
        assert_eq!(scan.report.issue_count, 120);
        assert_eq!(scan.report.issues.len(), 100);
    }
}
