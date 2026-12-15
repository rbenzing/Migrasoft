//! The desktop picture: carried in the backup as a file, and made the desktop
//! picture of the signed-in user on the new PC.
//!
//! Only the picture that is showing is carried. A slide show or Windows
//! Spotlight on the old PC becomes that one picture on the new PC. A file is
//! taken for a picture by how it begins; one that turns out not to be shows as
//! a plain desktop, and the user chooses another.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Name of the backup document that holds the picture.
pub const DOCUMENT: &str = "desktop-picture";
/// A picture larger than this is not carried: a backup document is held in memory.
const MAX_PICTURE: u64 = 12 * 1024 * 1024;

fn bad(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

/// The kinds of picture that are carried: how a file of each begins, and the
/// extension its name is given.
const KINDS: [(&[u8], &str); 3] = [
    (&[0xFF, 0xD8, 0xFF], "jpg"),
    (&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A], "png"),
    (b"BM", "bmp"),
];

/// The file extension for a picture, by how the file begins. Windows keeps its
/// own copy of the desktop picture under a name without one, and it shows only
/// a picture whose name says what kind it is.
fn extension(picture: &[u8]) -> Option<&'static str> {
    KINDS
        .iter()
        .find(|(start, _)| picture.starts_with(start))
        .map(|(_, extension)| *extension)
}

/// The picture in `file`, if it is one that can be carried.
#[cfg(any(windows, test))]
fn usable(file: &Path) -> Option<Vec<u8>> {
    if fs::metadata(file).ok()?.len() > MAX_PICTURE {
        return None;
    }
    let picture = fs::read(file).ok()?;
    extension(&picture).map(|_| picture)
}

/// The first of `files` that holds a picture that can be carried.
#[cfg(any(windows, test))]
fn first_usable(files: &[PathBuf]) -> io::Result<Vec<u8>> {
    files
        .iter()
        .find_map(|file| usable(file))
        .ok_or_else(|| bad("the desktop picture is of a kind or size that cannot be carried"))
}

