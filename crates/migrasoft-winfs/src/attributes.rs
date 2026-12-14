//! The hidden and system marks on a file or folder.
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::Path,
};

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const INVALID: u32 = u32::MAX;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileAttributesW(path: *const u16) -> u32;
    fn SetFileAttributesW(path: *const u16, attributes: u32) -> i32;
}

/// The path as Windows takes it without the 260-character limit: a full path
/// gets the `\\?\` prefix, which also needs every separator to be a backslash.
/// Any other path is passed as it is.
fn wide(path: &Path) -> Vec<u16> {
    let mut units: Vec<u16> = path.as_os_str().encode_wide().collect();
    for unit in &mut units {
        if *unit == u16::from(b'/') {
            *unit = u16::from(b'\\');
        }
    }
    let text = OsString::from_wide(&units);
    let text = text.to_string_lossy();
    let prefix: &str = if text.starts_with(r"\\?\") || !path.is_absolute() {
        ""
    } else if text.starts_with(r"\\") {
        // \\server\share becomes \\?\UNC\server\share.
        units.drain(..2);
        r"\\?\UNC\"
    } else {
        r"\\?\"
    };
    prefix
        .encode_utf16()
        .chain(units)
        .chain(std::iter::once(0))
        .collect()
}

/// Marks `path` hidden, as a system file, or both. Its other attributes stay
/// as they are, and a mark it already has is never taken away.
pub fn mark(path: &Path, hidden: bool, system: bool) -> io::Result<()> {
    let add = if hidden { HIDDEN } else { 0 } | if system { SYSTEM } else { 0 };
    if add == 0 {
        return Ok(());
    }
    let wide = wide(path);
    // SAFETY: `wide` is a null-terminated UTF-16 string that outlives both calls.
    let current = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if current == INVALID {
        return Err(io::Error::last_os_error());
    }
    if current & add == add {
        return Ok(());
    }
    // SAFETY: as above.
    if unsafe { SetFileAttributesW(wide.as_ptr(), current | add) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::mark;
    use std::{fs, os::windows::fs::MetadataExt, path::PathBuf};

    /// A folder of this test's own, removed when the test ends.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!(
                "migrasoft attributes {name} {}",
                std::process::id()
            ));
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn attributes(path: &std::path::Path) -> u32 {
        fs::metadata(path).unwrap().file_attributes()
    }

    #[test]
    fn a_file_and_a_folder_are_marked_and_keep_their_other_attributes() {
        const ARCHIVE: u32 = 0x20;
        let scratch = Scratch::new("marks");
        let file = scratch.0.join("desktop.ini");
        fs::write(&file, b"[.ShellClassInfo]").unwrap();
        assert_eq!(attributes(&file) & (0x6 | ARCHIVE), ARCHIVE);

        mark(&file, true, true).unwrap();
        assert_eq!(attributes(&file) & (0x6 | ARCHIVE), 0x6 | ARCHIVE);
        // Asking for nothing, or for less, takes nothing away.
        mark(&file, false, false).unwrap();
        mark(&file, true, false).unwrap();
        assert_eq!(attributes(&file) & 0x6, 0x6);

        let folder = scratch.0.join("Hidden folder");
        fs::create_dir(&folder).unwrap();
        mark(&folder, true, false).unwrap();
        assert_eq!(attributes(&folder) & 0x6, 0x2);
    }

    #[test]
    fn a_path_longer_than_260_characters_is_marked() {
        let scratch = Scratch::new("long");
        let mut deep = scratch.0.clone();
        for level in 0..7 {
            deep.push(format!("level {level} {}", "n".repeat(40)));
        }
        fs::create_dir_all(&deep).unwrap();
        let file = deep.join("hidden.txt");
        assert!(file.as_os_str().len() > 300);
        fs::write(&file, b"x").unwrap();
        mark(&file, true, false).unwrap();
        assert_eq!(attributes(&file) & 0x2, 0x2);
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let scratch = Scratch::new("missing");
        assert!(mark(&scratch.0.join("nothing here"), true, false).is_err());
    }
}
