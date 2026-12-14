//! Narrow native, read-only Win32 file metadata boundary. Never elevates or writes ACLs.
#![deny(unsafe_op_in_unsafe_fn)]
use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub name: String,
    pub size: u64,
    pub allocated: u64,
}
const HEADER: usize = 24;
const MAX_BUFFER: usize = 1024 * 1024;
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or unsupported native stream information",
    )
}

/// Parse FILE_STREAM_INFO's bounded, little-endian record chain. Last record may have
/// unused trailing capacity because GetFileInformationByHandleEx returns no byte count.
/// Names are strictly Unicode; malformed/ambiguous records fail closed.
pub fn parse_streams(bytes: &[u8]) -> io::Result<Vec<Stream>> {
    if bytes.len() < HEADER || bytes.len() > MAX_BUFFER {
        return Err(invalid());
    }
    let mut at = 0usize;
    let mut out = Vec::new();
    let mut names = std::collections::HashSet::new();
    loop {
        let b = bytes.get(at..).ok_or_else(invalid)?;
        if b.len() < HEADER || out.len() >= 4096 {
            return Err(invalid());
        }
        let next = u32::from_le_bytes(b[0..4].try_into().map_err(|_| invalid())?) as usize;
        let n = u32::from_le_bytes(b[4..8].try_into().map_err(|_| invalid())?) as usize;
        let size = i64::from_le_bytes(b[8..16].try_into().map_err(|_| invalid())?);
        let allocated = i64::from_le_bytes(b[16..24].try_into().map_err(|_| invalid())?);
        let end = HEADER.checked_add(n).ok_or_else(invalid)?;
        if n == 0 || !n.is_multiple_of(2) || end > b.len() || size < 0 || allocated < 0 {
            return Err(invalid());
        }
        if next != 0
            && (!next.is_multiple_of(8) || next < end || next > b.len().saturating_sub(HEADER))
        {
            return Err(invalid());
        }
        let utf16: Vec<_> = b[HEADER..end]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect();
        let name = String::from_utf16(&utf16).map_err(|_| invalid())?;
        // FILE_STREAM_INFO names include the type suffix. Reject an unknown form rather
        // than mistaking it for the unnamed data stream. Do not use names as paths.
        if !name.starts_with(':') || name.contains('\0') || !names.insert(name.to_uppercase()) {
            return Err(invalid());
        }
        out.push(Stream {
            name,
            size: size as u64,
            allocated: allocated as u64,
        });
        if next == 0 {
            return Ok(out);
        }
        at = at.checked_add(next).ok_or_else(invalid)?;
    }
}

/// Reject FILETIME sentinel values and values outside signed NT time range.
pub fn valid_filetime(value: u64) -> bool {
    value > 0 && value <= i64::MAX as u64
}

/// Basic DOS flags plus not-content-indexed; other NTFS semantics are not writable here.
pub const BASIC_ATTRIBUTE_MASK: u32 = 0x2027;
pub fn valid_basic_attributes(value: u32) -> bool {
    value & !BASIC_ATTRIBUTE_MASK == 0
}

pub fn has_extra_streams(streams: &[Stream]) -> bool {
    streams
        .iter()
        .any(|s| !s.name.eq_ignore_ascii_case("::$DATA"))
}

#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::{
    FileIdentity, clear_inherited_stream_compression, discard_owned_stage, inspect, open_content,
    open_destination_creation_guard, open_directory_guard, open_directory_list_guard,
    open_exclusive_content, open_metadata, open_repository_publication_guard, publish_flushed_file,
    publish_owned_stage, restore_sparse_ranges, restore_sparse_ranges_owned, security_descriptor,
    security_sddl, set_basic_metadata, set_basic_metadata_with_streams, set_basic_times,
    set_basic_times_with_streams, set_directory_compression_owned, set_file_compression,
    set_file_compression_owned, set_linked_basic_metadata, sparse_ranges,
};