/// This PC's desktop picture. Nothing if the desktop is a plain colour; an
/// error if it has a picture that cannot be carried, so that it can be listed
/// for the user to set again by hand.
#[cfg(windows)]
pub fn capture() -> io::Result<Option<Vec<u8>>> {
    let Some(shown) = migrasoft_winfs::user_preferences::desktop_picture()? else {
        return Ok(None);
    };
    // Windows keeps its own copy of what is showing, as a picture of a kind
    // and size it can always show. It stands in when the file the user chose
    // is too large, of another kind, or no longer there.
    let copy = std::env::var_os("APPDATA")
        .map(|folder| PathBuf::from(folder).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"));
    let files: Vec<PathBuf> = std::iter::once(shown).chain(copy).collect();
    first_usable(&files).map(Some)
}

#[cfg(not(windows))]
pub fn capture() -> io::Result<Option<Vec<u8>>> {
    Ok(None)
}

/// The name the picture is kept under in the folder it is shown from.
fn kept_as(extension: &str) -> String {
    format!("Desktop picture from the old PC.{extension}")
}

/// Removes the pictures of other kinds that earlier restores saved beside
/// `shown`, which is the one Windows now shows. Only one is ever shown, and a
/// picture can be large. One that cannot be removed is left: it harms nothing.
#[cfg(any(windows, test))]
fn remove_earlier(shown: &Path) {
    let Some(folder) = shown.parent() else {
        return;
    };
    for (_, extension) in KINDS {
        let earlier = folder.join(kept_as(extension));
        if earlier != shown {
            let _ = fs::remove_file(earlier);
        }
    }
}

/// Saves `picture` in `folder` under a name of its own. Nothing is written
/// unless it is a picture of a kind Windows shows. A picture saved there by an
/// earlier restore, which may be the one showing, is replaced in one step, so
/// that it is never left half written.
fn save(picture: &[u8], folder: &Path) -> io::Result<PathBuf> {
    if picture.len() as u64 > MAX_PICTURE {
        return Err(bad("the desktop picture in the backup is too large"));
    }
    let extension = extension(picture)
        .ok_or_else(|| bad("the desktop picture in the backup is not a picture"))?;
    fs::create_dir_all(folder)?;
    let file = folder.join(kept_as(extension));
    let partial = folder.join("Desktop picture from the old PC.partial");
    let written = fs::write(&partial, picture).and_then(|()| fs::rename(&partial, &file));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written.map(|()| file)
}

/// Makes `picture`, from a backup, the desktop picture of the signed-in user.
/// Windows shows the picture from a file, which is kept in `folder`.
#[cfg(windows)]
pub fn carry(picture: &[u8], folder: &Path) -> io::Result<()> {
    use migrasoft_winfs::user_preferences::{desktop_picture, set_desktop_picture};
    let file = save(picture, folder)?;
    set_desktop_picture(&file)?;
    // Windows saying yes is not Windows having done it.
    if desktop_picture()?.as_deref() != Some(file.as_path()) {
        return Err(io::Error::other(
            "Windows did not take the picture as the desktop picture",
        ));
    }
    remove_earlier(&file);
    Ok(())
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

    /// Pictures of the kinds people have, as Windows itself writes them.
    const JPEG: &[u8] = include_bytes!("../tests/pictures/blue.jpg");
    const PNG: &[u8] = include_bytes!("../tests/pictures/blue.png");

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
        assert_eq!(extension(JPEG), Some("jpg"));
        assert_eq!(extension(PNG), Some("png"));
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
        assert_eq!(file, kept.join(kept_as("bmp")));
        assert_eq!(fs::read(&file).unwrap(), bitmap());
        // A later restore replaces the picture it saved before.
        let mut other = bitmap();
        *other.last_mut().unwrap() = 1;
        assert_eq!(save(&other, &kept).unwrap(), file);
        assert_eq!(fs::read(&file).unwrap(), other);
        assert_eq!(
            fs::read_dir(&kept).unwrap().count(),
            1,
            "nothing half written is left"
        );
    }

    #[test]
    fn windows_own_copy_stands_in_for_a_picture_that_cannot_be_carried() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let file = folder.path().join(name);
            fs::write(&file, bytes).unwrap();
            file
        };
        // A kind this app does not know, one that is gone, and one too large.
        let other_kind = file("holiday.heic", b"\0\0\0 ftypheic");
        let gone = folder.path().join("deleted.jpg");
        let large = file(
            "huge.bmp",
            &[b"BM".as_slice(), &vec![0; MAX_PICTURE as usize]].concat(),
        );
        let copy = file("TranscodedWallpaper", &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);
        for chosen in [&other_kind, &gone, &large] {
            let picture = first_usable(&[chosen.clone(), copy.clone()]).unwrap();
            assert_eq!(picture, fs::read(&copy).unwrap(), "{}", chosen.display());
        }
        // The file the user chose is carried itself when it can be.
        let chosen = file("beach.png", b"\x89PNG\r\n\x1a\n....");
        assert_eq!(
            first_usable(&[chosen.clone(), copy]).unwrap(),
            fs::read(chosen).unwrap()
        );
        // With neither, it is an error to tell the user, not a silent nothing.
        assert!(first_usable(&[other_kind, gone]).is_err());
    }

    #[test]
    fn a_picture_of_another_kind_from_an_earlier_restore_is_removed_once_a_new_one_shows() {
        let folder = tempfile::tempdir().unwrap();
        let earlier = save(&bitmap(), folder.path()).unwrap();
        let other = folder.path().join("holiday.jpg");
        fs::write(&other, JPEG).unwrap();
        let shown = save(JPEG, folder.path()).unwrap();
        assert!(
            earlier.exists(),
            "kept until Windows shows the new one: it may be the one showing"
        );
        remove_earlier(&shown);
        assert!(!earlier.exists());
        assert_eq!(fs::read(&shown).unwrap(), JPEG);
        assert!(
            other.exists(),
            "a file that is not this app's is not touched"
        );
    }

    /// Reads this PC's desktop picture; changes nothing.
    #[cfg(windows)]
    #[test]
    fn this_pcs_desktop_picture_is_read_if_it_has_one() {
        if let Ok(Some(picture)) = capture() {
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
        // A photograph is a JPEG, and Windows shows a copy of its own making
        // of one: what it then reports has to be the file it was given all
        // the same, for each kind.
        for picture in [bitmap(), JPEG.to_vec(), PNG.to_vec()] {
            let kind = extension(&picture).unwrap();
            carry(&picture, folder.path()).unwrap_or_else(|error| panic!("{kind}: {error}"));
            let shown = migrasoft_winfs::user_preferences::desktop_picture()
                .unwrap()
                .expect("the desktop now has a picture");
            assert_eq!(shown, folder.path().join(kept_as(kind)));
            assert_eq!(capture().unwrap().unwrap(), picture, "{kind}");
            assert_eq!(
                fs::read_dir(folder.path()).unwrap().count(),
                1,
                "the picture shown before is removed"
            );
        }
    }
}
