//! Experimental offline Docker image export through the local Windows Engine pipe.
//! Only trusted installations, daemons, images and quiescent private staging paths.
use serde::Serialize;
use std::io;
#[derive(Debug, Serialize)]
pub struct ExportReport {
    pub path: String,
    pub image_id: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Debug, Serialize)]
pub struct LoadReport {
    pub image_id: String,
    pub normalized_archive: String,
    pub normalized_sha256: String,
    pub review: crate::docker_archive::Review,
    pub registered: bool,
}
fn valid_id(id: &str) -> bool {
    id.strip_prefix("sha256:")
        .is_some_and(crate::install_plan::valid_sha)
}
#[cfg(windows)]
mod windows {
    use super::*;
    use crate::{
        adapter::valid_component,
        developer::MAX_TOTAL,
        repository::{check_ancestors, checked_meta, existing_dir},
    };
    use sha2::{Digest, Sha256};
    use std::os::windows::process::CommandExt;
    use std::{
        fs::{self, File, OpenOptions},
        io::{Read, Seek, SeekFrom, Write},
        path::Path,
        process::{Command, Stdio},
        sync::mpsc,
        time::{Duration, Instant},
    };
    const TIMEOUT: Duration = Duration::from_secs(1800);
    const HOST: &str = "npipe:////./pipe/docker_engine";
    fn bad(s: &str) -> io::Error {
        io::Error::other(s)
    }
    fn ordinary(p: &Path) -> io::Result<()> {
        if !p.to_str().is_some_and(migrasoft_winfs::local_drive)||!p.is_absolute()||p.components().any(|c| matches!(c,std::path::Component::ParentDir|std::path::Component::CurDir)||matches!(c,std::path::Component::Normal(n) if !n.to_str().is_some_and(valid_component))) {return Err(bad("Ordinary absolute local path required"));}
        Ok(())
    }
    fn command(exe: &Path, dir: &Path, config: &Path) -> Command {
        let mut c = Command::new(exe);
        c.current_dir(dir)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .creation_flags(0x08000000);
        for (k, _) in std::env::vars_os() {
            let n = k.to_string_lossy().to_ascii_uppercase();
            if n.starts_with("DOCKER_")
                || n.starts_with("BUILDKIT_")
                || n.starts_with("COMPOSE_")
                || ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"].contains(&n.as_str())
            {
                c.env_remove(k);
            }
        }
        c.arg("--config").arg(config).args(["--host", HOST]);
        c
    }
    // The reader enforces a byte limit while the child runs. No shell or captured stderr.
    fn run<T: Send + 'static>(
        mut c: Command,
        read: impl FnOnce(std::process::ChildStdout) -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let mut child = c.spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| bad("Missing Docker stdout"))?;
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let _ = tx.send(read(stdout));
        });
        let start = Instant::now();
        let mut data = None;
        let mut exited = false;
        let result = loop {
            if data.is_none() {
                match rx.try_recv() {
                    Ok(Ok(x)) => data = Some(x),
                    Ok(Err(e)) => break Err(e),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        break Err(bad("Docker output reader failed"));
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            if !exited {
                match child.try_wait() {
                    Ok(Some(s)) if s.success() => exited = true,
                    Ok(Some(_)) => {
                        break Err(bad(
                            "Docker operation failed; inspect retained staging data",
                        ));
                    }
                    Ok(None) => {}
                    Err(e) => break Err(e),
                }
            }
            if exited && data.is_some() {
                break Ok(data.take().unwrap());
            }
            if start.elapsed() >= TIMEOUT {
                break Err(bad(
                    "Docker operation timed out; inspect retained staging data",
                ));
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        if result.is_err() && !exited {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    }
    fn inspect(exe: &Path, dir: &Path, config: &Path, id: &str) -> io::Result<()> {
        let mut c = command(exe, dir, config);
        c.args(["image", "inspect", "--format", "{{.Id}}", id]);
        let b = run(c, |out| {
            let mut b = Vec::new();
            out.take(257).read_to_end(&mut b)?;
            if b.len() > 256 {
                return Err(bad("Docker inspection output exceeds limit"));
            }
            Ok(b)
        })?;
        let observed = std::str::from_utf8(&b)
            .map_err(|_| bad("Invalid Docker inspection output"))?
            .trim();
        if observed != id {
            return Err(bad("Docker image identity differs"));
        }
        Ok(())
    }
    fn stream(mut r: impl Read, mut f: File) -> io::Result<(u64, String)> {
        let mut h = Sha256::new();
        let mut n = 0u64;
        let mut buf = [0u8; 65536];
        let mut prefix = Vec::with_capacity(512);
        loop {
            let k = r.read(&mut buf)?;
            if k == 0 {
                break;
            }
            n = n
                .checked_add(k as u64)
                .filter(|n| *n <= MAX_TOTAL)
                .ok_or_else(|| bad("Docker archive exceeds 16 GiB limit"))?;
            if prefix.len() < 512 {
                let count = (512 - prefix.len()).min(k);
                prefix.extend_from_slice(&buf[..count]);
            }
            f.write_all(&buf[..k])?;
            h.update(&buf[..k]);
        }
        if n < 1024 || !n.is_multiple_of(512) || !tar_header(&prefix) {
            return Err(bad(
                "Docker output is not a supported uncompressed TAR stream",
            ));
        }
        f.sync_all()?;
        Ok((n, hex::encode(h.finalize())))
    }
    fn verify(p: &Path, expected: &(u64, String)) -> io::Result<()> {
        check_ancestors(p)?;
        let mut f = migrasoft_winfs::open_content(p)?;
        let (id, streams) = migrasoft_winfs::inspect(&f)?;
        if id.links != 1
            || migrasoft_winfs::has_extra_streams(&streams)
            || f.metadata()?.len() != expected.0
        {
            return Err(bad("Docker archive identity or length differs"));
        }
        f.seek(SeekFrom::Start(0))?;
        let mut h = Sha256::new();
        let mut left = expected.0;
        let mut b = [0u8; 65536];
        while left > 0 {
            let n = left.min(b.len() as u64) as usize;
            f.read_exact(&mut b[..n])?;
            h.update(&b[..n]);
            left -= n as u64;
        }
        if f.read(&mut [0])? != 0 || hex::encode(h.finalize()) != expected.1 {
            return Err(bad("Docker archive digest differs"));
        }
        Ok(())
    }
    struct HashedOutput {
        file: File,
        hash: Sha256,
        bytes: u64,
    }
    impl Write for HashedOutput {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            let n = self.file.write(b)?;
            self.hash.update(&b[..n]);
            self.bytes += n as u64;
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }
    // Compare the complete listed image/tag view before and after loading. A
    // concurrent daemon user can invalidate this check; require a quiescent daemon.
    fn image_list(
        exe: &Path,
        dir: &Path,
        config: &Path,
    ) -> io::Result<std::collections::BTreeSet<(String, String, String)>> {
        let mut c = command(exe, dir, config);
        c.args([
            "image",
            "ls",
            "--all",
            "--no-trunc",
            "--format",
            "{{.ID}}\t{{.Repository}}\t{{.Tag}}",
        ]);
        let bytes = run(c, |out| {
            let mut b = Vec::new();
            out.take(4 * 1024 * 1024 + 1).read_to_end(&mut b)?;
            if b.len() > 4 * 1024 * 1024 {
                return Err(bad("Docker inventory exceeds limit"));
            }
            Ok(b)
        })?;
        let text = std::str::from_utf8(&bytes).map_err(|_| bad("Invalid image list"))?;
        let mut set = std::collections::BTreeSet::new();
        for line in text.lines() {
            let f: Vec<_> = line.split('\t').collect();
            if f.len() != 3
                || !valid_id(f[0])
                || f[1].is_empty()
                || f[2].is_empty()
                || f[1..].iter().any(|x| x.chars().any(char::is_control))
            {
                return Err(bad("Unexpected Docker inventory row"));
            }
            set.insert((f[0].into(), f[1].into(), f[2].into()));
        }
        Ok(set)
    }
    pub(super) fn load(
        exe: &Path,
        source: &Path,
        id: &str,
        sha: &str,
        directory: &Path,
        approved: bool,
    ) -> io::Result<LoadReport> {
        if !approved || !valid_id(id) || !crate::install_plan::valid_sha(sha) {
            return Err(bad(
                "Explicit approval, image ID and archive digest required",
            ));
        }
        if migrasoft_winfs::inspect_current_token()?.elevated {
            return Err(bad("Reopen without administrator elevation"));
        }
        ordinary(exe)?;
        ordinary(source)?;
        ordinary(directory)?;
        check_ancestors(exe)?;
        check_ancestors(source)?;
        if !checked_meta(exe)?.is_file()
            || !exe
                .file_name()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("docker.exe"))
        {
            return Err(bad("Select trusted installed docker.exe"));
        }
        let _exe = migrasoft_winfs::open_content(exe)?;
        if !checked_meta(source)?.is_file() {
            return Err(bad("Select a regular archive"));
        }
        let mut input = migrasoft_winfs::open_content(source)?;
        let (source_id, streams) = migrasoft_winfs::inspect(&input)?;
        if source_id.links != 1 || migrasoft_winfs::has_extra_streams(&streams) {
            return Err(bad("Unsupported archive file identity"));
        }
        let parent = existing_dir(
            directory
                .parent()
                .ok_or_else(|| bad("Destination parent required"))?,
        )?;
        let dir = parent.join(
            directory
                .file_name()
                .ok_or_else(|| bad("Destination name required"))?,
        );
        fs::create_dir(&dir)?;
        check_ancestors(&dir)?;
        let config = dir.join("isolated-config");
        fs::create_dir(&config)?;
        let normalized = dir.join("untagged.tar");
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&normalized)?;
        let mut output = HashedOutput {
            file,
            hash: Sha256::new(),
            bytes: 0,
        };
        let review = crate::docker_archive::normalize(&mut input, &mut output, sha, id)?;
        output.file.sync_all()?;
        let staged_bytes = output.bytes;
        let staged_sha = hex::encode(output.hash.finalize());
        drop(output.file);
        if migrasoft_winfs::inspect(&input)?.0 != source_id {
            return Err(bad("Source archive identity changed"));
        }
        check_ancestors(&normalized)?;
        let mut guard = migrasoft_winfs::open_content(&normalized)?;
        let (fid, streams) = migrasoft_winfs::inspect(&guard)?;
        if fid.links != 1
            || migrasoft_winfs::has_extra_streams(&streams)
            || guard.metadata()?.len() != staged_bytes
            || staged_bytes > MAX_TOTAL
        {
            return Err(bad("Invalid staged archive identity"));
        }
        let mut hash = Sha256::new();
        let mut left = staged_bytes;
        let mut buf = [0u8; 65536];
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            guard.read_exact(&mut buf[..n])?;
            hash.update(&buf[..n]);
            left -= n as u64;
        }
        if guard.read(&mut [0])? != 0 || hex::encode(hash.finalize()) != staged_sha {
            return Err(bad("Staged archive digest differs"));
        }
        guard.seek(SeekFrom::Start(0))?;
        let before = image_list(exe, &dir, &config)?;
        if before.iter().any(|x| x.0 == id) {
            return Err(bad("Image already registered; no load performed"));
        }
        let mut c = command(exe, &dir, &config);
        c.args(["image", "load", "--quiet"])
            .stdin(Stdio::from(guard.try_clone()?));
        run(c, |out| {
            let mut b = Vec::new();
            out.take(65537).read_to_end(&mut b)?;
            if b.len() > 65536 {
                return Err(bad(
                    "Docker load output exceeds limit; inspect daemon state",
                ));
            }
            Ok(())
        })?;
        inspect(exe, &dir, &config, id)?;
        let after = image_list(exe, &dir, &config)?;
        let mut expected = before;
        expected.insert((id.into(), "<none>".into(), "<none>".into()));
        if after != expected {
            return Err(bad(
                "Unexpected post-load image inventory; inspect daemon state manually",
            ));
        }
        if migrasoft_winfs::inspect(&guard)?.0 != fid {
            return Err(bad("Staging identity changed; inspect daemon state"));
        }
        Ok(LoadReport {
            image_id: id.into(),
            normalized_archive: normalized
                .to_str()
                .ok_or_else(|| bad("Unsupported staging path"))?
                .into(),
            normalized_sha256: staged_sha,
            review,
            registered: true,
        })
    }
    pub(super) fn export(
        exe: &Path,
        id: &str,
        directory: &Path,
        approved: bool,
    ) -> io::Result<ExportReport> {
        if !approved || !valid_id(id) {
            return Err(bad(
                "Explicit approval and full lowercase SHA-256 image ID required",
            ));
        }
        if migrasoft_winfs::inspect_current_token()?.elevated {
            return Err(bad("Reopen without administrator elevation"));
        }
        ordinary(exe)?;
        ordinary(directory)?;
        check_ancestors(exe)?;
        if !checked_meta(exe)?.is_file()
            || !exe
                .file_name()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("docker.exe"))
        {
            return Err(bad("Select trusted installed docker.exe"));
        }
        let _exe = migrasoft_winfs::open_content(exe)?;
        let parent = existing_dir(
            directory
                .parent()
                .ok_or_else(|| bad("Destination parent required"))?,
        )?;
        let name = directory
            .file_name()
            .ok_or_else(|| bad("Destination name required"))?;
        let dir = parent.join(name);
        fs::create_dir(&dir)?;
        check_ancestors(&dir)?;
        let config = dir.join("isolated-config");
        fs::create_dir(&config)?;
        inspect(exe, &dir, &config, id)?;
        let pending = dir.join("image.pending");
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&pending)?;
        let mut c = command(exe, &dir, &config);
        c.args(["image", "save", id]);
        let result = run(c, move |out| stream(out, file))?;
        inspect(exe, &dir, &config, id)?;
        verify(&pending, &result)?;
        let final_path = dir.join("image.tar");
        fs::hard_link(&pending, &final_path)?;
        fs::remove_file(&pending)?;
        verify(&final_path, &result)?;
        Ok(ExportReport {
            path: final_path
                .to_str()
                .ok_or_else(|| bad("Unsupported path encoding"))?
                .to_owned(),
            image_id: id.to_owned(),
            bytes: result.0,
            sha256: result.1,
        })
    }
}
// Shallow TAR header validation only. Never treats a valid checksum as proof of image semantics.
#[cfg(any(windows, test))]
fn tar_header(b: &[u8]) -> bool {
    if b.len() != 512 || b[0] == 0 || &b[257..262] != b"ustar" {
        return false;
    }
    let Some(s) = std::str::from_utf8(&b[148..156]).ok() else {
        return false;
    };
    let Ok(expected) = u32::from_str_radix(s.trim_matches(|c| c == ' ' || c == '\0'), 8) else {
        return false;
    };
    let sum: u32 = b
        .iter()
        .enumerate()
        .map(|(i, x)| {
            if (148..156).contains(&i) {
                32
            } else {
                *x as u32
            }
        })
        .sum();
    expected == sum
}
pub fn export(
    exe: &std::path::Path,
    id: &str,
    directory: &std::path::Path,
    approved: bool,
) -> io::Result<ExportReport> {
    if !approved || !valid_id(id) {
        return Err(io::Error::other(
            "Explicit approval and full lowercase SHA-256 image ID required",
        ));
    }
    #[cfg(windows)]
    {
        windows::export(exe, id, directory, approved)
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, directory);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows Docker Engine named pipe required",
        ))
    }
}
pub fn load(
    exe: &std::path::Path,
    source: &std::path::Path,
    id: &str,
    sha: &str,
    directory: &std::path::Path,
    approved: bool,
) -> io::Result<LoadReport> {
    if !approved || !valid_id(id) || !crate::install_plan::valid_sha(sha) {
        return Err(io::Error::other(
            "Explicit approval, image ID and archive digest required",
        ));
    }
    #[cfg(windows)]
    {
        windows::load(exe, source, id, sha, directory, approved)
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, source, directory);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows Docker Engine named pipe required",
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_image_id_only() {
        assert!(valid_id(&format!("sha256:{}", "a".repeat(64))));
        for s in [
            "latest",
            "alpine:latest",
            "--help",
            "sha256:123",
            "sha256:AAAAAAAA",
        ] {
            assert!(!valid_id(s));
        }
    }
    #[test]
    fn tar_header_checksum() {
        let mut b = [0u8; 512];
        b[0] = b'a';
        b[257..262].copy_from_slice(b"ustar");
        b[148..156].fill(b' ');
        let s: u32 = b.iter().map(|x| *x as u32).sum();
        b[148..156].copy_from_slice(format!("{:06o}\0 ", s).as_bytes());
        assert!(tar_header(&b));
        b[0] = b'b';
        assert!(!tar_header(&b));
        assert!(!tar_header(&[]));
    }
    #[test]
    fn load_requires_approval() {
        let p = std::path::Path::new("x");
        assert!(
            load(
                p,
                p,
                &format!("sha256:{}", "a".repeat(64)),
                &"b".repeat(64),
                p,
                false
            )
            .is_err()
        );
    }
    #[test]
    fn no_unapproved_operation() {
        assert!(
            export(
                std::path::Path::new("x"),
                &format!("sha256:{}", "a".repeat(64)),
                std::path::Path::new("y"),
                false
            )
            .is_err()
        );
    }
}
#[cfg(all(windows, test))]
mod vendor_acceptance {
    use super::*;
    #[test]
    #[ignore = "requires trusted installed Docker, a preloaded disposable image and a protected local NTFS staging parent"]
    fn native_docker_image_export() {
        let exe = std::path::PathBuf::from(
            std::env::var_os("MIGRASOFT_TEST_DOCKER").expect("set trusted docker.exe path"),
        );
        let id =
            std::env::var("MIGRASOFT_TEST_DOCKER_IMAGE").expect("set disposable full image ID");
        let t = tempfile::tempdir().unwrap();
        let dest = t.path().join("docker-export");
        assert!(export(&exe, &id, &dest, false).is_err());
        assert!(!dest.exists());
        let r = export(&exe, &id, &dest, true).unwrap();
        assert_eq!(r.image_id, id);
        assert!(crate::install_plan::valid_sha(&r.sha256));
        assert!(r.bytes >= 1024);
        assert!(std::path::Path::new(&r.path).is_file());
        assert!(!dest.join("image.pending").exists());
        assert!(export(&exe, &id, &dest, true).is_err());
    }
    #[test]
    #[ignore = "requires disposable quiescent local Docker Engine and independently verified single-image uncompressed archive whose image is absent"]
    fn native_docker_image_load() {
        let exe = std::path::PathBuf::from(
            std::env::var_os("MIGRASOFT_TEST_DOCKER").expect("set trusted docker.exe path"),
        );
        let archive = std::path::PathBuf::from(
            std::env::var_os("MIGRASOFT_TEST_DOCKER_ARCHIVE").expect("set trusted archive path"),
        );
        let id =
            std::env::var("MIGRASOFT_TEST_DOCKER_IMAGE").expect("set absent disposable image ID");
        let sha = std::env::var("MIGRASOFT_TEST_DOCKER_SHA256")
            .expect("set independently verified archive SHA-256");
        let t = tempfile::tempdir().unwrap();
        let dest = t.path().join("docker-load");
        assert!(load(&exe, &archive, &id, &sha, &dest, false).is_err());
        assert!(!dest.exists());
        let r = load(&exe, &archive, &id, &sha, &dest, true).unwrap();
        assert!(r.registered);
        assert_eq!(r.image_id, id);
        assert!(crate::install_plan::valid_sha(&r.normalized_sha256));
        assert!(load(&exe, &archive, &id, &sha, &t.path().join("again"), true).is_err());
        // No automatic image removal: fixture daemon must be disposable.
    }
}
