//! Reading files that are in use, from a Windows snapshot.
//!
//! A file that another program holds open cannot be read where it is. Windows
//! can take a snapshot of a drive (the Volume Shadow Copy Service), in which
//! every file is readable as it was at that moment. Taking one needs
//! administrator rights.
//!
//! The snapshot is taken by a worker: a second copy of the app, started by the
//! first with `--snapshot-worker`. It has to be a process of its own because
//! the snapshot service needs process-wide COM security settings that cannot
//! be applied once the app's window has started. The two talk over the
//! worker's standard input and output:
//!
//! ```text
//! app -> worker   one folder per line, then an empty line
//! worker -> app   "ok", then the same folders inside the snapshot, one per
//!                 line, then an empty line; or "error" and the reason
//! app -> worker   closes the pipe when it has finished reading
//! ```
//!
//! The snapshot exists until the pipe closes, so it is removed when the app
//! finishes, fails or is closed. Only folder paths cross between the two.

use std::{
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};

/// The argument that makes the app act as the snapshot worker.
pub const WORKER_ARGUMENT: &str = "--snapshot-worker";
const OK: &str = "ok";
const ERROR: &str = "error";
/// The most folders one request may name.
const MAX_FOLDERS: usize = 64;
/// How long Windows gets to make the snapshot. It waits for every program that
/// takes part in snapshots, which is seconds on most PCs and minutes on a busy one.
const TAKE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How long the worker gets to remove the snapshot once it is told to.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(200);

fn bad(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// A snapshot held by a worker. Dropping it removes the snapshot.
pub struct Snapshot {
    worker: Child,
    /// Closing this tells the worker to remove the snapshot.
    release: Option<ChildStdin>,
    folders: Vec<PathBuf>,
}

impl Snapshot {
    /// Asks the worker program `worker` to snapshot the drives that hold
    /// `folders`. Returns when the snapshot exists. `keep_waiting` is asked
    /// several times a second and returns false to give up; the worker is then
    /// ended, as it is if Windows takes too long.
    pub fn take(
        worker: &Path,
        folders: &[PathBuf],
        keep_waiting: &dyn Fn() -> bool,
    ) -> io::Result<Self> {
        if folders.is_empty() || folders.len() > MAX_FOLDERS {
            return Err(bad("a snapshot needs between 1 and 64 folders"));
        }
        let mut command = Command::new(worker);
        command
            .arg(WORKER_ARGUMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            /// No console window for the worker.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let mut input = child
            .stdin
            .take()
            .ok_or_else(|| bad("the worker has no input"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| bad("the worker has no output"))?;
        let answered = (|| {
            for folder in folders {
                let text = folder
                    .to_str()
                    .ok_or_else(|| bad("a folder name is not valid text"))?;
                if text.contains(['\r', '\n']) {
                    return Err(bad("a folder name contains a line break"));
                }
                writeln!(input, "{text}")?;
            }
            writeln!(input)?;
            input.flush()?;
            // The answer is read on a thread of its own so that waiting for it
            // can be given up.
            let (answer, waiting) = std::sync::mpsc::channel();
            let expected = folders.len();
            std::thread::spawn(move || {
                let _ = answer.send(read_answer(BufReader::new(output), expected));
            });
            let deadline = Instant::now() + TAKE_TIMEOUT;
            loop {
                match waiting.recv_timeout(POLL) {
                    Ok(answered) => return answered,
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err(bad("the snapshot worker stopped without an answer"));
                    }
                    Err(RecvTimeoutError::Timeout) if !keep_waiting() => {
                        return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
                    }
                    Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "Windows did not make the snapshot in ten minutes",
                        ));
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        })();
        match answered {
            Ok(inside) => Ok(Self {
                worker: child,
                release: Some(input),
                folders: inside,
            }),
            Err(error) => {
                // Whatever it is doing, it is not wanted any more. A snapshot it
                // had begun is removed by Windows when the worker ends.
                let _ = child.kill();
                drop(input);
                let _ = child.wait();
                Err(error)
            }
        }
    }

    /// True while the worker is running, which is for as long as the snapshot
    /// exists. A worker that has ended, whoever ended it, took the snapshot
    /// with it, and what was being read from the snapshot is no longer there.
    pub fn alive(&mut self) -> bool {
        matches!(self.worker.try_wait(), Ok(None))
    }

    /// The folders given to [`Snapshot::take`], in the same order, as they are
    /// inside the snapshot.
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        // Closing the pipe is the signal; then wait for the snapshot to be removed.
        drop(self.release.take());
        let deadline = Instant::now() + RELEASE_TIMEOUT;
        while matches!(self.worker.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                // Stuck. Ending it lets Windows remove the snapshot itself.
                let _ = self.worker.kill();
                let _ = self.worker.wait();
                return;
            }
            std::thread::sleep(POLL);
        }
    }
}

