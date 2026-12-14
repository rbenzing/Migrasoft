//! Persistent lock inode. Never unlink on release. Older create-new writers are blocked.
//! Advisory coordination only: do not use mixed versions, external editors or unverified SMB.
use super::*;
const MARKER: &[u8] = b"Migrasoft repository coordination v1\n";

fn options() -> OpenOptions {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const OPEN_REPARSE_POINT: u32 = 0x00200000;
        opts.share_mode(3).custom_flags(OPEN_REPARSE_POINT);
    }
    opts
}
fn acquire(root: &Path, exclusive: bool) -> io::Result<File> {
    check_ancestors(root)?;
    let path = root.join("writer.lock");
    let mut f = match fs::symlink_metadata(&path) {
        Ok(_) => {
            if !checked_meta(&path)?.is_file() {
                return Err(bad("invalid coordination file"));
            }
            options().open(&path)?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Only one initializer can create the file. A racing caller fails and retries.
            // If initialization is interrupted, leave the invalid marker intact and fail closed.
            let mut f = options().create_new(true).open(&path)?;
            f.write_all(MARKER)?;
            f.sync_all()?;
            sync_dir(root)?;
            f
        }
        Err(e) => return Err(e),
    };
    // Check the opened object as well as the path. The final component can
    // change between the path check and open.
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let metadata = f.metadata()?;
        if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 {
            return Err(bad("invalid coordination file handle"));
        }
    }
    if exclusive {
        fs2::FileExt::try_lock_exclusive(&f)?;
    } else {
        fs2::FileExt::try_lock_shared(&f)?;
    }
    if f.metadata()?.len() != MARKER.len() as u64 {
        return Err(bad(
            "legacy or incomplete lock marker; close all Migrasoft versions and investigate manually",
        ));
    }
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Start(0))?;
    let mut bytes = vec![0; MARKER.len()];
    f.read_exact(&mut bytes)?;
    if bytes != MARKER {
        return Err(bad(
            "unrecognized coordination marker; manual investigation required",
        ));
    }
    Ok(f)
}
pub(super) struct Reader {
    _file: File,
}
impl Reader {
    pub(super) fn acquire(root: &Path) -> io::Result<Self> {
        Ok(Self {
            _file: acquire(root, false)?,
        })
    }
}
pub(super) struct Writer {
    _file: File,
}
impl Writer {
    pub(super) fn acquire(root: &Path) -> io::Result<Self> {
        Ok(Self {
            _file: acquire(root, true)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readers_coexist_and_exclude_writer() {
        let t = tempfile::tempdir().unwrap();
        let a = Reader::acquire(t.path()).unwrap();
        let b = Reader::acquire(t.path()).unwrap();
        assert!(Writer::acquire(t.path()).is_err());
        drop(a);
        assert!(Writer::acquire(t.path()).is_err());
        drop(b);
        let w = Writer::acquire(t.path()).unwrap();
        assert!(Reader::acquire(t.path()).is_err());
        assert!(Writer::acquire(t.path()).is_err());
        drop(w);
        assert!(Reader::acquire(t.path()).is_ok());
        assert!(t.path().join("writer.lock").is_file());
    }
    #[test]
    fn legacy_lock_is_not_removed_or_rewritten() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("writer.lock");
        fs::write(&path, b"").unwrap();
        assert!(Reader::acquire(t.path()).is_err());
        assert!(Writer::acquire(t.path()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"");
    }
    #[test]
    fn invalid_marker_refused() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("writer.lock");
        fs::write(&path, vec![0; MARKER.len()]).unwrap();
        assert!(Writer::acquire(t.path()).is_err());
    }
}
