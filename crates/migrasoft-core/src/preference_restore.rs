//! Experimental current-user numeric preference writes. No elevation, arbitrary keys,
//! key creation, deletion, or cross-user restoration. Registry readback is not
//! proof of effective shell behavior. Not atomic against external registry writers.
use crate::{
    repository::Repository,
    settings::{self, RULES, Rule, Snapshot},
};
#[cfg(any(windows, test))]
use serde::Deserialize;
use serde::Serialize;
use std::{collections::BTreeSet, io};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(any(windows, test), derive(Deserialize))]
#[cfg_attr(any(windows, test), serde(deny_unknown_fields))]
pub struct Change {
    pub id: String,
    pub label: String,
    pub before: u32,
    pub after: u32,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Preview {
    pub generation: String,
    pub changes: Vec<Change>,
    pub approval: String,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Applied,
    NoChanges,
    RolledBack,
    RecoveryRequired,
}
#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub checkpoint: String,
    pub status: Status,
    pub detail: String,
}
fn bad(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn rule(id: &str) -> io::Result<&'static Rule> {
    RULES
        .iter()
        .find(|r| r.id == id && settings::writable(r))
        .ok_or_else(|| bad("preference is not in the write allowlist"))
}
fn valid_generation(generation: &str) -> bool {
    generation.len() == 32
        && generation
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
/// Refuse absent/invalid/unchanged values, duplicate selections and capture-only rules.
/// Canonical ordering makes approval independent of checkbox order.
pub fn plan(
    generation: &str,
    source: &Snapshot,
    current: &Snapshot,
    ids: &[String],
) -> io::Result<Preview> {
    source.validate()?;
    current.validate()?;
    if !valid_generation(generation) {
        return Err(bad("invalid generation identity"));
    }
    if ids.is_empty() || ids.len() > RULES.len() {
        return Err(bad("select at least one eligible preference"));
    }
    let mut seen = BTreeSet::new();
    let mut changes = Vec::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(bad("duplicate preference selection"));
        }
        let r = rule(id)?;
        let before = *current
            .values
            .get(id)
            .ok_or_else(|| bad("destination preference unavailable"))?;
        let after = *source
            .values
            .get(id)
            .ok_or_else(|| bad("source preference unavailable"))?;
        if before == after {
            return Err(bad("selected preference is unchanged"));
        }
        changes.push(Change {
            id: id.clone(),
            label: r.label.into(),
            before,
            after,
        });
    }
    changes.sort_by(|a, b| a.id.cmp(&b.id));
    let bytes = serde_json::to_vec(&("migrasoft-preference-restore-v1", generation, &changes))
        .map_err(io::Error::other)?;
    Ok(Preview {
        generation: generation.into(),
        changes,
        approval: blake3::hash(&bytes).to_hex().to_string(),
    })
}

