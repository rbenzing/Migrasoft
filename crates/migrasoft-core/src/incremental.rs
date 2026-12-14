//! Logical reconciliation of already captured inventories; no USN or filesystem IO yet.
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub digest: [u8; 32],
    pub size: u64,
    pub metadata_digest: [u8; 32],
}
pub type Inventory = BTreeMap<String, Entry>;
#[derive(Debug, PartialEq, Eq)]
pub struct Delta {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub deleted: Vec<String>,
}
pub fn reconcile(old: &Inventory, new: &Inventory) -> Delta {
    let mut d = Delta {
        added: vec![],
        changed: vec![],
        deleted: vec![],
    };
    for (path, entry) in new {
        match old.get(path) {
            None => d.added.push(path.clone()),
            Some(previous) if previous != entry => d.changed.push(path.clone()),
            _ => {}
        }
    }
    for path in old.keys() {
        if !new.contains_key(path) {
            d.deleted.push(path.clone());
        }
    }
    d
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub volume: [u8; 16],
    pub journal: u64,
    pub next: u64,
    pub selection: [u8; 32],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalWindow {
    pub volume: [u8; 16],
    pub journal: u64,
    pub first: u64,
    pub next: u64,
    pub selection: [u8; 32],
    pub snapshot_fence_proven: bool,
}
/// Eligibility only; never guarantees completeness of a USN delta.
pub fn eligible(c: &Cursor, w: &JournalWindow) -> bool {
    w.snapshot_fence_proven
        && c.volume == w.volume
        && c.journal == w.journal
        && c.selection == w.selection
        && w.first <= c.next
        && c.next <= w.next
}
#[cfg(test)]
mod tests {
    use super::*;
    fn entry(n: u8) -> Entry {
        Entry {
            digest: [n; 32],
            size: 1,
            metadata_digest: [0; 32],
        }
    }
    #[test]
    fn all_changes() {
        let old = Inventory::from([
            ("a".into(), entry(1)),
            ("b".into(), entry(2)),
            ("d".into(), entry(4)),
        ]);
        let new = Inventory::from([
            ("a".into(), entry(3)),
            ("c".into(), entry(2)),
            ("d".into(), entry(4)),
        ]);
        let d = reconcile(&old, &new);
        assert_eq!(d.added, vec!["c"]);
        assert_eq!(d.changed, vec!["a"]);
        assert_eq!(d.deleted, vec!["b"]);
    }
    #[test]
    fn metadata_only() {
        let a = entry(1);
        let mut b = a.clone();
        b.metadata_digest[0] = 5;
        assert_eq!(
            reconcile(
                &Inventory::from([("a".into(), a)]),
                &Inventory::from([("a".into(), b)])
            )
            .changed,
            vec!["a"]
        );
    }
    #[test]
    fn cursor_rejects_reset_wrap_and_no_fence() {
        let c = Cursor {
            volume: [1; 16],
            journal: 2,
            next: 50,
            selection: [3; 32],
        };
        let w = JournalWindow {
            volume: c.volume,
            journal: 2,
            first: 40,
            next: 60,
            selection: c.selection,
            snapshot_fence_proven: true,
        };
        assert!(eligible(&c, &w));
        for invalid in [
            JournalWindow {
                journal: 3,
                ..w.clone()
            },
            JournalWindow {
                first: 51,
                ..w.clone()
            },
            JournalWindow {
                next: 49,
                ..w.clone()
            },
            JournalWindow {
                volume: [4; 16],
                ..w.clone()
            },
            JournalWindow {
                selection: [4; 32],
                ..w.clone()
            },
            JournalWindow {
                snapshot_fence_proven: false,
                ..w.clone()
            },
        ] {
            assert!(!eligible(&c, &invalid));
        }
    }
}
