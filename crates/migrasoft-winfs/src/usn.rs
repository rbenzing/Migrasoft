//! Read-only NTFS journal contracts. Records are observations, never proof of
//! backup completeness. No journal creation, deletion, or configuration.
use std::io;
const MAX_BUFFER: usize = 1024 * 1024;
fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or unsupported USN journal data",
    )
}
fn take<const N: usize>(b: &[u8], i: usize) -> io::Result<[u8; N]> {
    b.get(i..i.checked_add(N).ok_or_else(bad)?)
        .ok_or_else(bad)?
        .try_into()
        .map_err(|_| bad())
}
fn u16at(b: &[u8], i: usize) -> io::Result<u16> {
    Ok(u16::from_le_bytes(take(b, i)?))
}
fn u32at(b: &[u8], i: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(take(b, i)?))
}
fn u64at(b: &[u8], i: usize) -> io::Result<u64> {
    Ok(u64::from_le_bytes(take(b, i)?))
}
fn usnat(b: &[u8], i: usize) -> io::Result<u64> {
    let n = u64at(b, i)?;
    if n > i64::MAX as u64 {
        Err(bad())
    } else {
        Ok(n)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Journal {
    pub id: u64,
    pub first: u64,
    pub next: u64,
    pub lowest_valid: u64,
    pub maximum: u64,
    pub maximum_size: u64,
    pub allocation_delta: u64,
}
impl Journal {
    pub fn contains(&self, cursor: u64) -> bool {
        self.first.max(self.lowest_valid) <= cursor && cursor <= self.next
    }
}
pub fn parse_query(b: &[u8]) -> io::Result<Journal> {
    if b.len() < 56 || b.len() > MAX_BUFFER {
        return Err(bad());
    }
    let j = Journal {
        id: u64at(b, 0)?,
        first: usnat(b, 8)?,
        next: usnat(b, 16)?,
        lowest_valid: usnat(b, 24)?,
        maximum: usnat(b, 32)?,
        maximum_size: u64at(b, 40)?,
        allocation_delta: u64at(b, 48)?,
    };
    if j.first > j.next
        || j.lowest_valid > j.next
        || j.next > j.maximum
        || j.maximum_size == 0
        || j.allocation_delta == 0
    {
        return Err(bad());
    }
    Ok(j)
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub file_id: u64,
    pub parent_id: u64,
    pub usn: u64,
    pub reason: u32,
    pub attributes: u32,
    pub name: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub next: u64,
    pub records: Vec<Record>,
}
/// Parse a single returned READ_USN_JOURNAL buffer. Only V2. Unknown versions,
/// malformed UTF-16, bad lengths or non-monotonic cursors force full reconciliation.
/// Names are observations only; never use them as filesystem paths.
pub fn parse_page(b: &[u8], start: u64) -> io::Result<Page> {
    if b.len() < 8 || b.len() > MAX_BUFFER {
        return Err(bad());
    }
    let next = usnat(b, 0)?;
    if next < start {
        return Err(bad());
    }
    let mut at = 8;
    let mut records = Vec::new();
    let mut previous = None;
    while at < b.len() {
        let r = &b[at..];
        if r.len() < 60 || records.len() >= 16384 {
            return Err(bad());
        }
        let len = u32at(r, 0)? as usize;
        if len < 60
            || !len.is_multiple_of(8)
            || len > r.len()
            || u16at(r, 4)? != 2
            || u16at(r, 6)? != 0
        {
            return Err(bad());
        }
        let r = &r[..len];
        let n = u16at(r, 56)? as usize;
        let off = u16at(r, 58)? as usize;
        if n == 0
            || !n.is_multiple_of(2)
            || off < 60
            || !off.is_multiple_of(2)
            || off.checked_add(n).ok_or_else(bad)? > len
        {
            return Err(bad());
        }
        let usn = usnat(r, 24)?;
        if usn < start || usn >= next || previous.is_some_and(|p| usn <= p) {
            return Err(bad());
        }
        previous = Some(usn);
        let words: Vec<u16> = r[off..off + n]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| u16::from_le_bytes(*x))
            .collect();
        let name = String::from_utf16(&words).map_err(|_| bad())?;
        if name.contains('\0') {
            return Err(bad());
        }
        records.push(Record {
            file_id: u64at(r, 8)?,
            parent_id: u64at(r, 16)?,
            usn,
            reason: u32at(r, 40)?,
            attributes: u32at(r, 52)?,
            name,
        });
        at += len;
    }
    Ok(Page { next, records })
}
/// Parse the file-scoped V2 record. Its timestamp, reason and source fields
/// are unspecified for this request and are deliberately ignored.
#[cfg(any(windows, test))]
fn file_marker(bytes: &[u8]) -> io::Result<(u64, u64)> {
    if bytes.len() < 60
        || bytes.len() > 1024
        || u32at(bytes, 0)? as usize != bytes.len()
        || !bytes.len().is_multiple_of(8)
        || u16at(bytes, 4)? != 2
        || u16at(bytes, 6)? != 0
    {
        return Err(bad());
    }
    let offset = usize::from(u16at(bytes, 58)?);
    let length = usize::from(u16at(bytes, 56)?);
    if offset < 60
        || offset % 2 != 0
        || length == 0
        || length % 2 != 0
        || offset + length > bytes.len()
    {
        return Err(bad());
    }
    let marker = usnat(bytes, 24)?;
    if marker == 0 {
        return Err(bad());
    }
    Ok((u64at(bytes, 8)?, marker))
}
#[cfg(windows)]
mod native {
    use super::*;
    use std::{
        ffi::c_void,
        fs::{File, OpenOptions},
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        ptr,
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn DeviceIoControl(
            device: *mut c_void,
            code: u32,
            input: *const c_void,
            input_size: u32,
            output: *mut c_void,
            output_size: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
    }
    const QUERY: u32 = 0x000900f4;
    const READ: u32 = 0x000900bb;
    // Only a local drive letter, never an arbitrary device name or remote volume.
    pub fn open(drive: char) -> io::Result<File> {
        if !drive.is_ascii_alphabetic() {
            return Err(bad());
        }
        let root = format!("{}:\\", drive.to_ascii_uppercase());
        if !crate::local_drive(&root) {
            return Err(bad());
        }
        OpenOptions::new()
            .access_mode(0x80000000)
            .share_mode(7)
            .open(format!(r"\\.\{}:", drive.to_ascii_uppercase()))
    }
    fn ioctl(file: &File, code: u32, input: &[u8], capacity: usize) -> io::Result<Vec<u8>> {
        let mut out = vec![0u64; capacity / 8];
        let mut returned = 0u32;
        // SAFETY: synchronous live owned handle, initialized aligned output and valid input byte range.
        let result = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                code,
                if input.is_empty() {
                    ptr::null()
                } else {
                    input.as_ptr().cast()
                },
                input.len() as u32,
                out.as_mut_ptr().cast(),
                capacity as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        if returned as usize > capacity {
            return Err(bad());
        }
        Ok(
            unsafe { std::slice::from_raw_parts(out.as_ptr().cast::<u8>(), returned as usize) }
                .to_vec(),
        )
    }
    pub fn open_volume(volume: &crate::volume::VolumeLocation) -> io::Result<File> {
        if volume.drive_type != 3 || !volume.filesystem.eq_ignore_ascii_case("NTFS") {
            return Err(bad());
        }
        let device = volume.guid_root.strip_suffix('\\').ok_or_else(bad)?;
        let guid = device
            .strip_prefix(r"\\?\Volume{")
            .and_then(|value| value.strip_suffix('}'))
            .ok_or_else(bad)?;
        if guid.len() != 36
            || !guid.bytes().enumerate().all(|(i, byte)| {
                if [8, 13, 18, 23].contains(&i) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            })
        {
            return Err(bad());
        }
        let access = |rights| {
            OpenOptions::new()
                .access_mode(rights)
                .share_mode(7)
                .open(device)
        };
        access(0)
            .and_then(|file| query(&file).map(|_| file))
            .or_else(|_| access(0x80000000))
    }

    pub fn query_file_marker(file: &File) -> io::Result<(u64, u64)> {
        const READ_FILE_USN_DATA: u32 = 0x0009_00eb;
        // Request V2 only. The file ID is compared to the same open handle by the caller.
        file_marker(&ioctl(file, READ_FILE_USN_DATA, &[2, 0, 2, 0], 1024)?)
    }
    pub fn query(file: &File) -> io::Result<Journal> {
        parse_query(&ioctl(file, QUERY, &[], 128)?)
    }
    pub fn read(file: &File, journal: u64, start: u64) -> io::Result<Page> {
        let before = query(file)?;
        if before.id != journal || !before.contains(start) {
            return Err(bad());
        }
        // READ_USN_JOURNAL_DATA_V0: start, all reasons, no close-only filter,
        // timeout zero, bytes-to-wait zero (do not wait for future changes), journal id.
        let mut input = [0u8; 40];
        input[..8].copy_from_slice(&start.to_le_bytes());
        input[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        input[32..40].copy_from_slice(&journal.to_le_bytes());
        let page = parse_page(&ioctl(file, READ, &input, MAX_BUFFER)?, start)?;
        let after = query(file)?;
        if after.id != journal || !after.contains(start) || page.next > after.next {
            return Err(bad());
        }
        Ok(page)
    }
}
#[cfg(windows)]
pub use native::{open, open_volume, query, query_file_marker, read};
#[cfg(test)]
mod tests {
    use super::*;
    fn query_bytes() -> Vec<u8> {
        [11u64, 10, 100, 20, 1000, 4096, 512]
            .iter()
            .flat_map(|n| n.to_le_bytes())
            .collect()
    }
    fn page() -> Vec<u8> {
        let mut b = vec![0; 72];
        b[..8].copy_from_slice(&30u64.to_le_bytes());
        let r = &mut b[8..];
        r[..4].copy_from_slice(&64u32.to_le_bytes());
        r[4..6].copy_from_slice(&2u16.to_le_bytes());
        r[8..16].copy_from_slice(&42u64.to_le_bytes());
        r[24..32].copy_from_slice(&20u64.to_le_bytes());
        r[56..58].copy_from_slice(&2u16.to_le_bytes());
        r[58..60].copy_from_slice(&60u16.to_le_bytes());
        r[60..62].copy_from_slice(&65u16.to_le_bytes());
        b
    }
    #[test]
    fn file_marker_refuses_zero_unknown_and_truncated_records() {
        let data = page();
        assert_eq!(file_marker(&data[8..]).unwrap(), (42, 20));
        assert!(file_marker(&data[8..71]).is_err());
        let mut record = data[8..].to_vec();
        record[24..32].fill(0);
        assert!(file_marker(&record).is_err());
        record[4] = 3;
        assert!(file_marker(&record).is_err());
    }
    #[test]
    fn query_uses_both_lower_bounds() {
        let j = parse_query(&query_bytes()).unwrap();
        assert!(!j.contains(19));
        assert!(j.contains(20));
        assert!(j.contains(100));
        assert!(!j.contains(101));
    }
    #[test]
    fn invalid_query_bounds() {
        let mut b = query_bytes();
        b[24..32].copy_from_slice(&101u64.to_le_bytes());
        assert!(parse_query(&b).is_err());
        assert!(parse_query(&b[..55]).is_err());
    }
    #[test]
    fn record_page() {
        let p = parse_page(&page(), 10).unwrap();
        assert_eq!(p.next, 30);
        assert_eq!(p.records[0].name, "A");
        assert_eq!(p.records[0].file_id, 42);
    }
    #[test]
    fn arbitrary_and_mutated_usn_buffers_never_panic() {
        let mut rng = crate::fuzz::Rng::new(0x75c0);
        let (mut pages, mut queries) = (0, 0);
        for i in 0..40_000 {
            let start = if i % 7 == 0 { rng.next_u64() } else { 10 };
            let input = if i % 5 == 0 {
                let n = rng.below(160);
                rng.bytes(n)
            } else {
                rng.mutate(&page())
            };
            if let Ok(p) = parse_page(&input, start) {
                pages += 1;
                assert!(p.next >= start);
                let mut previous = None;
                for r in &p.records {
                    assert!(r.usn >= start && r.usn < p.next);
                    assert!(previous.is_none_or(|v| r.usn > v));
                    assert!(!r.name.contains('\0'));
                    previous = Some(r.usn);
                }
            }
            let input = if i % 5 == 0 {
                let n = 48 + rng.below(40);
                rng.bytes(n)
            } else {
                rng.mutate(&query_bytes())
            };
            if let Ok(j) = parse_query(&input) {
                queries += 1;
                assert!(
                    j.first <= j.next
                        && j.lowest_valid <= j.next
                        && j.next <= j.maximum
                        && j.maximum_size > 0
                        && j.allocation_delta > 0
                );
            }
        }
        assert!(
            pages > 100 && queries > 100,
            "accepted {pages} pages and {queries} queries"
        );
    }
    /// One USN_RECORD_V2: `len` bytes in total, a name of `n` bytes at offset `off`.
    fn rec(usn: u64, len: usize, n: usize, off: usize, name: &[u16]) -> Vec<u8> {
        let mut r = vec![0u8; len];
        r[..4].copy_from_slice(&(len as u32).to_le_bytes());
        r[4..6].copy_from_slice(&2u16.to_le_bytes());
        r[8..16].copy_from_slice(&42u64.to_le_bytes());
        r[24..32].copy_from_slice(&usn.to_le_bytes());
        r[56..58].copy_from_slice(&(n as u16).to_le_bytes());
        r[58..60].copy_from_slice(&(off as u16).to_le_bytes());
        for (i, unit) in name.iter().enumerate() {
            if off + 2 * i + 2 <= len {
                r[off + 2 * i..off + 2 * i + 2].copy_from_slice(&unit.to_le_bytes());
            }
        }
        r
    }
    fn pg(next: u64, records: &[Vec<u8>]) -> Vec<u8> {
        let mut b = next.to_le_bytes().to_vec();
        for r in records {
            b.extend(r);
        }
        b
    }
    #[test]
    fn page_size_and_cursor_boundaries_are_exact() {
        let a = [0x41u16];
        assert!(parse_page(&[0u8; 7], 0).is_err());
        assert!(
            parse_page(&pg(10, &[]), 10).is_ok(),
            "an empty page whose cursor equals the start is valid"
        );
        assert!(parse_page(&pg(9, &[]), 10).is_err());
        // A record may be larger than its content, so one record can fill the buffer to exactly MAX_BUFFER.
        let fill = |total: usize| pg(30, &[rec(20, total - 8, 2, 60, &a)]);
        assert!(parse_page(&fill(MAX_BUFFER), 10).is_ok());
        assert!(parse_page(&fill(MAX_BUFFER + 8), 10).is_err());
    }
    #[test]
    fn record_length_and_name_bounds_are_exact() {
        let a = [0x41u16];
        assert_eq!(
            parse_page(&pg(30, &[rec(20, 64, 2, 60, &a)]), 10)
                .unwrap()
                .records[0]
                .name,
            "A"
        );
        // Each case breaks exactly one rule that a complete record would otherwise satisfy.
        assert!(
            parse_page(&pg(30, &[rec(20, 68, 2, 60, &a)]), 10).is_err(),
            "length not a multiple of 8"
        );
        assert!(
            parse_page(&pg(30, &[rec(20, 64, 0, 60, &[])]), 10).is_err(),
            "empty name"
        );
        assert!(
            parse_page(&pg(30, &[rec(20, 64, 3, 60, &a)]), 10).is_err(),
            "odd name length"
        );
        assert!(
            parse_page(&pg(30, &[rec(20, 64, 2, 58, &a)]), 10).is_err(),
            "name inside the fixed header"
        );
        assert!(
            parse_page(&pg(30, &[rec(20, 64, 2, 61, &a)]), 10).is_err(),
            "odd name offset"
        );
        assert!(
            parse_page(&pg(30, &[rec(20, 64, 6, 60, &[0x41, 0x42, 0x43])]), 10).is_err(),
            "name past the end of the record"
        );
        assert_eq!(
            parse_page(&pg(30, &[rec(20, 64, 4, 60, &[0x41, 0x42])]), 10)
                .unwrap()
                .records[0]
                .name,
            "AB",
            "name ending exactly at the record end"
        );
        assert_eq!(
            parse_page(&pg(30, &[rec(20, 72, 2, 62, &a)]), 10)
                .unwrap()
                .records[0]
                .name,
            "A",
            "name offset above the minimum"
        );
    }
    #[test]
    fn usn_values_must_increase_within_the_requested_range() {
        let a = [0x41u16];
        let b = [0x42u16];
        let two = parse_page(
            &pg(30, &[rec(20, 64, 2, 60, &a), rec(21, 64, 2, 60, &b)]),
            10,
        )
        .unwrap();
        assert_eq!(
            two.records
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["A", "B"],
            "every record of a page is parsed"
        );
        assert!(
            parse_page(
                &pg(30, &[rec(20, 64, 2, 60, &a), rec(20, 64, 2, 60, &b)]),
                10
            )
            .is_err(),
            "equal USN"
        );
        assert!(
            parse_page(
                &pg(30, &[rec(21, 64, 2, 60, &a), rec(20, 64, 2, 60, &b)]),
                10
            )
            .is_err(),
            "decreasing USN"
        );
        assert!(
            parse_page(&pg(30, &[rec(10, 64, 2, 60, &a)]), 10).is_ok(),
            "USN equal to the start is inside the range"
        );
        assert!(parse_page(&pg(30, &[rec(9, 64, 2, 60, &a)]), 10).is_err());
        assert!(
            parse_page(&pg(30, &[rec(30, 64, 2, 60, &a)]), 10).is_err(),
            "USN equal to the next cursor is outside it"
        );
    }
    #[test]
    fn query_limits_and_equal_cursors_are_exact() {
        // id, first, next, lowest_valid, maximum, maximum_size, allocation_delta
        let q = |v: [u64; 7]| v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
        assert!(
            parse_query(&q([1, 100, 100, 100, 100, 1, 1])).is_ok(),
            "all cursors may be equal"
        );
        assert!(
            parse_query(&q([1, 1, 2, 1, 1, 1, 1])).is_err(),
            "next beyond maximum"
        );
        assert!(
            parse_query(&q([1, 1, 2, 1, 3, 0, 1])).is_err(),
            "zero maximum size"
        );
        assert!(
            parse_query(&q([1, 1, 2, 1, 3, 1, 0])).is_err(),
            "zero allocation delta"
        );
        let mut big = q([1, 1, 2, 1, 3, 1, 1]);
        big.resize(MAX_BUFFER, 0);
        assert!(
            parse_query(&big).is_ok(),
            "a buffer of exactly MAX_BUFFER bytes is accepted"
        );
        big.push(0);
        assert!(parse_query(&big).is_err(), "one byte more is refused");
    }
    #[test]
    fn reject_truncated_record() {
        let b = page();
        for n in 9..b.len() {
            assert!(parse_page(&b[..n], 10).is_err());
        }
    }
    #[test]
    fn reject_unknown_version_and_offset() {
        let mut b = page();
        b[12] = 3;
        assert!(parse_page(&b, 10).is_err());
        let mut b = page();
        b[66] = 62;
        b[64] = 8;
        assert!(parse_page(&b, 10).is_err());
    }
    #[test]
    fn cursor_and_utf16_guards() {
        assert!(parse_page(&page(), 21).is_err());
        let mut b = page();
        b[68..70].copy_from_slice(&0xd800u16.to_le_bytes());
        assert!(parse_page(&b, 10).is_err());
        assert!(parse_page(&30u64.to_le_bytes(), 31).is_err());
    }
}

/// A bounded journal observation, never proof that filesystem data is unchanged.
/// Fence is the caller's previously observed journal NextUsn, not a snapshot fence.
#[derive(Debug, PartialEq, Eq)]
pub struct RangeSummary {
    pub start: u64,
    pub fence: u64,
    pub pages: usize,
    pub records: usize,
    pub distinct_file_ids: usize,
}
/// Accumulate a finite interval of pages. Discard records after the requested fence;
/// any discontinuity, malformed record sequence, or budget exhaustion returns error.
/// Do not use this summary to skip backup files or advance a persisted backup cursor.
pub fn observe_range(
    start: u64,
    fence: u64,
    mut fetch: impl FnMut(u64) -> io::Result<Page>,
) -> io::Result<RangeSummary> {
    if start > fence || fence > i64::MAX as u64 {
        return Err(bad());
    }
    let mut cursor = start;
    let mut pages = 0usize;
    let mut records = 0usize;
    let mut scanned = 0usize;
    let mut ids = std::collections::BTreeSet::new();
    while cursor < fence {
        if pages >= 128 {
            return Err(io::Error::other(
                "USN page budget exhausted; full reconciliation required",
            ));
        }
        let page = fetch(cursor)?;
        if page.next <= cursor || page.next > i64::MAX as u64 || page.records.len() > 16384 {
            return Err(bad());
        }
        pages += 1;
        scanned = scanned.checked_add(page.records.len()).ok_or_else(bad)?;
        if scanned > 100_000 {
            return Err(io::Error::other(
                "USN record budget exhausted; full reconciliation required",
            ));
        }
        let mut previous = None;
        for record in page.records {
            if record.usn < cursor
                || record.usn >= page.next
                || previous.is_some_and(|p| record.usn <= p)
            {
                return Err(bad());
            }
            previous = Some(record.usn);
            if record.usn < fence {
                records += 1;
                ids.insert(record.file_id);
            }
        }
        cursor = page.next;
    }
    Ok(RangeSummary {
        start,
        fence,
        pages,
        records,
        distinct_file_ids: ids.len(),
    })
}
/// Read a bounded live range and confirm journal identity and retained history again.
/// This is diagnostic only: no association with a VSS snapshot is established.
#[cfg(windows)]
pub fn observe_live_range(
    file: &std::fs::File,
    start: u64,
    fence: u64,
    journal: u64,
) -> io::Result<RangeSummary> {
    let before = query(file)?;
    if before.id != journal || !before.contains(start) || !before.contains(fence) {
        return Err(bad());
    }
    let result = observe_range(start, fence, |cursor| read(file, journal, cursor))?;
    let after = query(file)?;
    if after.id != journal || !after.contains(start) || !after.contains(fence) {
        return Err(bad());
    }
    Ok(result)
}
#[cfg(test)]
mod range_tests {
    use super::*;
    fn record(usn: u64, file_id: u64) -> Record {
        Record {
            usn,
            file_id,
            parent_id: 1,
            reason: 1,
            attributes: 0,
            name: "fixture".into(),
        }
    }
    #[test]
    fn bounded_multi_page_fence() {
        let r = observe_range(10, 40, |c| {
            Ok(if c == 10 {
                Page {
                    next: 30,
                    records: vec![record(12, 1), record(20, 1)],
                }
            } else {
                Page {
                    next: 50,
                    records: vec![record(31, 2), record(40, 3)],
                }
            })
        })
        .unwrap();
        assert_eq!((r.pages, r.records, r.distinct_file_ids), (2, 3, 2));
    }
    #[test]
    fn empty_interval_no_io() {
        let r = observe_range(10, 10, |_| panic!("no read")).unwrap();
        assert_eq!(r.pages, 0);
    }
    #[test]
    fn refuses_stalled_cursor_and_out_of_order() {
        assert!(
            observe_range(10, 20, |c| Ok(Page {
                next: c,
                records: vec![]
            }))
            .is_err()
        );
        assert!(
            observe_range(10, 20, |_| Ok(Page {
                next: 20,
                records: vec![record(15, 1), record(14, 2)]
            }))
            .is_err()
        );
    }
    #[test]
    fn budget_exhaustion_is_not_success() {
        assert!(
            observe_range(0, 129, |c| Ok(Page {
                next: c + 1,
                records: vec![]
            }))
            .is_err()
        );
    }
    #[test]
    fn read_failure_and_invalid_interval_propagate() {
        assert!(observe_range(10, 20, |_| Err(bad())).is_err());
        assert!(observe_range(20, 10, |_| panic!("no read")).is_err());
    }
}
