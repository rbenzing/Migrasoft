use super::{JournalScope, Owned, SCOPE_BYTES, bad, read_exact};
use std::{io, time::Instant};

pub const MAX_ROOTS: usize = 8;
pub const MAX_ARTIFACT: usize = 1024 * 1024;
const MAX_RELATIVE: usize = 1024;

#[derive(Clone)]
pub struct SnapshotRoot {
    pub scope: JournalScope,
    pub relative: String,
}

impl SnapshotRoot {
    pub(super) fn full_path(&self) -> String {
        format!("{}:\\{}", self.scope.drive(), self.relative)
    }
}

pub(super) fn encode(roots: &[SnapshotRoot], components: bool) -> io::Result<Vec<u8>> {
    if roots.is_empty() || roots.len() > MAX_ROOTS {
        return Err(bad("Invalid snapshot root count"));
    }
    let mut bytes = vec![roots.len() as u8, u8::from(components)];
    for root in roots {
        let path = &root.relative;
        if path.is_empty()
            || path.len() > MAX_RELATIVE
            || !path.split('\\').all(|part| {
                !part.is_empty()
                    && !matches!(part, "." | "..")
                    && !part.ends_with([' ', '.'])
                    && !part.chars().any(|c| {
                        c.is_control()
                            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                            || "/:*?\"<>|".contains(c)
                    })
            })
        {
            return Err(bad("Invalid snapshot root path"));
        }
        bytes.extend(root.scope.bytes());
        bytes.extend((path.len() as u16).to_le_bytes());
        bytes.extend(path.as_bytes());
    }
    Ok(bytes)
}

pub(super) fn read(pipe: &Owned, end: Instant) -> io::Result<(Vec<SnapshotRoot>, bool, Vec<u8>)> {
    let mut header = [0; 2];
    read_exact(pipe, &mut header, end)?;
    let [count, mode] = header;
    if !(1..=MAX_ROOTS).contains(&usize::from(count)) || mode > 1 {
        return Err(bad("Invalid snapshot request"));
    }
    let mut roots = Vec::with_capacity(count.into());
    for _ in 0..count {
        let mut scope = [0; SCOPE_BYTES];
        read_exact(pipe, &mut scope, end)?;
        let mut length = [0; 2];
        read_exact(pipe, &mut length, end)?;
        let length = usize::from(u16::from_le_bytes(length));
        if !(1..=MAX_RELATIVE).contains(&length) {
            return Err(bad("Invalid snapshot path length"));
        }
        let mut relative = vec![0; length];
        read_exact(pipe, &mut relative, end)?;
        roots.push(SnapshotRoot {
            scope: JournalScope::from_bytes(scope)?,
            relative: String::from_utf8(relative)
                .map_err(|_| bad("Invalid UTF-8 snapshot path"))?,
        });
    }
    let encoded = encode(&roots, mode == 1)?;
    Ok((roots, mode == 1, encoded))
}
