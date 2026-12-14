//! Fixed-size broker payload for read-only NTFS change-journal availability.
use crate::{
    usn::{self, Journal},
    volume::{self, VolumeLocation},
};
use std::{fs::File, io, path::Path};

pub(crate) const SCOPE_BYTES: usize = 44;
pub(crate) const RESULT_BYTES: usize = 56;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalScope {
    bytes: [u8; SCOPE_BYTES],
}

fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or unavailable local NTFS volume",
    )
}

impl JournalScope {
    pub(crate) fn from_bytes(bytes: [u8; SCOPE_BYTES]) -> io::Result<Self> {
        if !bytes[0].is_ascii_uppercase()
            || bytes[1..4] != [0; 3]
            || !bytes[8..].iter().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    *b == b'-'
                } else {
                    b.is_ascii_digit() || (b'a'..=b'f').contains(b)
                }
            })
        {
            return Err(bad());
        }
        Ok(Self { bytes })
    }

    pub(crate) fn bytes(&self) -> &[u8; SCOPE_BYTES] {
        &self.bytes
    }
    pub fn drive(&self) -> char {
        char::from(self.bytes[0])
    }
    pub fn serial(&self) -> u32 {
        u32::from_le_bytes([self.bytes[4], self.bytes[5], self.bytes[6], self.bytes[7]])
    }
    pub fn volume_guid(&self) -> String {
        let guid: String = self.bytes[8..].iter().copied().map(char::from).collect();
        format!(r"\\?\Volume{{{guid}}}\")
    }

    pub fn observe(drive: char) -> io::Result<Self> {
        observe(drive).map(|(scope, _, _)| scope)
    }

    pub(crate) fn query(&self) -> io::Result<Journal> {
        let (observed, location, _root) = observe(self.drive())?;
        if &observed != self {
            return Err(bad());
        }
        // Open the exact verified volume GUID, not a caller-controlled device path.
        let volume = usn::open_volume(&location)?;
        let result = usn::query(&volume)?;
        if Self::observe(self.drive())? != *self {
            return Err(bad());
        }
        Ok(result)
    }
}

fn observe(drive: char) -> io::Result<(JournalScope, VolumeLocation, File)> {
    if !drive.is_ascii_uppercase() {
        return Err(bad());
    }
    let path = format!("{drive}:\\");
    let root = crate::open_directory_guard(Path::new(&path))?;
    let location = volume::directory_volume(&root)?;
    if location.drive_type != 3
        || !location.relative.is_empty()
        || !location.filesystem.eq_ignore_ascii_case("NTFS")
    {
        return Err(bad());
    }
    let guid = location
        .guid_root
        .strip_prefix(r"\\?\Volume{")
        .and_then(|s| s.strip_suffix("}\\"))
        .ok_or_else(bad)?;
    let mut bytes = [0; SCOPE_BYTES];
    bytes[0] = drive as u8;
    bytes[4..8].copy_from_slice(&location.serial.to_le_bytes());
    bytes[8..]
        .get_mut(..guid.len())
        .filter(|target| target.len() == 36)
        .ok_or_else(bad)?
        .copy_from_slice(guid.as_bytes());
    Ok((JournalScope::from_bytes(bytes)?, location, root))
}

pub(crate) fn encode(journal: &Journal) -> [u8; RESULT_BYTES] {
    let mut result = [0; RESULT_BYTES];
    for (target, value) in result.as_chunks_mut::<8>().0.iter_mut().zip([
        journal.id,
        journal.first,
        journal.next,
        journal.lowest_valid,
        journal.maximum,
        journal.maximum_size,
        journal.allocation_delta,
    ]) {
        target.copy_from_slice(&value.to_le_bytes());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_and_result_are_bounded_and_canonical() {
        let mut bytes = [0; SCOPE_BYTES];
        bytes[0] = b'C';
        bytes[4] = 1;
        bytes[8..].copy_from_slice(b"abcdef12-1234-1234-1234-123456789abc");
        let scope = JournalScope::from_bytes(bytes).unwrap();
        assert_eq!(scope.drive(), 'C');
        assert_eq!(scope.serial(), 1);
        assert_eq!(
            scope.volume_guid(),
            r"\\?\Volume{abcdef12-1234-1234-1234-123456789abc}\"
        );
        for (index, invalid) in [(0, b'c'), (3, 1), (9, b'G'), (16, b':')] {
            let mut altered = bytes;
            altered[index] = invalid;
            assert!(JournalScope::from_bytes(altered).is_err());
        }
        let journal = Journal {
            id: 1,
            first: 0,
            next: 14,
            lowest_valid: 0,
            maximum: 63,
            maximum_size: 64,
            allocation_delta: 4,
        };
        assert_eq!(usn::parse_query(&encode(&journal)).unwrap(), journal);
    }
}