/// Deterministic generator for the parser robustness tests: no dependency, and the same inputs on every run.
/// Other crates reach it from their tests through the `test-support` feature; it is not part of the product API.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod fuzz {
    pub struct Rng(u64);
    impl Rng {
        pub fn new(seed: u64) -> Self {
            Rng(seed | 1)
        }
        pub fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        pub fn below(&mut self, n: usize) -> usize {
            (self.next_u64() % n as u64) as usize
        }
        pub fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.next_u64() as u8).collect()
        }
        /// A few random edits of a valid input: bit flip, overwrite, insert, delete, truncate or an extreme 32-bit field.
        pub fn mutate(&mut self, valid: &[u8]) -> Vec<u8> {
            let mut v = valid.to_vec();
            for _ in 0..=self.below(4) {
                if v.is_empty() {
                    v.push(self.next_u64() as u8);
                    continue;
                }
                let at = self.below(v.len());
                match self.below(6) {
                    0 => v[at] ^= 1u8 << self.below(8),
                    1 => v[at] = self.next_u64() as u8,
                    2 => v.insert(at, self.next_u64() as u8),
                    3 => {
                        v.remove(at);
                    }
                    4 => v.truncate(at),
                    _ => {
                        let word = [0u32, 1, 7, 8, 0xffff, i32::MAX as u32, u32::MAX]
                            [self.below(7)]
                        .to_le_bytes();
                        for (k, byte) in word.iter().enumerate() {
                            if let Some(slot) = v.get_mut(at + k) {
                                *slot = *byte;
                            }
                        }
                    }
                }
            }
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(name: &str, next: u32, size: i64) -> Vec<u8> {
        let words: Vec<_> = name.encode_utf16().collect();
        let mut b = Vec::new();
        b.extend(next.to_le_bytes());
        b.extend(((words.len() * 2) as u32).to_le_bytes());
        b.extend(size.to_le_bytes());
        b.extend(4096i64.to_le_bytes());
        for w in words {
            b.extend(w.to_le_bytes());
        }
        if next != 0 {
            b.resize(next as usize, 0);
        }
        b
    }
    #[test]
    fn unnamed_only() {
        let s = parse_streams(&record("::$DATA", 0, 12)).unwrap();
        assert_eq!(s[0].size, 12);
        assert!(!has_extra_streams(&s));
    }
    #[test]
    fn multi_stream() {
        let mut b = record("::$DATA", 40, 12);
        b.extend(record(":Zone.Identifier:$DATA", 0, 7));
        let s = parse_streams(&b).unwrap();
        assert_eq!(s.len(), 2);
        assert!(has_extra_streams(&s));
    }
    #[test]
    fn unknown_stream_type_is_not_ignored() {
        assert!(has_extra_streams(
            &parse_streams(&record(":other:$UNKNOWN", 0, 0)).unwrap()
        ));
    }
    #[test]
    fn invalid_offsets() {
        for next in [1u32, 24, 32, 48, 0xfffffff8] {
            let mut b = record("::$DATA", 0, 3);
            b[..4].copy_from_slice(&next.to_le_bytes());
            assert!(parse_streams(&b).is_err());
        }
    }
    #[test]
    fn malformed_names_and_sizes() {
        for n in ["", "x", ":a\0b:$DATA"] {
            assert!(parse_streams(&record(n, 0, 1)).is_err());
        }
        assert!(parse_streams(&record("::$DATA", 0, -1)).is_err());
        let mut b = record("::$DATA", 0, 1);
        b[4..8].copy_from_slice(&3u32.to_le_bytes());
        assert!(parse_streams(&b).is_err());
    }
    #[test]
    fn duplicate_names() {
        let mut b = record("::$DATA", 40, 1);
        b.extend(record("::$data", 0, 1));
        assert!(parse_streams(&b).is_err());
    }
    #[test]
    fn arbitrary_and_mutated_stream_buffers_never_panic() {
        let mut multi = record("::$DATA", 40, 12);
        multi.extend(record(":Zone.Identifier:$DATA", 0, 7));
        let seeds = [record("::$DATA", 0, 12), multi];
        let mut rng = crate::fuzz::Rng::new(0x5eed);
        let (mut accepted, mut rejected) = (0, 0);
        for i in 0..40_000 {
            let input = if i % 5 == 0 {
                let n = rng.below(120);
                rng.bytes(n)
            } else {
                rng.mutate(&seeds[i % seeds.len()])
            };
            match parse_streams(&input) {
                Ok(streams) => {
                    accepted += 1;
                    assert!(!streams.is_empty() && streams.len() <= 4096);
                    let mut seen = std::collections::HashSet::new();
                    for s in &streams {
                        assert!(s.name.starts_with(':') && !s.name.contains('\0'));
                        assert!(
                            seen.insert(s.name.to_uppercase()),
                            "duplicate stream name accepted"
                        );
                    }
                }
                Err(_) => rejected += 1,
            }
        }
        // A run that never reaches both outcomes would not test anything.
        assert!(
            accepted > 100 && rejected > 100,
            "accepted {accepted}, rejected {rejected}"
        );
    }
    #[test]
    fn buffer_and_stream_count_limits_are_exact() {
        let mut exact = record("::$DATA", 0, 1);
        exact.resize(MAX_BUFFER, 0);
        assert!(
            parse_streams(&exact).is_ok(),
            "a buffer of exactly MAX_BUFFER bytes is accepted"
        );
        exact.push(0);
        assert!(parse_streams(&exact).is_err(), "one byte more is refused");
        let chain = |count: usize| -> Vec<u8> {
            let mut b = Vec::new();
            for i in 0..count {
                let name = format!(":s{i}:$DATA");
                let padded = (24 + name.encode_utf16().count() * 2).next_multiple_of(8) as u32;
                b.extend(record(&name, if i + 1 == count { 0 } else { padded }, 1));
            }
            b
        };
        assert_eq!(parse_streams(&chain(4096)).unwrap().len(), 4096);
        assert!(parse_streams(&chain(4097)).is_err());
    }
    #[test]
    fn next_offset_must_be_aligned() {
        let mut aligned = record("::$DATA", 40, 1);
        aligned.extend(record(":b:$DATA", 0, 1));
        assert_eq!(parse_streams(&aligned).unwrap().len(), 2);
        // A complete second record at an offset that is not a multiple of 8 must still be refused.
        let mut misaligned = record("::$DATA", 44, 1);
        misaligned.extend(record(":b:$DATA", 0, 1));
        assert!(parse_streams(&misaligned).is_err());
    }
    #[test]
    fn filetime_and_attribute_validators_have_exact_bounds() {
        assert!(!valid_filetime(0) && valid_filetime(1) && valid_filetime(i64::MAX as u64));
        assert!(!valid_filetime(i64::MAX as u64 + 1) && !valid_filetime(u64::MAX));
        assert!(valid_basic_attributes(0) && valid_basic_attributes(BASIC_ATTRIBUTE_MASK));
        for bit in [0x10, 0x40, 0x80, 0x400, 0x800, 0x8000_0000] {
            assert!(
                !valid_basic_attributes(bit),
                "{bit:#x} is not a basic attribute"
            );
        }
    }
    #[test]
    fn every_truncated_prefix() {
        let b = record(":file:$DATA", 0, 2);
        for i in 0..b.len() {
            assert!(parse_streams(&b[..i]).is_err());
        }
    }
}

