//! Fixed-size path and identity claims for the disposable VSS broker lab.
use std::io;

const MAX_PATH_BYTES: usize = 512;
const HEADER_BYTES: usize = 6;
const IDENTITY_OFFSET: usize = HEADER_BYTES + 2 * MAX_PATH_BYTES;
const IDENTITY_BYTES: usize = 12;
pub(crate) const PATH_REVIEW_BYTES: usize = IDENTITY_OFFSET + 3 * IDENTITY_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewFileId {
    pub volume_serial: u32,
    pub file_index: u64,
}

pub struct ReviewPaths {
    bytes: [u8; PATH_REVIEW_BYTES],
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid snapshot lab path review",
    )
}

fn valid_path(path: &str) -> bool {
    let dos = path.strip_prefix(r"\\?\").unwrap_or(path);
    let bytes = dos.as_bytes();
    bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..3] == *b":\\"
        && dos[3..].split('\\').all(|component| {
            !component.is_empty()
                && component != "."
                && component != ".."
                && !component
                    .chars()
                    .any(|c| c.is_control() || "/:\"<>|?*".contains(c))
        })
}

impl ReviewPaths {
    pub fn new(
        source: &str,
        repository: &str,
        entries: usize,
        identities: [ReviewFileId; 3],
    ) -> io::Result<Self> {
        let [root, fixture, destination] = identities;
        if entries != 2
            || root.volume_serial != fixture.volume_serial
            || root.volume_serial == destination.volume_serial
            || root.file_index == fixture.file_index
            || source.len() > MAX_PATH_BYTES
            || repository.len() > MAX_PATH_BYTES
            || !valid_path(source)
            || !valid_path(repository)
        {
            return Err(invalid());
        }
        let mut bytes = [0; PATH_REVIEW_BYTES];
        bytes[..2].copy_from_slice(&(source.len() as u16).to_le_bytes());
        bytes[2..4].copy_from_slice(&(repository.len() as u16).to_le_bytes());
        bytes[4..6].copy_from_slice(&(entries as u16).to_le_bytes());
        bytes[HEADER_BYTES..HEADER_BYTES + source.len()].copy_from_slice(source.as_bytes());
        let destination_start = HEADER_BYTES + MAX_PATH_BYTES;
        bytes[destination_start..destination_start + repository.len()]
            .copy_from_slice(repository.as_bytes());
        for (record, id) in bytes[IDENTITY_OFFSET..]
            .chunks_exact_mut(IDENTITY_BYTES)
            .zip(identities)
        {
            record[..4].copy_from_slice(&id.volume_serial.to_le_bytes());
            record[4..].copy_from_slice(&id.file_index.to_le_bytes());
        }
        let paths = Self { bytes };
        paths.dialog_text(false, false)?;
        paths.dialog_text(true, true)?;
        Ok(paths)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; PATH_REVIEW_BYTES] {
        &self.bytes
    }

    pub(crate) fn from_bytes(bytes: [u8; PATH_REVIEW_BYTES]) -> io::Result<Self> {
        let received = Self { bytes };
        let (source, repository, entries) = received.fields()?;
        let canonical = Self::new(source, repository, entries, received.identities())?;
        if canonical.bytes != bytes {
            return Err(invalid());
        }
        Ok(received)
    }

    pub(crate) fn fields(&self) -> io::Result<(&str, &str, usize)> {
        let length = |at| usize::from(u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]]));
        let decode = |offset, len| {
            if len > MAX_PATH_BYTES {
                return Err(invalid());
            }
            std::str::from_utf8(&self.bytes[offset..offset + len]).map_err(|_| invalid())
        };
        Ok((
            decode(HEADER_BYTES, length(0))?,
            decode(HEADER_BYTES + MAX_PATH_BYTES, length(2))?,
            length(4),
        ))
    }

    pub(crate) fn identities(&self) -> [ReviewFileId; 3] {
        std::array::from_fn(|index| {
            let offset = IDENTITY_OFFSET + index * IDENTITY_BYTES;
            let entry = &self.bytes[offset..offset + IDENTITY_BYTES];
            ReviewFileId {
                volume_serial: u32::from_le_bytes(
                    entry[..4].try_into().expect("fixed volume field"),
                ),
                file_index: u64::from_le_bytes(entry[4..].try_into().expect("fixed index field")),
            }
        })
    }

    pub(crate) fn dialog_text(&self, shadow: bool, capture: bool) -> io::Result<String> {
        let (source, repository, entries) = self.fields()?;
        let operation = if capture {
            "Also create a transient VSS snapshot of the source volume and read a new synthetic fixture with your token. After snapshot cleanup the caller will publish and verify one disposable generation."
        } else if shadow {
            "Also create a transient VSS snapshot of the source volume, read only a new synthetic fixture with your token, and remove the snapshot."
        } else {
            "No snapshot will be created."
        };
        let text = format!(
            concat!(
                "Review the paths reported by the disposable lab caller.\n\n",
                "Source: \"{}\"\nExisting repository: \"{}\"\nObserved source entries: {}\n\n",
                "Allow the worker to check the fixture using the requesting account’s limited token?\n",
                "The caller may then briefly take the repository writer lock. {}"
            ),
            source.escape_default(),
            repository.escape_default(),
            entries,
            operation,
        );
        if text.len() > 2048 {
            return Err(invalid());
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: [ReviewFileId; 3] = [
        ReviewFileId {
            volume_serial: 10,
            file_index: 1,
        },
        ReviewFileId {
            volume_serial: 10,
            file_index: 2,
        },
        ReviewFileId {
            volume_serial: 20,
            file_index: 1,
        },
    ];

    #[test]
    fn canonical_frame_and_fixed_dialog() {
        let source = "\\\\?\\C:\\fixture\\\u{202e}name";
        let repository = r"D:\lab\repo";
        let paths = ReviewPaths::new(source, repository, 2, IDS).unwrap();
        let decoded = ReviewPaths::from_bytes(*paths.as_bytes()).unwrap();
        let text = decoded.dialog_text(false, false).unwrap();
        assert_eq!(decoded.fields().unwrap(), (source, repository, 2));
        assert_eq!(decoded.identities(), IDS);
        assert!(text.contains(r"\u{202e}name"));
        assert!(!text.contains('\u{202e}'));
        assert!(text.contains("Observed source entries: 2"));
        assert!(text.contains("No snapshot will be created."));
        assert!(
            decoded
                .dialog_text(true, false)
                .unwrap()
                .contains("create a transient VSS snapshot")
        );
        assert!(
            decoded
                .dialog_text(true, true)
                .unwrap()
                .contains("publish and verify one disposable generation")
        );
    }

    #[test]
    fn refuses_invalid_shapes_and_padding() {
        for path in [
            r"C:\",
            r"C:\lab\..",
            r"\\server\lab",
            "C:\\lab\nRepository",
            r"C:\lab:file",
        ] {
            assert!(ReviewPaths::new(path, r"D:\repo", 2, IDS).is_err());
        }
        let paths = ReviewPaths::new(r"C:\source", r"D:\repo", 2, IDS).unwrap();
        for (index, value) in [
            (1, u8::MAX),
            (4, 0),
            (HEADER_BYTES + 3, u8::MAX),
            (IDENTITY_OFFSET - 1, 1),
            (IDENTITY_OFFSET + IDENTITY_BYTES, 1),
        ] {
            let mut damaged = *paths.as_bytes();
            damaged[index] = value;
            assert!(ReviewPaths::from_bytes(damaged).is_err());
        }
    }
}