/// Reads the worker's answer: the folders inside the snapshot, or its error.
fn read_answer(output: impl BufRead, expected: usize) -> io::Result<Vec<PathBuf>> {
    let mut lines = output.lines();
    let mut next = || lines.next().transpose().map(Option::unwrap_or_default);
    let first = next()?;
    if first != OK {
        let reason = first
            .strip_prefix(ERROR)
            .map(str::trim)
            .filter(|r| !r.is_empty());
        return Err(io::Error::other(format!(
            "Windows could not take a snapshot: {}",
            reason.unwrap_or("the worker did not start")
        )));
    }
    let mut folders = Vec::with_capacity(expected);
    loop {
        let line = next()?;
        if line.is_empty() {
            break;
        }
        if folders.len() == expected {
            return Err(bad("the worker answered with too many folders"));
        }
        folders.push(PathBuf::from(line));
    }
    if folders.len() != expected {
        return Err(bad("the worker answered with too few folders"));
    }
    Ok(folders)
}

/// Reads the folders the app wants snapshotted: one per line, up to an empty line.
#[cfg(any(test, all(windows, feature = "vss-production")))]
fn read_request(input: &mut impl BufRead) -> io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Err(bad("the request ended early"));
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if folders.len() == MAX_FOLDERS {
            return Err(bad("too many folders"));
        }
        folders.push(PathBuf::from(line));
    }
    if folders.is_empty() {
        return Err(bad("no folders were given"));
    }
    Ok(folders)
}

/// The worker: takes the snapshot asked for on `input`, answers on `output`,
/// and keeps the snapshot until `input` closes. Returns the process exit code.
#[cfg(all(windows, feature = "vss-production"))]
pub fn serve(mut input: impl BufRead, mut output: impl Write) -> i32 {
    let result = read_request(&mut input).and_then(|folders| {
        native::hold(&folders, |inside| {
            let told = (|| {
                writeln!(output, "{OK}")?;
                for folder in inside {
                    let text = folder
                        .to_str()
                        .ok_or_else(|| bad("a snapshot path is not valid text"))?;
                    writeln!(output, "{text}")?;
                }
                writeln!(output)?;
                output.flush()
            })();
            if told.is_err() {
                return false;
            }
            // The app reads from the snapshot now. It closes the pipe when it is done.
            let mut rest = String::new();
            while matches!(input.read_line(&mut rest), Ok(read) if read > 0) {
                rest.clear();
            }
            true
        })
    });
    match result {
        Ok(()) => 0,
        Err(error) => {
            // If "ok" was already sent this line is never read, which is harmless.
            let _ = writeln!(output, "{ERROR} {error}");
            let _ = output.flush();
            1
        }
    }
}

#[cfg(all(windows, feature = "vss-production"))]
mod native {
    use super::bad;
    use std::{
        ffi::c_void,
        io,
        os::windows::ffi::OsStrExt,
        panic::{AssertUnwindSafe, catch_unwind},
        path::{Path, PathBuf},
        ptr,
    };

    /// `SnapshotRoot` in `vss/requester.cpp`.
    #[repr(C)]
    struct Root {
        volume: *const u16,
        path: *const u16,
        serial: u32,
    }

    unsafe extern "C" {
        /// Takes one snapshot set of the volumes in `roots`, calls `callback`
        /// with kind 2 and one snapshot device number per root while the set
        /// exists, then removes the set. Returns 0 on success.
        fn MigrasoftSnapshotFolders(
            roots: *const Root,
            count: u32,
            components: i32,
            callback: extern "C" fn(i32, *const c_void, u32, *mut c_void) -> i32,
            context: *mut c_void,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetVolumePathNameW(path: *const u16, mount: *mut u16, length: u32) -> i32;
        fn GetVolumeNameForVolumeMountPointW(mount: *const u16, name: *mut u16, length: u32)
        -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            label: *mut u16,
            label_length: u32,
            serial: *mut u32,
            component_length: *mut u32,
            flags: *mut u32,
            file_system: *mut u16,
            file_system_length: u32,
        ) -> i32;
    }