#[cfg(windows)]
mod token;
#[cfg(windows)]
pub use token::{CurrentIdentity, Privilege, TokenReport, current_identity, inspect_current_token};

#[cfg(windows)]
pub mod broker;
#[cfg(windows)]
mod broker_journal;

#[cfg(windows)]
mod known_folders;
#[cfg(windows)]
pub use known_folders::{known_folder, local_drive};

/// Compare the exact named stream set (names and logical sizes, not allocation).
pub fn match_named_streams(observed: &[Stream], expected: &[(String, u64)]) -> bool {
    let actual: std::collections::BTreeMap<_, _> = observed
        .iter()
        .filter(|s| !s.name.eq_ignore_ascii_case("::$DATA"))
        .map(|s| (s.name.to_ascii_uppercase(), s.size))
        .collect();
    let wanted: std::collections::BTreeMap<_, _> = expected
        .iter()
        .map(|(n, l)| (n.to_ascii_uppercase(), *l))
        .collect();
    actual == wanted && wanted.len() == expected.len()
}

#[cfg(windows)]
mod msi;
#[cfg(windows)]
pub use msi::{MsiIdentity, embedded_media_only, inspect_msi, installed_version, product_state};

#[cfg(windows)]
mod trust;
#[cfg(windows)]
pub use trust::offline_trust;
#[cfg(windows)]
mod system_path;
#[cfg(windows)]
pub use system_path::{msiexec_executable, powershell_executable, wsl_executable};

#[cfg(windows)]
pub mod network;

pub mod usn;

#[cfg(windows)]
mod private_restore;
#[cfg(windows)]
pub use private_restore::{
    create_private_recovery_directory, create_private_recovery_file,
    create_protected_recovery_directory, create_protected_recovery_file,
};
#[cfg(windows)]
pub use token::current_primary_group;

pub mod drives;
pub mod elevate;
pub mod snapshot;
pub mod volume;

#[cfg(all(feature = "broker-transport-lab", any(windows, test)))]
mod broker_review_paths;
#[cfg(all(windows, feature = "broker-transport-lab"))]
pub use broker_review_paths::{ReviewFileId, ReviewPaths};

#[cfg(windows)]
mod process;
#[cfg(windows)]
pub use process::vscode_running;

#[cfg(windows)]
pub mod user_preferences;