#[cfg(any(windows, test))]
trait Store {
    fn read(&mut self, r: &Rule) -> io::Result<u32>;
    /// Compare then write; no atomic registry compare-and-swap is provided.
    fn replace(&mut self, r: &Rule, expected: u32, value: u32) -> io::Result<()>;
}
#[cfg(any(windows, test))]
fn apply<S: Store>(store: &mut S, preview: &Preview, checkpoint: String) -> Outcome {
    let mut applied = Vec::new();
    let mut uncertain: Option<&Change> = None;
    let result = (|| -> io::Result<()> {
        // Verify every selected precondition before the first write.
        for c in &preview.changes {
            if store.read(rule(&c.id)?)? != c.before {
                return Err(bad("destination changed after preview"));
            }
        }
        for c in &preview.changes {
            // A failed write is ambiguous: inspect but never compensate that write automatically.
            uncertain = Some(c);
            store.replace(rule(&c.id)?, c.before, c.after)?;
            uncertain = None;
            applied.push(c);
            if store.read(rule(&c.id)?)? != c.after {
                return Err(bad("registry readback mismatch"));
            }
        }
        for c in &preview.changes {
            if store.read(rule(&c.id)?)? != c.after {
                return Err(bad("destination changed during apply"));
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => Outcome { checkpoint, status: Status::Applied, detail: "Preference values verified. Some shell settings take effect after sign-out or application restart.".into() },
        Err(e) => {
            let mut clean = uncertain.is_none_or(|c| rule(&c.id).and_then(|r| store.read(r)).is_ok_and(|v| v == c.before));
            let had_writes = !applied.is_empty();
            for c in applied.into_iter().rev() {
                let recovery = (|| -> io::Result<()> {
                    let r = rule(&c.id)?;
                    match store.read(r)? {
                        v if v == c.before => Ok(()),
                        v if v == c.after => { store.replace(r, c.after, c.before)?; if store.read(r)? != c.before { return Err(bad("rollback verification failed")); } Ok(()) },
                        _ => Err(bad("concurrent preference change; left untouched")),
                    }
                })();
                if recovery.is_err() { clean = false; }
            }
            Outcome { checkpoint, status: if !clean { Status::RecoveryRequired } else if had_writes { Status::RolledBack } else { Status::NoChanges }, detail: e.to_string() }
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
fn check_current_value(store: &mut Registry, r: &Rule, expected: u32) -> io::Result<()> {
    use winreg::{RegKey, enums::*};
    if r.encoding != settings::Encoding::System {
        let _writable = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(r.key, KEY_READ | KEY_SET_VALUE)?;
    }
    if store.read(r)? != expected {
        return Err(bad("The destination setting changed"));
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn destination_eligibility(
    local: &Snapshot,
) -> std::collections::BTreeMap<&'static str, crate::settings_catalog::Applicability> {
    use crate::settings_catalog::Applicability;
    let eligible = check_destination()
        .and_then(|()| ProfileBinding::current())
        .is_ok();
    let mut store = Registry;
    RULES
        .iter()
        .filter(|r| settings::writable(r))
        .map(|rule| {
            let state = match local.values.get(rule.id) {
                None => Applicability::Unavailable,
                Some(_) if !eligible => Applicability::PolicyOrProfile,
                Some(&value) if check_current_value(&mut store, rule, value).is_err() => {
                    Applicability::Unavailable
                }
                Some(_) => Applicability::Available,
            };
            (rule.id, state)
        })
        .collect()
}

pub fn compare_for_restore(
    repo: &Repository,
    generation: &str,
) -> io::Result<Vec<settings::Comparison>> {
    let source = repo.read_settings(generation)?;
    let current = settings::capture()?;
    let rows = settings::compare(&source, &current)?;
    #[cfg(windows)]
    {
        use crate::settings_catalog::Applicability;
        let eligibility = destination_eligibility(&current);
        Ok(rows
            .into_iter()
            .map(|mut row| {
                if row.writable {
                    row.unavailable_reason = match eligibility.get(row.id.as_str()) {
                        Some(Applicability::Available) => None,
                        Some(Applicability::PolicyOrProfile) => {
                            Some("Windows profile, build or policy blocks automatic restoration")
                        }
                        _ => Some("Destination setting is unavailable or read-only"),
                    };
                    row.writable = row.unavailable_reason.is_none();
                }
                row
            })
            .collect())
    }
    #[cfg(not(windows))]
    Ok(rows)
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

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileBinding {
    sid: String,
    volume: String,
    serial: u32,
    directory_id: u64,
}

#[cfg(windows)]
impl ProfileBinding {
    fn current() -> io::Result<Self> {
        let identity = crate::profile_identity::current()?;
        if !identity.eligible {
            return Err(bad("An eligible non-elevated current profile is required"));
        }
        let path = crate::repository::existing_dir(std::path::Path::new(&identity.token_profile))?;
        let directory = migrasoft_winfs::open_directory_guard(&path)?;
        let volume = migrasoft_winfs::volume::directory_volume(&directory)?;
        let id = migrasoft_winfs::inspect(&directory)?.0;
        if !matches!(volume.drive_type, 2 | 3) || volume.serial != id.volume_serial {
            return Err(bad("Could not bind the current profile to a local volume"));
        }
        Ok(Self {
            sid: identity.sid,
            volume: volume.guid_root,
            serial: id.volume_serial,
            directory_id: id.file_index,
        })
    }
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Checkpoint {
    generation: String,
    profile: ProfileBinding,
    changes: Vec<Change>,
}

#[cfg(any(windows, test))]
impl Checkpoint {
    pub(crate) fn validate(&self) -> io::Result<()> {
        if !valid_generation(&self.generation)
            || !crate::profile_map::valid_account_sid(&self.profile.sid)
            || self.profile.volume.is_empty()
            || self.profile.volume.len() > 128
            || self.changes.is_empty()
            || self.changes.len() > RULES.len()
        {
            return Err(bad("Invalid preference checkpoint"));
        }
        let mut previous = "";
        for change in &self.changes {
            let rule = rule(&change.id)?;
            if change.id.as_str() <= previous
                || change.label != rule.label
                || change.before == change.after
                || !settings::valid_value(rule, change.before)
                || !settings::valid_value(rule, change.after)
            {
                return Err(bad("Invalid preference checkpoint change"));
            }
            previous = &change.id;
        }
        Ok(())
    }

    fn requires_profile(&self, profile: &ProfileBinding) -> io::Result<()> {
        if &self.profile != profile {
            return Err(bad(
                "Checkpoint belongs to a different Windows profile or volume",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryState {
    AtOriginalValue,
    CanRestore,
    Conflict,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecoveryChange {
    pub change: Change,
    pub current: Option<u32>,
    pub state: RecoveryState,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecoveryPreview {
    pub checkpoint: String,
    pub changes: Vec<RecoveryChange>,
    pub approval: String,
}

#[cfg(any(windows, test))]
fn recovery_plan<S: Store>(
    repo: &Repository,
    checkpoint: &str,
    record: &Checkpoint,
    store: &mut S,
) -> io::Result<RecoveryPreview> {
    let mut changes = Vec::new();
    for change in &record.changes {
        let current = store.read(rule(&change.id)?).ok();
        let state = match current {
            Some(value) if value == change.before => RecoveryState::AtOriginalValue,
            Some(value) if value == change.after => RecoveryState::CanRestore,
            Some(_) => RecoveryState::Conflict,
            None => RecoveryState::Unavailable,
        };
        changes.push(RecoveryChange {
            change: change.clone(),
            current,
            state,
        });
    }
    let bytes =
        serde_json::to_vec(&("recover", checkpoint, record, &changes)).map_err(io::Error::other)?;
    Ok(RecoveryPreview {
        checkpoint: checkpoint.into(),
        changes,
        approval: repo.preference_approval(&bytes)?,
    })
}

#[cfg(any(windows, test))]
fn recover<S: Store>(store: &mut S, preview: &RecoveryPreview) -> io::Result<Outcome> {
    let candidates: Vec<_> = preview
        .changes
        .iter()
        .filter(|entry| entry.state == RecoveryState::CanRestore)
        .map(|entry| &entry.change)
        .collect();
    if candidates.is_empty() {
        return Err(bad("No approved preferences are eligible for recovery"));
    }
    let result = (|| -> io::Result<()> {
        for change in &candidates {
            if store.read(rule(&change.id)?)? != change.after {
                return Err(bad("Preference changed since approval"));
            }
        }
        for change in candidates.into_iter().rev() {
            let rule = rule(&change.id)?;
            store.replace(rule, change.after, change.before)?;
            if store.read(rule)? != change.before {
                return Err(bad("Preference recovery readback failed"));
            }
        }
        Ok(())
    })();
    let (status, detail) = match result {
        Ok(()) => (Status::RolledBack, "Eligible registry values returned to their original values. Skipped values were left in place.".into()),
        Err(error) => (Status::RecoveryRequired, format!("{error}. Preview the checkpoint again to reconcile remaining values.")),
    };
    Ok(Outcome {
        checkpoint: preview.checkpoint.clone(),
        status,
        detail,
    })
}

pub fn preview(repo: &Repository, generation: &str, ids: &[String]) -> io::Result<Preview> {
    let p = plan(
        generation,
        &repo.read_settings(generation)?,
        &settings::capture()?,
        ids,
    )?;
    #[cfg(windows)]
    {
        let mut p = p;
        let profile = ProfileBinding::current()?;
        check_destination()?;
        let mut store = Registry;
        for c in &p.changes {
            check_current_value(&mut store, rule(&c.id)?, c.before)?;
        }
        p.approval = apply_approval(repo, &p, &profile)?;
        Ok(p)
    }
    #[cfg(not(windows))]
    Ok(p)
}

#[cfg(windows)]
fn apply_approval(
    repo: &Repository,
    preview: &Preview,
    profile: &ProfileBinding,
) -> io::Result<String> {
    let bytes = serde_json::to_vec(&("apply", preview, profile)).map_err(io::Error::other)?;
    repo.preference_approval(&bytes)
}

#[cfg(windows)]
static PREFERENCE_WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(windows)]
pub fn execute(
    repo: &Repository,
    generation: &str,
    ids: &[String],
    approval: &str,
) -> io::Result<Outcome> {
    let _write = PREFERENCE_WRITES
        .lock()
        .map_err(|_| bad("Preference writer is unavailable"))?;
    let source = repo.read_settings(generation)?;
    let current = settings::capture()?;
    let p = plan(generation, &source, &current, ids)?;
    let profile = ProfileBinding::current()?;
    if apply_approval(repo, &p, &profile)? != approval {
        return Err(bad("approval is stale; preview again"));
    }
    check_destination()?;
    let mut store = Registry;
    for c in &p.changes {
        check_current_value(&mut store, rule(&c.id)?, c.before)?;
    }
    let record = Checkpoint {
        generation: p.generation.clone(),
        profile,
        changes: p.changes.clone(),
    };
    let checkpoint = repo.save_preference_checkpoint(&record)?;
    repo.with_preference_checkpoint(&checkpoint, |verified| {
        if verified != record {
            return Err(bad("checkpoint verification failed; no writes attempted"));
        }
        verified.requires_profile(&ProfileBinding::current()?)?;
        Ok(apply(&mut store, &p, checkpoint.clone()))
    })
}

pub fn list_checkpoints(repo: &Repository) -> io::Result<Vec<crate::repository::Summary>> {
    #[cfg(windows)]
    {
        repo.preference_checkpoints()
    }
    #[cfg(not(windows))]
    {
        let _ = repo;
        Err(windows_required())
    }
}

#[cfg(windows)]
pub fn preview_recovery(repo: &Repository, checkpoint: &str) -> io::Result<RecoveryPreview> {
    check_destination()?;
    let record = repo.read_preference_checkpoint(checkpoint)?;
    record.requires_profile(&ProfileBinding::current()?)?;
    recovery_plan(repo, checkpoint, &record, &mut Registry)
}

#[cfg(windows)]
pub fn execute_recovery(
    repo: &Repository,
    checkpoint: &str,
    approval: &str,
    confirmed: bool,
) -> io::Result<Outcome> {
    if !confirmed {
        return Err(bad("Explicit preference recovery approval required"));
    }
    let _write = PREFERENCE_WRITES
        .lock()
        .map_err(|_| bad("Preference writer is unavailable"))?;
    check_destination()?;
    repo.with_preference_checkpoint(checkpoint, |record| {
        record.requires_profile(&ProfileBinding::current()?)?;
        let mut store = Registry;
        let plan = recovery_plan(repo, checkpoint, &record, &mut store)?;
        if plan.approval != approval {
            return Err(bad("Recovery observations changed; preview again"));
        }
        recover(&mut store, &plan)
    })
}

#[cfg(not(windows))]
fn windows_required() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "Windows required")
}

#[cfg(not(windows))]
pub fn execute(_: &Repository, _: &str, _: &[String], _: &str) -> io::Result<Outcome> {
    Err(windows_required())
}
#[cfg(not(windows))]
pub fn preview_recovery(_: &Repository, _: &str) -> io::Result<RecoveryPreview> {
    Err(windows_required())
}
#[cfg(not(windows))]
pub fn execute_recovery(_: &Repository, _: &str, _: &str, _: bool) -> io::Result<Outcome> {
    Err(windows_required())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Observation;
    use std::collections::BTreeMap;
    fn snapshot(value: u32) -> Snapshot {
        let mut s = Snapshot {
            schema: 1,
            values: BTreeMap::new(),
            omitted: RULES[..settings::LEGACY_RULE_COUNT]
                .iter()
                .map(|r| (r.id.into(), Observation::Missing))
                .collect(),
        };
        for id in ["theme.apps_light", "theme.system_light"] {
            s.omitted.remove(id);
            s.values.insert(id.into(), value);
        }
        s
    }
    fn ids() -> Vec<String> {
        vec!["theme.system_light".into(), "theme.apps_light".into()]
    }
    fn p() -> Preview {
        plan(&"a".repeat(32), &snapshot(1), &snapshot(0), &ids()).unwrap()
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
            Self {
                data: snapshot(0).values,
                writes: 0,
                fail_at: None,
                concurrent: false,
                ambiguous: false,
            }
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
    fn approval_is_order_independent_and_value_bound() {
        let mut rev = ids();
        rev.reverse();
        let a = p();
        assert_eq!(
            a,
            plan(&"a".repeat(32), &snapshot(1), &snapshot(0), &rev).unwrap()
        );
        assert_ne!(
            a.approval,
            plan(&"b".repeat(32), &snapshot(1), &snapshot(0), &rev)
                .unwrap()
                .approval
        );
        assert_ne!(
            a.approval,
            plan(&"a".repeat(32), &snapshot(0), &snapshot(1), &rev)
                .unwrap()
                .approval
        );
    }
    #[test]
    fn rejects_unavailable_duplicate_capture_only_and_unchanged() {
        let a = snapshot(1);
        let b = snapshot(0);
        for selection in [
            vec![],
            vec!["theme.apps_light".into(); 2],
            vec!["mouse.sensitivity".into()],
            vec!["theme.transparency".into()],
            vec!["arbitrary.key".into()],
        ] {
            assert!(plan(&"a".repeat(32), &a, &b, &selection).is_err());
        }
        assert!(plan(&"a".repeat(32), &a, &a, &ids()).is_err());
    }
    #[test]
    fn decimal_and_new_rule_plan() {
        let mut a = snapshot(1);
        let mut b = snapshot(0);
        for s in [&mut a, &mut b] {
            s.schema = settings::CURRENT_SCHEMA;
            for r in &RULES[settings::LEGACY_RULE_COUNT..] {
                s.omitted.insert(r.id.into(), Observation::Missing);
            }
        }
        for (s, v) in [(&mut a, 1), (&mut b, 0)] {
            for id in [
                "mouse.swap_buttons",
                "explorer.checkbox_selection",
                "start.layout",
            ] {
                s.omitted.remove(id);
                s.values.insert(id.into(), v);
            }
        }
        let p = plan(
            &"a".repeat(32),
            &a,
            &b,
            &[
                "mouse.swap_buttons".into(),
                "explorer.checkbox_selection".into(),
            ],
        )
        .unwrap();
        assert_eq!(p.changes.len(), 2);
        assert!(plan(&"a".repeat(32), &a, &b, &["start.layout".into()]).is_err());
    }
    #[test]
    fn successful_apply() {
        let mut s = Fake::new();
        assert_eq!(
            apply(&mut s, &p(), "checkpoint".into()).status,
            Status::Applied
        );
        assert_eq!(s.data, snapshot(1).values);
    }
    #[test]
    fn preflight_stale_writes_nothing() {
        let mut s = Fake::new();
        s.data.insert("theme.system_light".into(), 1);
        assert_eq!(
            apply(&mut s, &p(), "checkpoint".into()).status,
            Status::NoChanges
        );
        assert_eq!(s.writes, 0);
    }
    #[test]
    fn failed_second_write_rolls_back_first() {
        let mut s = Fake::new();
        s.fail_at = Some(2);
        let result = apply(&mut s, &p(), "checkpoint".into());
        assert_eq!(result.status, Status::RolledBack);
        assert_eq!(result.checkpoint, "checkpoint");
        assert_eq!(s.data, snapshot(0).values);
    }
    #[test]
    fn ambiguous_failed_write_is_not_overwritten() {
        let mut s = Fake::new();
        s.fail_at = Some(2);
        s.ambiguous = true;
        assert_eq!(
            apply(&mut s, &p(), "checkpoint".into()).status,
            Status::RecoveryRequired
        );
        assert_eq!(s.data["theme.system_light"], 1);
        assert_eq!(s.data["theme.apps_light"], 0);
    }
    #[test]
    fn concurrent_change_requires_recovery() {
        let mut s = Fake::new();
        s.fail_at = Some(2);
        s.concurrent = true;
        assert_eq!(
            apply(&mut s, &p(), "checkpoint".into()).status,
            Status::RecoveryRequired
        );
        assert!(!s.data.contains_key("theme.apps_light"));
    }

    fn checkpoint() -> Checkpoint {
        let plan = p();
        Checkpoint {
            generation: plan.generation,
            profile: ProfileBinding {
                sid: "S-1-5-21-1-2-3-1001".into(),
                volume: "test local volume".into(),
                serial: 5,
                directory_id: 23,
            },
            changes: plan.changes,
        }
    }

    #[test]
    fn recovery_checkpoint_survives_reopen_and_excludes_unselected_or_unavailable_values() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("repo");
        let password = b"standalone preference recovery test";
        let (repo, _) = Repository::create(&path, password, false).unwrap();
        let ordinary = repo.backup_settings(&snapshot(0)).unwrap().generation.id;
        let record = checkpoint();
        let source = temp.path().join("source");
        std::fs::create_dir(&source).unwrap();
        let forged = serde_json::json!({"checkpoint": record, "tag": "0".repeat(64)});
        std::fs::write(
            source.join("migrasoft-preference-checkpoint-v1.json"),
            forged.to_string(),
        )
        .unwrap();
        let lookalike = repo.backup(&source).unwrap().generation.id;
        let id = repo.save_preference_checkpoint(&record).unwrap();
        drop(repo);
        let repo = Repository::open(&path, password, false).unwrap();
        let saved = repo.read_preference_checkpoint(&id).unwrap();
        assert_eq!(saved, record);
        assert!(repo.read_preference_checkpoint(&ordinary).is_err());
        assert!(repo.read_settings(&id).is_err());
        assert!(repo.read_preference_checkpoint(&lookalike).is_err());
        let listed = repo.preference_checkpoints().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, id);
        let mut other = record.profile.clone();
        other.directory_id += 1;
        assert!(saved.requires_profile(&other).is_err());
        let mut store = Fake::new();
        store.data.insert("theme.apps_light".into(), 1);
        store.data.remove("theme.system_light");
        store.data.insert("theme.transparency".into(), 1);
        let preview = recovery_plan(&repo, &id, &saved, &mut store).unwrap();
        assert_eq!(preview.changes[0].state, RecoveryState::CanRestore);
        assert_eq!(preview.changes[1].state, RecoveryState::Unavailable);
        assert_eq!(
            recover(&mut store, &preview).unwrap().status,
            Status::RolledBack
        );
        assert_eq!(store.data["theme.apps_light"], 0);
        assert_eq!(store.data["theme.transparency"], 1);
        assert!(!store.data.contains_key("theme.system_light"));
        assert_ne!(
            preview.approval,
            recovery_plan(&repo, &id, &saved, &mut store)
                .unwrap()
                .approval
        );
    }

    #[test]
    fn recovery_can_resume_after_an_ambiguous_write_and_preserves_conflicts() {
        let temp = tempfile::tempdir().unwrap();
        let (repo, _) = Repository::create(
            &temp.path().join("repo"),
            b"preference recovery retry password",
            false,
        )
        .unwrap();
        let record = checkpoint();
        let id = repo.save_preference_checkpoint(&record).unwrap();
        let mut store = Fake::new();
        store.data = snapshot(1).values;
        store.fail_at = Some(1);
        store.ambiguous = true;
        let before = recovery_plan(&repo, &id, &record, &mut store).unwrap();
        assert_eq!(
            recover(&mut store, &before).unwrap().status,
            Status::RecoveryRequired
        );
        let retry = recovery_plan(&repo, &id, &record, &mut store).unwrap();
        assert_ne!(before.approval, retry.approval);
        assert_eq!(retry.changes[1].state, RecoveryState::AtOriginalValue);
        store.data.insert("theme.system_light".into(), 2);
        let conflict = recovery_plan(&repo, &id, &record, &mut store).unwrap();
        assert_eq!(conflict.changes[1].state, RecoveryState::Conflict);
        assert_eq!(
            recover(&mut store, &conflict).unwrap().status,
            Status::RolledBack
        );
        assert_eq!(store.data["theme.system_light"], 2);
    }
}
