//! One full backup, written once and read back in order.
//!
//! The backup is a single stream, so the same code writes it to a drive or
//! sends it to another PC, and it has no limit on the number of files.
//!
//! Three layers, each in its own module:
//!
//! - [`stream`] splits the stream into blocks, compresses and encrypts each
//!   one, and stores them as numbered part files or on any byte stream.
//! - [`record`] turns directories, files and named documents into records
//!   inside that stream.
//! - [`tree`] walks a folder into a backup and restores a backup into folders.

mod record;
mod stream;
mod tree;

pub use record::{
    BackupReader, BackupWriter, Begin, Entry, EntryKind, FileRead, Item, MAX_DOCUMENT, Root,
    RootKind, Skipped, Stored, Totals,
};
pub use stream::{
    FolderSink, FolderSource, PART_BYTES, Protection, Sink, Source, StreamSink, StreamSource,
    folder_needs_password, is_part_name,
};
pub use tree::{
    Existing, Progress, RestoreReport, Size, add_tree, measure, restore, restore_with, verify,
};

use std::{fmt, io};

/// Why a backup could not be written or read.
#[derive(Debug)]
pub enum Error {
    /// The drive, folder or connection failed.
    Io(io::Error),
    /// The password does not open this backup.
    WrongPassword,
    /// The backup asks for a password and none was given.
    PasswordRequired,
    /// The backup ends early: a part is missing or the backup never finished.
    Incomplete,
    /// The data does not match what was written.
    Damaged(&'static str),
    /// The backup was made by a newer version of the app.
    Unsupported,
    /// The destination does not have room for the backup.
    NoRoom { needed: u64, free: u64 },
    /// The user cancelled.
    Cancelled,
    /// The caller asked for something a backup cannot hold.
    Invalid(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::WrongPassword => f.write_str("The password is not correct for this backup."),
            Self::PasswordRequired => f.write_str("This backup needs its password."),
            Self::Incomplete => {
                f.write_str("The backup is incomplete: a part is missing or it never finished.")
            }
            Self::Damaged(what) => write!(f, "The backup is damaged ({what})."),
            Self::Unsupported => {
                f.write_str("This backup was made by a newer version of Migrasoft.")
            }
            Self::NoRoom { needed, free } => write!(
                f,
                "The backup needs about {} and the drive has {} free.",
                gigabytes(*needed),
                gigabytes(*free)
            ),
            Self::Cancelled => f.write_str("Cancelled."),
            Self::Invalid(what) => write!(f, "Not possible: {what}."),
        }
    }
}

/// A size in gigabytes for a message, such as "61.5 GB".
fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
