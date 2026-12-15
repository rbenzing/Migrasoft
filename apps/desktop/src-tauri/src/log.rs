//! The app's log: one text file that says what each backup or restore did and
//! what went wrong, for someone who has to report a problem.
//!
//! It holds times, folder names, counts and error messages. It never holds a
//! password, a transfer code or anything from inside a file.
//!
//! Writing it must never stop a backup or a restore, so a line that cannot be
//! written is dropped. The result screen and the saved report still say what
//! happened.

use migrasoft_core::job::calendar_date;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

const NAME: &str = "Migrasoft.log";
const EARLIER: &str = "Migrasoft earlier.log";
/// A log larger than this when the app starts is set aside, in place of the
/// one set aside before. Two files are kept at most.
const LIMIT: u64 = 512 * 1024;

struct Log {
    file: fs::File,
    path: PathBuf,
}

/// A time in seconds since 1970-01-01 as `2026-12-15 13:04:05 UTC`.
fn stamp(seconds: u64) -> String {
    let (year, month, day) = calendar_date(seconds);
    let of_day = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60
    )
}

impl Log {
    fn open(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let path = folder.join(NAME);
        if fs::metadata(&path).is_ok_and(|log| log.len() > LIMIT) {
            fs::rename(&path, folder.join(EARLIER))?;
        }
        let file = fs::File::options().append(true).create(true).open(&path)?;
        Ok(Self { file, path })
    }

    /// One entry is one line, whatever the text holds.
    fn write(&mut self, seconds: u64, text: &str) -> io::Result<()> {
        let text = text.replace(['\r', '\n'], " ");
        // Windows' own line ends, for whatever the user opens the file with.
        write!(self.file, "{}  {text}\r\n", stamp(seconds))
    }
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

fn log() -> MutexGuard<'static, Option<Log>> {
    // A panic while the lock was held leaves the file usable.
    LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Starts the log in `folder`. Until this succeeds, [`line`] writes nothing.
pub fn open(folder: &Path) -> io::Result<()> {
    *log() = Some(Log::open(folder)?);
    Ok(())
}

/// Adds a line with the time. Does nothing if there is no log.
pub fn line(text: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    if let Some(log) = log().as_mut() {
        let _ = log.write(now, text);
    }
}

/// The log's file, or nothing if there is no log.
pub fn file() -> String {
    log()
        .as_ref()
        .map(|log| log.path.display().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_added_with_their_time_and_kept_when_the_app_starts_again() {
        let folder = tempfile::tempdir().unwrap();
        let logs = folder.path().join("logs");
        let mut log = Log::open(&logs).unwrap();
        log.write(1_797_339_845, "Backup to E:\\: started").unwrap();
        // 2000-02-29, to hold the date arithmetic to a leap day.
        log.write(951_782_400, "two\r\nlines\nin one").unwrap();
        drop(log);
        Log::open(&logs)
            .unwrap()
            .write(0, "the next start")
            .unwrap();
        assert_eq!(
            fs::read_to_string(logs.join(NAME)).unwrap(),
            "2026-12-15 13:04:05 UTC  Backup to E:\\: started\r\n\
             2000-02-29 00:00:00 UTC  two  lines in one\r\n\
             1970-01-01 00:00:00 UTC  the next start\r\n"
        );
    }

    #[test]
    fn a_log_that_has_grown_large_is_set_aside_in_place_of_the_one_before() {
        let folder = tempfile::tempdir().unwrap();
        let (now, earlier) = (folder.path().join(NAME), folder.path().join(EARLIER));
        fs::write(&earlier, b"the one before").unwrap();
        fs::write(&now, vec![b'x'; LIMIT as usize]).unwrap();
        // At the limit it is kept.
        drop(Log::open(folder.path()).unwrap());
        assert_eq!(fs::metadata(&now).unwrap().len(), LIMIT);
        assert_eq!(fs::read(&earlier).unwrap(), b"the one before");

        fs::write(&now, vec![b'x'; LIMIT as usize + 1]).unwrap();
        Log::open(folder.path())
            .unwrap()
            .write(0, "a new log")
            .unwrap();
        assert_eq!(fs::metadata(&earlier).unwrap().len(), LIMIT + 1);
        assert_eq!(
            fs::read_to_string(&now).unwrap(),
            "1970-01-01 00:00:00 UTC  a new log\r\n"
        );
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_log_that_cannot_be_started_is_an_error_and_writing_to_none_does_nothing() {
        let folder = tempfile::tempdir().unwrap();
        // A file stands where the log's folder would go.
        let taken = folder.path().join("logs");
        fs::write(&taken, b"not a folder").unwrap();
        assert!(Log::open(&taken).is_err());
        assert!(open(&taken).is_err());
        // No log was started by this test or any other, so there is none to write to.
        line("nothing to write to");
        assert_eq!(file(), "");
        assert_eq!(fs::read(&taken).unwrap(), b"not a folder");
    }
}
