//! The desktop picture: carried in the backup as a file, and made the desktop
//! picture of the signed-in user on the new PC.
//!
//! Only the picture that is showing is carried. A slide show or Windows
//! Spotlight on the old PC becomes that one picture on the new PC.
use std::{fs, io, path::Path};

/// Name of the backup document that holds the picture.
pub const DOCUMENT: &str = "desktop-picture";
/// A picture larger than this is not carried: a backup document is held in memory.
const MAX_PICTURE: u64 = 12 * 1024 * 1024;

fn bad(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

/// The file extension for a picture, by how the file begins. Windows keeps its
/// own copy of the desktop picture under a name without one, and it shows only
/// a picture whose name says what kind it is.
fn extension(picture: &[u8]) -> Option<&'static str> {
    const KINDS: [(&[u8], &str); 3] = [
        (&[0xFF, 0xD8, 0xFF], "jpg"),
        (&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A], "png"),
        (b"BM", "bmp"),
    ];
    KINDS
        .iter()
        .find(|(start, _)| picture.starts_with(start))
        .map(|(_, extension)| *extension)
}

/// This PC's desktop picture, if it has one that can be carried.
#[cfg(windows)]
pub fn capture() -> Option<Vec<u8>> {
    let file = migrasoft_winfs::user_preferences::desktop_picture().ok()??;
    if fs::metadata(&file).ok()?.len() > MAX_PICTURE {
        return None;
    }
    let picture = fs::read(file).ok()?;
    extension(&picture).map(|_| picture)
}

#[cfg(not(windows))]
pub fn capture() -> Option<Vec<u8>> {
    None
}

/// Saves `picture` in `folder` under a name of its own. Nothing is written
/// unless it is a picture of a kind Windows shows.
fn save(picture: &[u8], folder: &Path) -> io::Result<std::path::PathBuf> {
    if picture.len() as u64 > MAX_PICTURE {
        return Err(bad("the desktop picture in the backup is too large"));
    }
    let extension = extension(picture)
        .ok_or_else(|| bad("the desktop picture in the backup is not a picture"))?;
    fs::create_dir_all(folder)?;
    let file = folder.join(format!("Desktop picture from the old PC.{extension}"));
    fs::write(&file, picture)?;
    Ok(file)
}

/// Makes `picture`, from a backup, the desktop picture of the signed-in user.
/// Windows shows the picture from a file, which is kept in `folder`.
#[cfg(windows)]
pub fn carry(picture: &[u8], folder: &Path) -> io::Result<()> {
    migrasoft_winfs::user_preferences::set_desktop_picture(&save(picture, folder)?)
}

#[cfg(not(windows))]
pub fn carry(picture: &[u8], folder: &Path) -> io::Result<()> {
    save(picture, folder)?;
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the desktop picture can only be set on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest picture there is: one white dot, as a 24-bit bitmap.
    fn bitmap() -> Vec<u8> {
        let mut file = Vec::new();
        file.extend_from_slice(b"BM");
        file.extend_from_slice(&58u32.to_le_bytes()); // size of the file
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(&54u32.to_le_bytes()); // where the dots begin
        file.extend_from_slice(&40u32.to_le_bytes()); // size of the description
        file.extend_from_slice(&1i32.to_le_bytes()); // width
        file.extend_from_slice(&1i32.to_le_bytes()); // height
        file.extend_from_slice(&1u16.to_le_bytes()); // planes
        file.extend_from_slice(&24u16.to_le_bytes()); // bits a dot
        file.extend_from_slice(&[0; 24]);
        file.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0]); // the dot, padded to four bytes
        file
    }

    #[test]
    fn a_picture_is_known_by_how_its_file_begins() {
        assert_eq!(extension(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 16]), Some("jpg"));
        assert_eq!(extension(b"\x89PNG\r\n\x1a\n...."), Some("png"));
        assert_eq!(extension(&bitmap()), Some("bmp"));
        assert_eq!(extension(b"MZ\x90\0 a program"), None);
        assert_eq!(extension(b""), None);
    }

    #[test]
    fn only_a_picture_is_saved_and_under_a_name_that_says_its_kind() {
        let folder = tempfile::tempdir().unwrap();
        let kept = folder.path().join("Migrasoft");
        // Something that is not a picture, as a forged backup might hold.
        assert!(save(b"MZ\x90\0 a program", &kept).is_err());
        assert!(save(&vec![0xFF; MAX_PICTURE as usize + 1], &kept).is_err());
        assert!(!kept.exists(), "nothing is written for what is refused");

        let file = save(&bitmap(), &kept).unwrap();
        assert_eq!(file, kept.join("Desktop picture from the old PC.bmp"));
        assert_eq!(fs::read(&file).unwrap(), bitmap());
        // A later restore replaces the picture it saved before.
        let mut other = bitmap();
        *other.last_mut().unwrap() = 1;
        assert_eq!(save(&other, &kept).unwrap(), file);
        assert_eq!(fs::read(&file).unwrap(), other);
    }

    /// Reads this PC's desktop picture; changes nothing.
    #[cfg(windows)]
    #[test]
    fn this_pcs_desktop_picture_is_read_if_it_has_one() {
        if let Some(picture) = capture() {
            assert!(extension(&picture).is_some());
            assert!(picture.len() as u64 <= MAX_PICTURE);
        }
    }

    /// Changes the desktop picture, so it runs only on the CI runner, whose
    /// desktop nobody looks at.
    #[cfg(windows)]
    #[test]
    fn the_desktop_picture_is_set_and_windows_then_reports_it() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        carry(&bitmap(), folder.path()).unwrap();
        let shown = migrasoft_winfs::user_preferences::desktop_picture()
            .unwrap()
            .expect("the desktop now has a picture");
        assert_eq!(
            shown,
            folder.path().join("Desktop picture from the old PC.bmp")
        );
        assert_eq!(capture().unwrap(), bitmap());
    }
}