    /// The requester takes at most eight volumes in one set.
    const MAX_VOLUMES: usize = 8;
    const DEVICES_READY: i32 = 2;
    const BUFFER: usize = 512;

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain(Some(0)).collect()
    }

    fn text(buffer: &[u16]) -> String {
        let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..length])
    }

    /// A volume to snapshot.
    struct Volume {
        /// Its unique name, such as `\\?\Volume{...}\`.
        name: Vec<u16>,
        serial: u32,
    }

    /// Where a folder is: which volume, and its path from that volume's root.
    struct Place {
        volume: usize,
        relative: String,
    }

    fn locate(folder: &Path, volumes: &mut Vec<(String, Volume)>) -> io::Result<Place> {
        // Windows names a volume even for a path that does not exist, so check first:
        // a snapshot of the wrong thing is worse than none.
        if !folder.is_absolute() {
            return Err(bad("a folder needs its full path"));
        }
        if !std::fs::symlink_metadata(folder)?.is_dir() {
            return Err(bad("a folder to snapshot is not a folder"));
        }
        let path = wide(folder.as_os_str());
        let mut mount = [0u16; BUFFER];
        let mut name = [0u16; BUFFER];
        let mut serial = 0u32;
        // SAFETY: every pointer is to a live, null-terminated or sized local buffer,
        // and each length passed is that buffer's length.
        unsafe {
            if GetVolumePathNameW(path.as_ptr(), mount.as_mut_ptr(), BUFFER as u32) == 0
                || GetVolumeNameForVolumeMountPointW(
                    mount.as_ptr(),
                    name.as_mut_ptr(),
                    BUFFER as u32,
                ) == 0
                || GetVolumeInformationW(
                    name.as_ptr(),
                    ptr::null_mut(),
                    0,
                    &mut serial,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0,
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        let (mount, name) = (text(&mount), text(&name));
        let folder = folder
            .to_str()
            .ok_or_else(|| bad("a folder name is not valid text"))?;
        // The folder starts with its volume's mount point, whatever the letter's case.
        let relative = folder
            .get(mount.len()..)
            .filter(|_| folder[..mount.len()].eq_ignore_ascii_case(&mount))
            .ok_or_else(|| bad("a folder is not on the volume Windows reports for it"))?
            .to_owned();
        let volume = match volumes
            .iter()
            .position(|(known, _)| known.eq_ignore_ascii_case(&name))
        {
            Some(index) => index,
            None => {
                if volumes.len() == MAX_VOLUMES {
                    return Err(bad("the folders are on more than eight drives"));
                }
                let wide_name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
                volumes.push((
                    name,
                    Volume {
                        name: wide_name,
                        serial,
                    },
                ));
                volumes.len() - 1
            }
        };
        Ok(Place { volume, relative })
    }

    struct Held<'a> {
        places: &'a [Place],
        work: Option<Box<dyn FnOnce(&[PathBuf]) -> bool + 'a>>,
    }

    extern "C" fn on_snapshot(
        kind: i32,
        data: *const c_void,
        count: u32,
        context: *mut c_void,
    ) -> i32 {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            if kind != DEVICES_READY || data.is_null() || context.is_null() {
                return false;
            }
            // SAFETY: the requester calls this synchronously with `count` device
            // numbers and the context passed to it, both alive for the call.
            let (devices, held) = unsafe {
                (
                    std::slice::from_raw_parts(data.cast::<u32>(), count as usize),
                    &mut *context.cast::<Held<'_>>(),
                )
            };
            let Some(work) = held.work.take() else {
                return false;
            };
            let folders: Option<Vec<PathBuf>> = held
                .places
                .iter()
                .map(|place| {
                    let device = devices.get(place.volume)?;
                    Some(PathBuf::from(format!(
                        r"\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy{device}\{}",
                        place.relative
                    )))
                })
                .collect();
            folders.is_some_and(|folders| work(&folders))
        }));
        i32::from(outcome.unwrap_or(false))
    }

    /// Takes a snapshot of the drives that hold `folders`, calls `work` with
    /// the same folders inside it, and removes the snapshot when `work` returns.
    /// `work` returns false to report that it failed.
    pub fn hold(folders: &[PathBuf], work: impl FnOnce(&[PathBuf]) -> bool) -> io::Result<()> {
        let mut volumes = Vec::new();
        let places = folders
            .iter()
            .map(|folder| locate(folder, &mut volumes))
            .collect::<io::Result<Vec<_>>>()?;
        let roots: Vec<Root> = volumes
            .iter()
            .map(|(_, volume)| Root {
                volume: volume.name.as_ptr(),
                // Only read when writer components are asked for, which they are not.
                path: volume.name.as_ptr(),
                serial: volume.serial,
            })
            .collect();
        let mut held = Held {
            places: &places,
            work: Some(Box::new(work)),
        };
        // SAFETY: `roots` and the strings it points to outlive the call, the count
        // is its length, and the callback only uses `held` during the call.
        let status = unsafe {
            MigrasoftSnapshotFolders(
                roots.as_ptr(),
                roots.len() as u32,
                0,
                on_snapshot,
                ptr::from_mut(&mut held).cast(),
            )
        };
        match status {
            0 => Ok(()),
            2 => Err(bad("the folders must be on fixed NTFS drives of this PC")),
            5 => Err(io::Error::other(
                "the snapshot could not be removed; Windows will remove it at the next restart",
            )),
            7 => Err(io::Error::other(
                "reading from the snapshot was interrupted",
            )),
            other => Err(io::Error::other(format!(
                "the Windows snapshot service did not make a snapshot (code {other}). It needs administrator rights, and Windows makes one snapshot at a time"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_folders_up_to_an_empty_line() {
        let mut input = "C:\\Users\\Ann\r\nD:\\Projects\n\nleft for later\n".as_bytes();
        let folders = read_request(&mut input).unwrap();
        assert_eq!(
            folders,
            [
                PathBuf::from("C:\\Users\\Ann"),
                PathBuf::from("D:\\Projects")
            ]
        );
        // What follows the empty line is the wait for the pipe to close.
        assert_eq!(input, b"left for later\n");

        for bad in ["", "\n", "C:\\Users\\Ann\n"] {
            assert!(read_request(&mut bad.as_bytes()).is_err(), "{bad:?}");
        }
        let many = "C:\\x\n".repeat(MAX_FOLDERS + 1) + "\n";
        assert!(read_request(&mut many.as_bytes()).is_err());
    }

    #[test]
    fn an_answer_is_ok_and_one_snapshot_folder_per_folder_asked_for() {
        let answer = "ok\n\\\\?\\GLOBALROOT\\Device\\HarddiskVolumeShadowCopy7\\Users\\Ann\n\n";
        assert_eq!(
            read_answer(answer.as_bytes(), 1).unwrap(),
            [PathBuf::from(
                "\\\\?\\GLOBALROOT\\Device\\HarddiskVolumeShadowCopy7\\Users\\Ann"
            )]
        );
        assert!(read_answer(answer.as_bytes(), 2).is_err(), "too few");
        assert!(
            read_answer("ok\na\nb\n\n".as_bytes(), 1).is_err(),
            "too many"
        );
        assert!(
            read_answer("ok\na\n".as_bytes(), 1).is_ok(),
            "a closed pipe ends the list"
        );
    }

    #[test]
    fn a_refusal_carries_its_reason_and_silence_is_explained() {
        let refused = read_answer("error access is denied\n".as_bytes(), 1).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "Windows could not take a snapshot: access is denied"
        );
        // A program that is not the worker prints something else, or nothing.
        for other in ["", "running 0 tests\n", "error\n"] {
            let failed = read_answer(other.as_bytes(), 1).unwrap_err();
            assert_eq!(
                failed.to_string(),
                "Windows could not take a snapshot: the worker did not start",
                "{other:?}"
            );
        }
    }

    #[test]
    fn a_program_that_is_not_the_worker_gives_an_error_and_no_snapshot() {
        // This test program, given the worker argument, just reports an unknown option.
        let not_the_worker = std::env::current_exe().unwrap();
        let folder = std::env::temp_dir();
        assert!(Snapshot::take(&not_the_worker, &[folder], &|| true).is_err());
        assert!(Snapshot::take(&not_the_worker, &[], &|| true).is_err());
    }
}
