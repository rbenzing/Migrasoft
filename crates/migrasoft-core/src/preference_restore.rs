//! Applies the Windows settings from a backup to the signed-in user of this PC.
//!
//! Only the settings in [`settings::RULES`] that [`settings::writable`] allows
//! are written. No registry key is created or deleted, and nothing is written
//! for another user. Reading a value back proves the registry holds it, not
//! that Windows already acts on it: some settings take effect after signing out.
//! A program that writes the same value at the same moment can still interfere.
use crate::settings::{self, RULES, Rule, Snapshot};
use serde::Serialize;
use std::io;

/// One setting whose value on this PC differs from the backup's.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Change {
    pub id: String,
    pub label: String,
    pub before: u32,
    pub after: u32,
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Every setting that differed now has its value from the backup.
    Applied,
    /// Nothing was written.
    NoChanges,
    /// A write failed and the settings already written were put back.
    RolledBack,
    /// A write failed and not every setting could be put back.
    RecoveryRequired,
}
fn bad(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
#[cfg(any(windows, test))]
fn rule(id: &str) -> io::Result<&'static Rule> {
    RULES
        .iter()
        .find(|r| r.id == id && settings::writable(r))
        .ok_or_else(|| bad("preference is not in the write allowlist"))
}

#[cfg(any(windows, test))]
trait Store {
    fn read(&mut self, r: &Rule) -> io::Result<u32>;
    /// Compare then write; no atomic registry compare-and-swap is provided.
    fn replace(&mut self, r: &Rule, expected: u32, value: u32) -> io::Result<()>;
}
/// Writes `changes`, all or nothing. Returns what happened and, unless every
/// change was applied, why not.
#[cfg(any(windows, test))]
fn apply<S: Store>(store: &mut S, changes: &[Change]) -> (Status, String) {
    let mut applied = Vec::new();
    let mut uncertain: Option<&Change> = None;
    let result = (|| -> io::Result<()> {
        // Verify every selected precondition before the first write.
        for c in changes {
            if store.read(rule(&c.id)?)? != c.before {
                return Err(bad("a setting changed before it could be applied"));
            }
        }
        for c in changes {
            // A failed write is ambiguous: inspect but never compensate that write automatically.
            uncertain = Some(c);
            store.replace(rule(&c.id)?, c.before, c.after)?;
            uncertain = None;
            applied.push(c);
            if store.read(rule(&c.id)?)? != c.after {
                return Err(bad("registry readback mismatch"));
            }
        }
        for c in changes {
            if store.read(rule(&c.id)?)? != c.after {
                return Err(bad("destination changed during apply"));
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => (Status::Applied, String::new()),
        Err(e) => {
            let mut clean = uncertain.is_none_or(|c| {
                rule(&c.id)
                    .and_then(|r| store.read(r))
                    .is_ok_and(|v| v == c.before)
            });
            let had_writes = !applied.is_empty();
            for c in applied.into_iter().rev() {
                let recovery = (|| -> io::Result<()> {
                    let r = rule(&c.id)?;
                    match store.read(r)? {
                        v if v == c.before => Ok(()),
                        v if v == c.after => {
                            store.replace(r, c.after, c.before)?;
                            if store.read(r)? != c.before {
                                return Err(bad("rollback verification failed"));
                            }
                            Ok(())
                        }
                        _ => Err(bad("concurrent preference change; left untouched")),
                    }
                })();
                if recovery.is_err() {
                    clean = false;
                }
            }
            let status = if !clean {
                Status::RecoveryRequired
            } else if had_writes {
                Status::RolledBack
            } else {
                Status::NoChanges
            };
            (status, e.to_string())
        }
    }
}

#[cfg(windows)]
fn canonical_value(r: &Rule, v: &winreg::RegValue) -> io::Result<u32> {
    use winreg::enums::*;
    let encoding = match v.vtype {
        REG_DWORD => settings::Encoding::Dword,
        REG_SZ => settings::Encoding::DecimalString,
        _ => return Err(bad("unsupported registry type")),
    };
    let value =
        settings::decode(r, encoding, &v.bytes).ok_or_else(|| bad("invalid destination value"))?;
    if settings::encode(r, value).as_deref() != Some(&*v.bytes) {
        return Err(bad(
            "noncanonical registry value; exact rollback cannot be guaranteed",
        ));
    }
    Ok(value)
}
/// Conservative guard: any values or child keys in these policy branches block
/// writes. This is NOT a complete Group Policy/MDM effective-policy evaluator.
#[cfg(windows)]
fn check_policy_guard() -> io::Result<()> {
    use winreg::{RegKey, enums::*};
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let root = RegKey::predef(hive);
        for path in [
            r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer",
            r"Software\Policies\Microsoft\Windows\Explorer",
            r"Software\Policies\Microsoft\Windows\Personalization",
            r"Software\Microsoft\Windows\CurrentVersion\Policies\System",
            r"Software\Policies\Microsoft\Windows\Control Panel",
            r"Software\Policies\Microsoft\Windows\Accessibility",
        ] {
            match root.open_subkey_with_flags(path, KEY_READ) {
                Ok(k) => {
                    if k.enum_values().next().is_some() || k.enum_keys().next().is_some() {
                        return Err(bad("policy branch populated; preference writes blocked"));
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}
#[cfg(windows)]
fn check_destination() -> io::Result<()> {
    if settings::windows_build()? < 22621 {
        return Err(bad(
            "Windows 11 build 22621 or later is required for preference writes",
        ));
    }
    check_policy_guard()
}

#[cfg(windows)]
struct Registry;
#[cfg(windows)]
impl Store for Registry {
    fn read(&mut self, r: &Rule) -> io::Result<u32> {
        use winreg::{RegKey, enums::*};
        if r.encoding == settings::Encoding::System {
            return crate::settings_native::read(r);
        }
        let v = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(r.key, KEY_READ)?
            .get_raw_value(r.value)?;
        canonical_value(r, &v)
    }
    fn replace(&mut self, r: &Rule, expected: u32, value: u32) -> io::Result<()> {
        use winreg::{RegKey, enums::*};
        if !settings::writable(r) {
            return Err(bad("invalid replacement"));
        }
        check_destination()?;
        if r.encoding == settings::Encoding::System {
            return crate::settings_native::replace(r, expected, value);
        }
        let bytes = settings::encode(r, value).ok_or_else(|| bad("invalid replacement"))?;
        let k = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(r.key, KEY_READ | KEY_SET_VALUE)?;
        let v = k.get_raw_value(r.value)?;
        if canonical_value(r, &v)? != expected {
            return Err(bad("destination changed before write"));
        }
        k.set_raw_value(
            r.value,
            &winreg::RegValue {
                bytes: bytes.into(),
                vtype: v.vtype,
            },
        )
    }
}

/// Name of the backup document that holds the Windows settings.
pub const DOCUMENT: &str = "settings";

/// A setting from the backup that this app does not apply, with the value it
/// had on the old PC so the user can set it by hand.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ByHand {
    pub label: String,
    pub value: u32,
}

/// What carrying a backup's settings onto this PC did.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Carried {
    pub status: Status,
    /// The settings that differed. With [`Status::Applied`] they now have their
    /// values from the backup; with any other status they are as they were.
    pub changed: Vec<Change>,
    /// How many settings already had the value from the backup.
    pub same: usize,
    pub by_hand: Vec<ByHand>,
    /// Why the settings were not applied, when they were not.
    pub detail: String,
}

/// The settings as a backup document.
pub fn to_document(snapshot: &Snapshot) -> io::Result<Vec<u8>> {
    snapshot.validate()?;
    serde_json::to_vec(snapshot).map_err(io::Error::other)
}

/// Reads and checks the settings from a backup document.
pub fn from_document(bytes: &[u8]) -> io::Result<Snapshot> {
    let snapshot: Snapshot = serde_json::from_slice(bytes)
        .map_err(|_| bad("the settings in the backup cannot be read"))?;
    snapshot.validate()?;
    Ok(snapshot)
}

/// Applies every setting from `source` that this app may write and that differs
/// from `current`, all or nothing: a failure part-way puts back what was changed.
#[cfg(any(windows, test))]
fn carry<S: Store>(store: &mut S, source: &Snapshot, current: &Snapshot) -> io::Result<Carried> {
    source.validate()?;
    current.validate()?;
    let (mut changed, mut same, mut by_hand) = (Vec::new(), 0, Vec::new());
    for rule in RULES {
        let Some(&after) = source.values.get(rule.id) else {
            continue;
        };
        match current.values.get(rule.id) {
            Some(&before) if before == after => same += 1,
            Some(&before) if settings::writable(rule) => changed.push(Change {
                id: rule.id.into(),
                label: rule.label.into(),
                before,
                after,
            }),
            // Not on the write list, or this PC has no such setting to change.
            _ => by_hand.push(ByHand {
                label: rule.label.into(),
                value: after,
            }),
        }
    }
    let (status, detail) = if changed.is_empty() {
        (Status::NoChanges, String::new())
    } else {
        apply(store, &changed)
    };
    Ok(Carried {
        status,
        changed,
        same,
        by_hand,
        detail,
    })
}

/// Applies a backup's settings to the signed-in user of this PC.
#[cfg(windows)]
pub fn carry_settings(source: &Snapshot) -> io::Result<Carried> {
    check_destination()?;
    let current = settings::capture()?;
    carry(&mut Registry, source, &current)
}

#[cfg(not(windows))]
pub fn carry_settings(_: &Snapshot) -> io::Result<Carried> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows settings can only be applied on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Observation;
    use std::collections::BTreeMap;

    /// A snapshot with these values and no other setting present.
    fn snapshot(values: &[(&str, u32)]) -> Snapshot {
        let mut s = Snapshot {
            schema: settings::CURRENT_SCHEMA,
            values: BTreeMap::new(),
            omitted: RULES
                .iter()
                .map(|r| (r.id.into(), Observation::Missing))
                .collect(),
        };
        for (id, value) in values {
            s.omitted.remove(*id);
            s.values.insert((*id).into(), *value);
        }
        s
    }
    /// Both theme settings at `value`.
    fn theme(value: u32) -> Snapshot {
        snapshot(&[("theme.apps_light", value), ("theme.system_light", value)])
    }
    /// Both theme settings from 0 to 1, in the order they are written.
    fn changes() -> Vec<Change> {
        ["theme.apps_light", "theme.system_light"]
            .into_iter()
            .map(|id| Change {
                id: id.into(),
                label: rule(id).unwrap().label.into(),
                before: 0,
                after: 1,
            })
            .collect()
    }
    struct Fake {
        data: BTreeMap<String, u32>,
        writes: usize,
        fail_at: Option<usize>,
        concurrent: bool,
        ambiguous: bool,
    }
    impl Fake {
        fn new() -> Self {
            store(&theme(0))
        }
    }
    fn store(values: &Snapshot) -> Fake {
        Fake {
            data: values.values.clone(),
            writes: 0,
            fail_at: None,
            concurrent: false,
            ambiguous: false,
        }
    }
    impl Store for Fake {
        fn read(&mut self, r: &Rule) -> io::Result<u32> {
            self.data.get(r.id).copied().ok_or_else(|| bad("missing"))
        }
        fn replace(&mut self, r: &Rule, expected: u32, value: u32) -> io::Result<()> {
            if self.read(r)? != expected {
                return Err(bad("stale"));
            }
            self.writes += 1;
            if self.fail_at == Some(self.writes) {
                if self.concurrent {
                    self.data.remove("theme.apps_light");
                }
                if self.ambiguous {
                    self.data.insert(r.id.into(), value);
                }
                return Err(bad("injected failure"));
            }
            self.data.insert(r.id.into(), value);
            Ok(())
        }
    }
    #[test]
    fn successful_apply() {
        let mut s = Fake::new();
        assert_eq!(apply(&mut s, &changes()), (Status::Applied, String::new()));
        assert_eq!(s.data, theme(1).values);
    }
    #[test]
    fn a_setting_that_changed_since_it_was_read_stops_every_write() {
        let mut s = Fake::new();
        s.data.insert("theme.system_light".into(), 1);
        let (status, detail) = apply(&mut s, &changes());
        assert_eq!(status, Status::NoChanges);
        assert!(!detail.is_empty());
        assert_eq!(s.writes, 0);
    }
    #[test]
    fn failed_second_write_rolls_back_first() {
        let mut s = Fake::new();
        s.fail_at = Some(2);
        let (status, detail) = apply(&mut s, &changes());
        assert_eq!(status, Status::RolledBack);
        assert_eq!(detail, "injected failure");
        assert_eq!(s.data, theme(0).values);
    }
    #[test]
    fn ambiguous_failed_write_is_not_overwritten() {
        let mut s = Fake::new();
        s.fail_at = Some(2);
        s.ambiguous = true;
        assert_eq!(apply(&mut s, &changes()).0, Status::RecoveryRequired);
        assert_eq!(s.data["theme.system_light"], 1);
        assert_eq!(s.data["theme.apps_light"], 0);
    }
    #[test]
    fn concurrent_change_requires_recovery() {
        let mut s = Fake::new();
        s.fail_at = Some(2);
        s.concurrent = true;
        assert_eq!(apply(&mut s, &changes()).0, Status::RecoveryRequired);
        assert!(!s.data.contains_key("theme.apps_light"));
    }
    #[test]
    fn a_setting_outside_the_write_list_is_never_written() {
        // Read from the old PC, but not applied; and a name that is no setting at all.
        for id in ["start.layout", "arbitrary.key"] {
            let mut s = Fake::new();
            s.data.insert(id.into(), 0);
            let change = Change {
                id: id.into(),
                label: String::new(),
                before: 0,
                after: 1,
            };
            assert_eq!(apply(&mut s, &[change]).0, Status::NoChanges, "{id}");
            assert_eq!((s.writes, s.data[id]), (0, 0), "{id}");
        }
    }

    #[test]
    fn settings_that_differ_are_applied_and_the_rest_are_accounted_for() {
        let old_pc = snapshot(&[
            ("theme.apps_light", 0),
            ("theme.system_light", 0),
            ("explorer.hidden", 1),
            // Read from the old PC, but not on the list this app may write.
            ("explorer.separate_process", 1),
            // This PC has no such setting.
            ("explorer.info_tip", 1),
        ]);
        let new_pc = snapshot(&[
            ("theme.apps_light", 1),
            ("theme.system_light", 0),
            ("explorer.hidden", 2),
            ("explorer.separate_process", 0),
        ]);
        let mut registry = store(&new_pc);
        let carried = carry(&mut registry, &old_pc, &new_pc).unwrap();

        assert_eq!(carried.status, Status::Applied);
        assert!(carried.detail.is_empty());
        let changed: Vec<_> = carried
            .changed
            .iter()
            .map(|c| (c.id.as_str(), c.before, c.after))
            .collect();
        assert_eq!(
            changed,
            [("theme.apps_light", 1, 0), ("explorer.hidden", 2, 1)]
        );
        assert_eq!(carried.same, 1);
        let by_hand: Vec<_> = carried.by_hand.iter().map(|b| b.value).collect();
        assert_eq!(by_hand.len(), 2, "{:?}", carried.by_hand);
        assert_eq!(by_hand, [1, 1]);

        assert_eq!(registry.data["theme.apps_light"], 0);
        assert_eq!(registry.data["explorer.hidden"], 1);
        assert_eq!(
            registry.data["explorer.separate_process"], 0,
            "not on the write list"
        );
        assert_eq!(registry.writes, 2);
    }

    #[test]
    fn settings_already_the_same_change_nothing() {
        let pc = snapshot(&[("theme.apps_light", 1), ("explorer.hidden", 1)]);
        let mut registry = store(&pc);
        let carried = carry(&mut registry, &pc, &pc).unwrap();
        assert_eq!((carried.status, carried.same), (Status::NoChanges, 2));
        assert!(carried.changed.is_empty() && carried.by_hand.is_empty());
        assert_eq!(registry.writes, 0);
    }

    #[test]
    fn a_failure_part_way_puts_back_the_settings_already_changed() {
        let old_pc = snapshot(&[("theme.apps_light", 0), ("theme.system_light", 0)]);
        let new_pc = snapshot(&[("theme.apps_light", 1), ("theme.system_light", 1)]);
        let mut registry = store(&new_pc);
        registry.fail_at = Some(2);
        let carried = carry(&mut registry, &old_pc, &new_pc).unwrap();
        assert_eq!(carried.status, Status::RolledBack);
        assert!(!carried.detail.is_empty());
        assert_eq!(registry.data, new_pc.values, "this PC is as it was");
    }

    #[test]
    fn the_settings_document_round_trips_and_a_bad_one_is_refused() {
        let pc = snapshot(&[("theme.apps_light", 1), ("mouse.sensitivity", 10)]);
        let document = to_document(&pc).unwrap();
        assert_eq!(from_document(&document).unwrap(), pc);

        assert!(from_document(b"not json").is_err());
        // A value outside the setting's range, as a forged backup might hold.
        let text = String::from_utf8(document).unwrap();
        let forged = text.replace("\"theme.apps_light\":1", "\"theme.apps_light\":7");
        assert_ne!(forged, text);
        assert!(from_document(forged.as_bytes()).is_err());
        // An invalid snapshot is not written either.
        let mut invalid = pc.clone();
        invalid.values.insert("theme.apps_light".into(), 7);
        assert!(to_document(&invalid).is_err());
    }

    /// Reads this PC's real settings; writes only to the in-memory store.
    #[cfg(windows)]
    #[test]
    fn this_pcs_settings_make_a_valid_document_and_match_themselves() {
        let pc = settings::capture().unwrap();
        assert!(!pc.values.is_empty(), "no settings could be read");
        let read = from_document(&to_document(&pc).unwrap()).unwrap();
        assert_eq!(read, pc);
        let mut registry = store(&pc);
        let carried = carry(&mut registry, &read, &pc).unwrap();
        assert_eq!(carried.status, Status::NoChanges);
        assert_eq!(carried.same, pc.values.len());
        assert_eq!(registry.writes, 0);
    }
}
