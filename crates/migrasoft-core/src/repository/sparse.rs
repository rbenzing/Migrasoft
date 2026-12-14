//! Canonical logical allocation intervals. Exact [start,end) pairs, not physical sectors.
use super::{Entry, bad};
use std::io;
const MAX_RANGES: usize = 4096;
pub(super) fn validate(ranges: &[[u64; 2]], length: u64) -> io::Result<()> {
    if ranges.len() > MAX_RANGES || length > i64::MAX as u64 {
        return Err(bad("sparse allocation limit"));
    }
    let mut previous: Option<u64> = None;
    for &[start, end] in ranges {
        if start >= end || end > length || previous.is_some_and(|v| v >= start) {
            return Err(bad("invalid or noncanonical sparse allocation intervals"));
        }
        previous = Some(end);
    }
    Ok(())
}
pub(super) fn ranges(e: &Entry) -> Option<&[[u64; 2]]> {
    e.times.as_ref()?.sparse_ranges.as_deref()
}
/// Authenticate zero holes during normal content verification, import and restore.
/// Binary-search the first overlapping allocation range; no unbounded expansion.
pub(super) fn verify_chunk(ranges: &[[u64; 2]], offset: u64, bytes: &[u8]) -> io::Result<()> {
    let end = offset
        .checked_add(bytes.len() as u64)
        .ok_or_else(|| bad("sparse offset overflow"))?;
    let mut cursor = offset;
    let index = ranges.partition_point(|r| r[1] <= offset);
    for &[start, stop] in &ranges[index..] {
        if start >= end {
            break;
        }
        if start > cursor
            && bytes[(cursor - offset) as usize..(start - offset) as usize]
                .iter()
                .any(|v| *v != 0)
        {
            return Err(bad("nonzero bytes in archived sparse hole"));
        }
        cursor = cursor.max(stop.min(end));
    }
    if cursor < end && bytes[(cursor - offset) as usize..].iter().any(|v| *v != 0) {
        return Err(bad("nonzero bytes in archived sparse hole"));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_ranges() {
        assert!(validate(&[], 0).is_ok());
        assert!(validate(&[[0, 3], [5, 9]], 10).is_ok());
        for bad in [
            vec![[1, 1]],
            vec![[0, 3], [3, 4]],
            vec![[0, 5], [4, 6]],
            vec![[5, 4]],
            vec![[0, 11]],
        ] {
            assert!(validate(&bad, 10).is_err());
        }
        assert!(validate(&vec![[0, 1]; 4097], 10).is_err());
    }
    #[test]
    fn holes_checked_across_chunk_boundaries() {
        let r = [[2, 5], [8, 10]];
        assert!(verify_chunk(&r, 0, &[0, 0, 1, 2]).is_ok());
        assert!(verify_chunk(&r, 4, &[3, 0, 0, 0, 4, 5, 0]).is_ok());
        assert!(verify_chunk(&r, 4, &[3, 0, 1, 0, 4]).is_err());
        assert!(verify_chunk(&[], 0, &[0, 0]).is_ok());
        assert!(verify_chunk(&[], 0, &[1]).is_err());
    }
    #[test]
    fn fully_allocated_and_empty_chunks() {
        assert!(verify_chunk(&[[0, 100]], 50, &[9; 20]).is_ok());
        assert!(verify_chunk(&[], 10, &[]).is_ok());
    }
}
