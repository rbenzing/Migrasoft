//! Applies the Windows settings from a backup to the signed-in user of this PC.
//!
//! Only the settings in [`settings::RULES`] that [`settings::writable`] allows
//! are written. No registry key is created or deleted, and nothing is written
//! for another user. These are the user's own preferences, the same values the
//! Settings app writes. A setting that a new PC starts without is created when
//! its value from the backup differs from what Windows does without it; where an organisation sets one of them by policy, the
//! policy still decides what Windows does. Reading a value back proves the registry holds it, not
//! that Windows already acts on it: some settings take effect after signing out.
//! A program that writes the same value at the same moment can still interfere.
use crate::settings::{Snapshot, Value};
// Writing settings is Windows code; the tests run it on a stand-in everywhere.
#[cfg(any(windows, test))]
use crate::settings::{self, RULES, Rule};
use serde::Serialize;
use std::io;

/// One setting whose value on this PC differs from the backup's.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Change {
    pub id: String,
    pub label: String,
    pub before: Value,
    pub after: Value,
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
        .ok_or_else(|| bad("a setting Migrasoft does not apply"))
}

#[cfg(any(windows, test))]
trait Store {
    fn read(&mut self, r: &Rule) -> io::Result<Value>;
    /// Compare then write; no atomic registry compare-and-swap is provided.
    fn replace(&mut self, r: &Rule, expected: &Value, value: &Value) -> io::Result<()>;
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
            store.replace(rule(&c.id)?, &c.before, &c.after)?;
            uncertain = None;
            applied.push(c);
            if store.read(rule(&c.id)?)? != c.after {
                return Err(bad("a setting did not keep the value written"));
            }
        }
        for c in changes {
            if store.read(rule(&c.id)?)? != c.after {
                return Err(bad(
                    "another program changed a setting while it was being applied",
                ));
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
                            store.replace(r, &c.after, &c.before)?;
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
fn canonical_value(r: &Rule, v: &winreg::RegValue) -> io::Result<Value> {
    settings::stored_value(r, &v.vtype, &v.bytes)
        .ok_or_else(|| bad("a setting is stored in a form Migrasoft does not write"))
}
/// The value in `key`, or what Windows acts on when a setting that may be
/// absent has none; with the registry type to write it as.
#[cfg(windows)]
fn stored(r: &Rule, key: &winreg::RegKey) -> io::Result<(Value, winreg::enums::RegType)> {
    use winreg::enums::*;
    match key.get_raw_value(r.value) {
        Ok(v) => Ok((canonical_value(r, &v)?, v.vtype)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let default = settings::absent(r).ok_or(e)?;
            let kind = match r.encoding {
                settings::Encoding::Dword => REG_DWORD,
                _ => REG_SZ,
            };
            Ok((Value::Number(default), kind))
        }
        Err(e) => Err(e),
    }
}
/// The settings are written the way Windows 11 version 22H2 and later store
/// them; an older Windows may read them differently.
#[cfg(windows)]
fn check_destination() -> io::Result<()> {
    if settings::windows_build()? < 22621 {
        return Err(bad(
            "These settings can only be applied on Windows 11 version 22H2 or later.",
        ));
    }
    Ok(())
}

/// The signed-in user's settings in the registry, below `root`. `root` is the
/// user's own part of the registry in the app; a test gives it a key of its own.
#[cfg(windows)]
struct Registry {
    root: winreg::RegKey,
}
#[cfg(windows)]
impl Registry {
    fn signed_in_user() -> Self {
        Self {
            root: winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER),
        }
    }
}
#[cfg(windows)]
impl Store for Registry {
    fn read(&mut self, r: &Rule) -> io::Result<Value> {
        use winreg::enums::*;
        if r.encoding == settings::Encoding::System {
            return crate::settings_native::read(r).map(Value::Number);
        }
        let key = self.root.open_subkey_with_flags(r.key, KEY_READ)?;
        Ok(stored(r, &key)?.0)
    }
    fn replace(&mut self, r: &Rule, expected: &Value, value: &Value) -> io::Result<()> {
        use winreg::enums::*;
        if !settings::writable(r) {
            return Err(bad("invalid replacement"));
        }
        if r.encoding == settings::Encoding::System {
            let (Value::Number(expected), Value::Number(value)) = (expected, value) else {
                return Err(bad("invalid replacement"));
            };
            return crate::settings_native::replace(r, *expected, *value);
        }
        let bytes = settings::encode(r, value).ok_or_else(|| bad("invalid replacement"))?;
        let k = self
            .root
            .open_subkey_with_flags(r.key, KEY_READ | KEY_SET_VALUE)?;
        let (current, vtype) = stored(r, &k)?;
        if current != *expected {
            return Err(bad("a setting changed before it could be applied"));
        }
        k.set_raw_value(
            r.value,
            &winreg::RegValue {
                bytes: bytes.into(),
                vtype,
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
    pub value: Value,
}

/// What carrying a backup's settings onto this PC did.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Carried {
    pub status: Status,
    /// The settings that differed. With [`Status::Applied`] they now have their
    /// values from the backup. With [`Status::RecoveryRequired`] some of them
    /// may have either value and are for the user to check. With any other
    /// status they act as they did: a setting that had no value in the registry
    /// may now have the value Windows acted on without one.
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
    let snapshot = snapshot.current();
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
        let Some(after) = source.values.get(rule.id) else {
            continue;
        };
        match current.values.get(rule.id) {
            Some(before) if before == after => same += 1,
            Some(before) if settings::writable(rule) => changed.push(Change {
                id: rule.id.into(),
                label: rule.label.into(),
                before: before.clone(),
                after: after.clone(),
            }),
            // Not on the write list, or this PC has no such setting to change.
            _ => by_hand.push(ByHand {
                label: rule.label.into(),
                value: after.clone(),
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
    let carried = carry(&mut Registry::signed_in_user(), source, &current)?;
    // Programs that are running read the region formats once and are told when
    // they change; the taskbar is told the same way.
    if carried.status == Status::Applied {
        use migrasoft_winfs::user_preferences::{Changed, announce};
        for (settings, kind) in [("region.", Changed::Region), ("taskbar.", Changed::Taskbar)] {
            if carried.changed.iter().any(|c| c.id.starts_with(settings)) {
                announce(kind);
            }
        }
    }
    Ok(carried)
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
            s.values.insert((*id).into(), (*value).into());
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
                before: 0.into(),
                after: 1.into(),
            })
            .collect()
    }
    struct Fake {
        data: BTreeMap<String, Value>,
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
        fn read(&mut self, r: &Rule) -> io::Result<Value> {
            self.data.get(r.id).cloned().ok_or_else(|| bad("missing"))
        }
        fn replace(&mut self, r: &Rule, expected: &Value, value: &Value) -> io::Result<()> {
            if self.read(r)? != *expected {
                return Err(bad("stale"));
            }
            self.writes += 1;
            if self.fail_at == Some(self.writes) {
                if self.concurrent {
                    self.data.remove("theme.apps_light");
                }
                if self.ambiguous {
                    self.data.insert(r.id.into(), value.clone());
                }
                return Err(bad("injected failure"));
            }
            self.data.insert(r.id.into(), value.clone());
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
        s.data.insert("theme.system_light".into(), 1.into());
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
        assert_eq!(s.data["theme.system_light"], 1.into());
        assert_eq!(s.data["theme.apps_light"], 0.into());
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
            s.data.insert(id.into(), 0.into());
            let change = Change {
                id: id.into(),
                label: String::new(),
                before: 0.into(),
                after: 1.into(),
            };
            assert_eq!(apply(&mut s, &[change]).0, Status::NoChanges, "{id}");
            assert_eq!((s.writes, &s.data[id]), (0, &0.into()), "{id}");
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
            .map(|c| (c.id.as_str(), c.before.clone(), c.after.clone()))
            .collect();
        assert_eq!(
            changed,
            [
                ("theme.apps_light", 1.into(), 0.into()),
                ("explorer.hidden", 2.into(), 1.into())
            ]
        );
        assert_eq!(carried.same, 1);
        let by_hand: Vec<_> = carried.by_hand.iter().map(|b| b.value.clone()).collect();
        assert_eq!(by_hand.len(), 2, "{:?}", carried.by_hand);
        assert_eq!(by_hand, [1.into(), 1.into()]);

        assert_eq!(registry.data["theme.apps_light"], 0.into());
        assert_eq!(registry.data["explorer.hidden"], 1.into());
        assert_eq!(
            registry.data["explorer.separate_process"],
            0.into(),
            "not on the write list"
        );
        assert_eq!(registry.writes, 2);
    }

    /// Text goes through the same steps as numbers, on every platform.
    #[test]
    fn a_text_setting_is_applied_put_back_and_survives_a_document() {
        let pc = |date: &str, theme: u32| {
            let mut pc = snapshot(&[("theme.apps_light", theme), ("region.date_order", 1)]);
            pc.omitted.remove("region.short_date");
            pc.values.insert("region.short_date".into(), date.into());
            pc
        };
        let (old_pc, new_pc) = (pc("dd/MM/yyyy", 0), pc("M/d/yyyy", 1));
        assert_eq!(
            from_document(&to_document(&old_pc).unwrap()).unwrap(),
            old_pc
        );

        let mut registry = store(&new_pc);
        let carried = carry(&mut registry, &old_pc, &new_pc).unwrap();
        assert_eq!(
            (carried.status, carried.changed.len(), carried.same),
            (Status::Applied, 2, 1)
        );
        assert_eq!(registry.data["region.short_date"], "dd/MM/yyyy".into());

        // A failure after the text was written puts the text back too.
        let mut registry = store(&new_pc);
        registry.fail_at = Some(2);
        let carried = carry(&mut registry, &old_pc, &new_pc).unwrap();
        assert_eq!(carried.status, Status::RolledBack);
        assert_eq!(registry.data, new_pc.values);

        // Text that Windows would not hold there is refused with the whole document.
        let text = String::from_utf8(to_document(&old_pc).unwrap()).unwrap();
        let forged = text.replace("dd/MM/yyyy", "dd\\u202eMM");
        assert_ne!(forged, text);
        assert!(from_document(forged.as_bytes()).is_err());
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
        invalid.values.insert("theme.apps_light".into(), 7.into());
        assert!(to_document(&invalid).is_err());
    }

    /// A key of this test's own in the user's part of the registry, removed afterwards.
    #[cfg(windows)]
    struct ScratchKey {
        name: String,
        key: winreg::RegKey,
    }
    #[cfg(windows)]
    impl ScratchKey {
        fn new(test: &str) -> Self {
            use winreg::{RegKey, enums::HKEY_CURRENT_USER};
            // Below `Software`: directly below the user's root, Windows takes
            // the copy of the File Explorer key for the real one, which it
            // protects, and refuses to delete it.
            let name = format!(r"Software\Migrasoft test {test} {}", std::process::id());
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(&name)
                .unwrap();
            Self { name, key }
        }
        /// Stores `value` for the setting `id` the way Windows stores it.
        fn set(&self, id: &str, value: impl Into<Value>) {
            use winreg::{RegValue, enums::*};
            let rule = rule(id).unwrap();
            let (key, _) = self.key.create_subkey(rule.key).unwrap();
            let vtype = match rule.encoding {
                settings::Encoding::Dword => REG_DWORD,
                settings::Encoding::DecimalString | settings::Encoding::Text => REG_SZ,
                settings::Encoding::System => panic!("{id} is not kept in the registry"),
            };
            let bytes = settings::encode(rule, &value.into()).unwrap();
            key.set_raw_value(
                rule.value,
                &RegValue {
                    bytes: bytes.into(),
                    vtype,
                },
            )
            .unwrap();
        }
        fn raw(&self, id: &str) -> winreg::RegValue<'static> {
            let rule = rule(id).unwrap();
            self.key
                .open_subkey(rule.key)
                .unwrap()
                .get_raw_value(rule.value)
                .unwrap()
        }
    }
    #[cfg(windows)]
    impl Drop for ScratchKey {
        fn drop(&mut self) {
            use winreg::{RegKey, enums::HKEY_CURRENT_USER};
            let removed = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.name);
            // A key left behind is litter in the user's registry, so the test
            // fails for it, unless it is failing already.
            if !std::thread::panicking() {
                removed.expect("the test's own key could not be removed");
            }
        }
    }

    /// The guard on the tests themselves: one whose key cannot be removed fails.
    #[cfg(windows)]
    #[test]
    #[should_panic(expected = "could not be removed")]
    fn a_test_that_cannot_remove_its_own_key_fails() {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let scratch = ScratchKey::new("guard");
        // Gone already, so that removing it afterwards reports a failure.
        RegKey::predef(HKEY_CURRENT_USER)
            .delete_subkey_all(&scratch.name)
            .unwrap();
    }

    /// The real registry code, on a key of the test's own: nothing of this PC's is changed.
    #[cfg(windows)]
    #[test]
    fn settings_are_written_to_the_registry_in_the_form_windows_keeps_them() {
        use winreg::enums::*;
        let scratch = ScratchKey::new("apply");
        // A number, and a number Windows keeps as text.
        let this_pc = [("theme.apps_light", 1), ("mouse.sensitivity", 10)];
        let old_pc = [("theme.apps_light", 0), ("mouse.sensitivity", 14)];
        for (id, value) in this_pc {
            scratch.set(id, value);
        }
        let mut registry = Registry {
            root: scratch
                .key
                .open_subkey_with_flags("", KEY_ALL_ACCESS)
                .unwrap(),
        };
        let carried = carry(&mut registry, &snapshot(&old_pc), &snapshot(&this_pc)).unwrap();
        assert_eq!(
            (
                carried.status,
                carried.changed.len(),
                carried.detail.as_str()
            ),
            (Status::Applied, 2, "")
        );

        let theme = scratch.raw("theme.apps_light");
        assert_eq!(
            (theme.vtype, &theme.bytes[..]),
            (REG_DWORD, &[0u8, 0, 0, 0][..])
        );
        let speed = scratch.raw("mouse.sensitivity");
        let text: Vec<u8> = "14\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!((speed.vtype, &speed.bytes[..]), (REG_SZ, &text[..]));
    }

    #[cfg(windows)]
    #[test]
    fn text_is_written_as_text_and_a_setting_a_new_pc_lacks_is_created() {
        use winreg::enums::*;
        let scratch = ScratchKey::new("text");
        scratch.set("region.short_date", "M/d/yyyy");
        // Another setting in the taskbar's key, so that the key is there, as it
        // is on every PC. The taskbar alignment itself has no value: a new PC
        // has none until someone changes it, and Windows then centres it.
        scratch.set("explorer.hidden", 1);
        let mut registry = Registry {
            root: scratch
                .key
                .open_subkey_with_flags("", KEY_ALL_ACCESS)
                .unwrap(),
        };
        let this_pc = |date: &str, alignment: u32| {
            let mut pc = snapshot(&[("explorer.hidden", 1), ("taskbar.alignment", alignment)]);
            pc.omitted.remove("region.short_date");
            pc.values.insert("region.short_date".into(), date.into());
            pc
        };
        let (new_pc, old_pc) = (this_pc("M/d/yyyy", 1), this_pc("dd/MM/yyyy", 0));
        assert_eq!(
            registry.read(rule("taskbar.alignment").unwrap()).unwrap(),
            1.into(),
            "no value reads as what Windows does without one"
        );

        let carried = carry(&mut registry, &old_pc, &new_pc).unwrap();
        assert_eq!(
            (carried.status, carried.changed.len(), carried.same),
            (Status::Applied, 2, 1),
            "{}",
            carried.detail
        );
        let date = scratch.raw("region.short_date");
        let text: Vec<u8> = "dd/MM/yyyy\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!((date.vtype, &date.bytes[..]), (REG_SZ, &text[..]));
        let alignment = scratch.raw("taskbar.alignment");
        assert_eq!(
            (alignment.vtype, &alignment.bytes[..]),
            (REG_DWORD, &[0u8, 0, 0, 0][..])
        );

        // And back again, as when a later write fails: the value stays, now
        // saying outright what Windows did without it.
        let back = carry(&mut registry, &new_pc, &old_pc).unwrap();
        assert_eq!(back.status, Status::Applied, "{}", back.detail);
        assert_eq!(scratch.raw("taskbar.alignment").bytes[..], [1, 0, 0, 0]);
    }

    /// A number stored in a form this app would not write is not one it can
    /// put back exactly, so it is not listed as a setting of this PC at all,
    /// and cannot stop the other settings from being applied.
    #[cfg(windows)]
    #[test]
    fn a_number_stored_oddly_is_read_by_neither_the_listing_nor_the_writing_code() {
        use winreg::{RegValue, enums::*};
        let scratch = ScratchKey::new("odd");
        let rule = rule("mouse.sensitivity").unwrap();
        let (key, _) = scratch.key.create_subkey(rule.key).unwrap();
        let odd: Vec<u8> = "010\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(settings::stored_value(rule, &REG_SZ, &odd).is_none());
        key.set_raw_value(
            rule.value,
            &RegValue {
                bytes: odd.into(),
                vtype: REG_SZ,
            },
        )
        .unwrap();
        let mut registry = Registry {
            root: scratch
                .key
                .open_subkey_with_flags("", KEY_ALL_ACCESS)
                .unwrap(),
        };
        assert!(registry.read(rule).is_err());
        let plain: Vec<u8> = "10\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(
            settings::stored_value(rule, &REG_SZ, &plain),
            Some(10.into())
        );
    }

    #[cfg(windows)]
    #[test]
    fn text_stored_without_its_ending_is_still_read_and_replaced() {
        use winreg::{RegValue, enums::*};
        let scratch = ScratchKey::new("unterminated");
        let rule = rule("region.decimal").unwrap();
        let (key, _) = scratch.key.create_subkey(rule.key).unwrap();
        key.set_raw_value(
            rule.value,
            &RegValue {
                bytes: ".".encode_utf16().flat_map(u16::to_le_bytes).collect(),
                vtype: REG_SZ,
            },
        )
        .unwrap();
        let mut registry = Registry {
            root: scratch
                .key
                .open_subkey_with_flags("", KEY_ALL_ACCESS)
                .unwrap(),
        };
        assert_eq!(registry.read(rule).unwrap(), ".".into());
        registry.replace(rule, &".".into(), &",".into()).unwrap();
        assert_eq!(registry.read(rule).unwrap(), ",".into());
        // What is there is checked first, for text as for numbers.
        assert!(registry.replace(rule, &".".into(), &";".into()).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_setting_this_pc_does_not_have_stops_the_rest_from_being_written() {
        let scratch = ScratchKey::new("missing");
        scratch.set("theme.apps_light", 1);
        // The snapshot says this PC has a pointer speed, but its registry does not.
        let this_pc = [("theme.apps_light", 1), ("mouse.sensitivity", 10)];
        let old_pc = [("theme.apps_light", 0), ("mouse.sensitivity", 14)];
        let mut registry = Registry {
            root: scratch
                .key
                .open_subkey_with_flags("", winreg::enums::KEY_ALL_ACCESS)
                .unwrap(),
        };
        let carried = carry(&mut registry, &snapshot(&old_pc), &snapshot(&this_pc)).unwrap();
        assert_eq!(carried.status, Status::NoChanges);
        assert!(!carried.detail.is_empty());
        assert_eq!(scratch.raw("theme.apps_light").bytes[..], [1, 0, 0, 0]);
    }

    /// The check that stopped every real restore: it must pass on a PC this app supports.
    #[cfg(windows)]
    #[test]
    fn this_pc_is_one_the_settings_can_be_applied_on() {
        if settings::windows_build().unwrap() >= 22621 {
            check_destination().unwrap();
        } else {
            assert!(check_destination().is_err());
        }
    }

    /// Reads this PC's real settings twice, by the code that lists them and by
    /// the code that checks each one before writing it. Writes nothing.
    #[cfg(windows)]
    #[test]
    fn what_is_listed_for_this_pc_is_what_the_writing_code_finds_there() {
        let pc = settings::capture().unwrap();
        let mut registry = Registry::signed_in_user();
        let mut checked = 0;
        for (id, listed) in &pc.values {
            // Only the settings this app writes are read that way.
            let Ok(rule) = rule(id) else { continue };
            assert_eq!(&registry.read(rule).unwrap(), listed, "{id}");
            checked += 1;
        }
        assert!(checked > 0, "no setting could be checked");
    }

    /// Changes real settings of the signed-in user and puts them back, so it
    /// runs only on the CI runner, whose desktop is nobody's.
    #[cfg(windows)]
    #[test]
    fn real_settings_are_changed_and_put_back_on_the_ci_runner() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let before = settings::capture().unwrap();
        let mut wanted = before.clone();
        // Text, and a setting that a new PC has no value for until it is changed.
        let date = match before.values.get("region.short_date") {
            Some(Value::Text(date)) if date == "yyyy-MM-dd" => "dd/MM/yyyy",
            _ => "yyyy-MM-dd",
        };
        wanted.omitted.remove("region.short_date");
        wanted
            .values
            .insert("region.short_date".into(), date.into());
        let centred = before.values.get("taskbar.alignment") != Some(&0.into());
        wanted.omitted.remove("taskbar.alignment");
        wanted
            .values
            .insert("taskbar.alignment".into(), u32::from(!centred).into());

        let mut registry = Registry::signed_in_user();
        let carried = carry(&mut registry, &wanted, &before).unwrap();
        // A runner whose Windows has no taskbar key lists that one by hand.
        assert_eq!(carried.status, Status::Applied, "{}", carried.detail);
        assert!(!carried.changed.is_empty());
        let after = settings::capture().unwrap();
        for change in &carried.changed {
            assert_eq!(
                after.values.get(&change.id),
                Some(&change.after),
                "{}",
                change.id
            );
        }
        migrasoft_winfs::user_preferences::announce(
            migrasoft_winfs::user_preferences::Changed::Region,
        );

        let back = carry(&mut registry, &before, &after).unwrap();
        assert_eq!(back.status, Status::Applied, "{}", back.detail);
        assert_eq!(settings::capture().unwrap().values, before.values);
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
