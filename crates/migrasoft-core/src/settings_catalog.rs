//! Windows 11 settings coverage and destination review. Catalog entries are
//! informational. All preference writes go through the typed checkpoint path.
use crate::settings::Snapshot;
#[cfg(any(windows, test))]
use crate::settings::{self, RULES};
use serde::Serialize;
#[cfg(any(windows, test))]
use std::collections::{BTreeMap, BTreeSet};
use std::io;

#[cfg(any(windows, test))]
const DATA: &str = include_str!("../catalog/windows-backup-11.txt");
#[cfg(any(windows, test))]
const MIN_BUILD: u32 = 22621;

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    Any,
    Review,
    Touch,
    Pen,
    Mouse,
    Displays,
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Workflow {
    Manual,
    Apps,
    Policy,
    Privacy,
    Identity,
    Credentials,
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug)]
struct Group {
    id: &'static str,
    location: &'static str,
    gate: Gate,
    workflow: Workflow,
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug)]
struct Item {
    group: Group,
    key: &'static str,
    label: &'static str,
    rule: Option<&'static str>,
}

#[cfg(any(windows, test))]
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid Windows settings catalog",
    )
}

#[cfg(any(windows, test))]
fn identifier(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

#[cfg(any(windows, test))]
fn items() -> io::Result<Vec<Item>> {
    let mut result = Vec::new();
    let mut group = None;
    let mut ids = BTreeSet::new();
    let mut groups = BTreeSet::new();
    for line in DATA
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<_> = line.split('|').collect();
        if let [heading, location, gate, workflow] = fields.as_slice() {
            let id = heading.strip_prefix('@').ok_or_else(invalid)?;
            if !identifier(id) || location.is_empty() || !groups.insert(id) {
                return Err(invalid());
            }
            let gate = match *gate {
                "any" => Gate::Any,
                "review" => Gate::Review,
                "touch" => Gate::Touch,
                "pen" => Gate::Pen,
                "mouse" => Gate::Mouse,
                "displays" => Gate::Displays,
                _ => return Err(invalid()),
            };
            let workflow = match *workflow {
                "manual" => Workflow::Manual,
                "inventory" => Workflow::Apps,
                "policy" => Workflow::Policy,
                "privacy" => Workflow::Privacy,
                "identity" => Workflow::Identity,
                "credentials" => Workflow::Credentials,
                _ => return Err(invalid()),
            };
            group = Some(Group {
                id,
                location,
                gate,
                workflow,
            });
        } else {
            let (key, label, rule) = match fields.as_slice() {
                [key, label] => (*key, *label, None),
                [key, label, rule] if RULES.iter().any(|r| r.id == *rule) => {
                    (*key, *label, Some(*rule))
                }
                _ => return Err(invalid()),
            };
            let group = group.ok_or_else(invalid)?;
            if !identifier(key) || label.is_empty() || !ids.insert((group.id, key)) {
                return Err(invalid());
            }
            result.push(Item {
                group,
                key,
                label,
                rule,
            });
        }
    }
    Ok(result)
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Restorable,
    CaptureOnly,
    Manual,
    OtherWorkflow,
    Excluded,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Applicability {
    Available,
    HardwareUnavailable,
    NeedsReview,
    UnsupportedBuild,
    Unavailable,
    PolicyOrProfile,
}

#[derive(Debug, Serialize)]
pub struct CatalogRow {
    pub id: String,
    pub group: &'static str,
    pub label: &'static str,
    pub location: &'static str,
    pub disposition: Disposition,
    pub applicability: Applicability,
    pub action: &'static str,
    pub setting_id: Option<&'static str>,
    pub archived_value: Option<u32>,
    pub local_value: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Coverage {
    pub build: Option<u32>,
    pub archive_schema: Option<u32>,
    pub captured_rules: usize,
    pub writable_rules: usize,
    pub rows: Vec<CatalogRow>,
}

#[cfg(any(windows, test))]
#[derive(Debug, Default)]
struct Target {
    build: Option<u32>,
    mouse: bool,
    touch: bool,
    pen: bool,
    displays: i32,
}

#[cfg(any(windows, test))]
impl Target {
    fn applicability(&self, gate: Gate) -> Applicability {
        use Applicability::*;
        if self.build.is_none_or(|b| b < MIN_BUILD) {
            return UnsupportedBuild;
        }
        match gate {
            Gate::Touch if !self.touch => HardwareUnavailable,
            Gate::Pen if !self.pen => HardwareUnavailable,
            Gate::Mouse if !self.mouse => HardwareUnavailable,
            Gate::Displays if self.displays < 2 => HardwareUnavailable,
            Gate::Review => NeedsReview,
            _ => Available,
        }
    }
}

#[cfg(any(windows, test))]
fn report(
    items: &[Item],
    target: &Target,
    archived: Option<&Snapshot>,
    local: &Snapshot,
    eligibility: &BTreeMap<&str, Applicability>,
) -> Coverage {
    let rows = items.iter().map(|item| {
        let rule = item.rule.and_then(|id| RULES.iter().find(|rule| rule.id == id));
        let (disposition, action) = if let Some(rule) = rule {
            if settings::writable(rule) {
                (Disposition::Restorable, "Compare the encrypted backup with this PC. Select applicable changes and review the recovery checkpoint before applying.")
            } else {
                (Disposition::CaptureOnly, "Compare the archived observation and set the preference through its Windows settings page.")
            }
        } else {
            match item.group.workflow {
                Workflow::Manual => (Disposition::Manual, "Record the preference on the old PC and review the same option on the destination. Availability can depend on Windows, the device or an installed app."),
                Workflow::Apps => (Disposition::OtherWorkflow, "Capture the application inventory and use the reviewed offline installer catalog for supported apps."),
                Workflow::Identity => (Disposition::OtherWorkflow, "Sign in on the destination through Windows Accounts using the provider's identity verification."),
                Workflow::Credentials => (Disposition::OtherWorkflow, "Use the network administrator's approved profile or the credential provider's supported import. Reauthenticate where required."),
                Workflow::Policy => (Disposition::Excluded, "Review the destination's Windows policy or consult its administrator before changing this setting."),
                Workflow::Privacy => (Disposition::Excluded, "Review this privacy or sync choice locally. Migrasoft leaves it under your control."),
            }
        };
        let archived_value = archived.and_then(|s| item.rule.and_then(|id| s.values.get(id))).copied();
        let local_value = item.rule.and_then(|id| local.values.get(id)).copied();
        let mut applicability = target.applicability(item.group.gate);
        if !matches!(applicability, Applicability::UnsupportedBuild | Applicability::HardwareUnavailable) {
            if let Some(id) = item.rule {
                applicability = if local_value.is_none() { Applicability::Unavailable }
                    else { eligibility.get(id).copied().unwrap_or(Applicability::Available) };
            } else if matches!(disposition, Disposition::Manual|Disposition::Excluded) {
                applicability = Applicability::NeedsReview;
            }
        }
        CatalogRow { id: format!("{}.{}", item.group.id, item.key), group: item.group.id, label: item.label,
            location: item.group.location, disposition, applicability, action, setting_id: item.rule, archived_value, local_value }
    }).collect();
    Coverage {
        build: target.build,
        archive_schema: archived.map(|s| s.schema),
        captured_rules: RULES.len(),
        writable_rules: RULES.iter().filter(|rule| settings::writable(rule)).count(),
        rows,
    }
}

pub fn coverage(archived: Option<&Snapshot>) -> io::Result<Coverage> {
    #[cfg(windows)]
    {
        let items = items()?;
        let local = settings::capture()?;
        if let Some(archived) = archived {
            archived.validate()?;
        }
        let inputs = migrasoft_winfs::user_preferences::input_capabilities();
        let target = Target {
            build: settings::windows_build().ok(),
            mouse: inputs.mouse,
            touch: inputs.touch,
            pen: inputs.pen,
            displays: inputs.displays,
        };
        let eligibility = crate::preference_restore::destination_eligibility(&local);
        Ok(report(&items, &target, archived, &local, &eligibility))
    }
    #[cfg(not(windows))]
    {
        let _ = archived;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows settings coverage requires Windows",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CURRENT_SCHEMA, Observation};

    #[test]
    fn all_rules_have_a_catalog_disposition() {
        let items = items().unwrap();
        assert_eq!(items.len(), 281);
        for rule in RULES {
            assert!(
                items.iter().any(|item| item.rule == Some(rule.id)),
                "Missing {}",
                rule.id
            );
        }
        assert!(
            items
                .iter()
                .filter(|item| item.group.workflow == Workflow::Credentials)
                .all(|item| item.rule.is_none())
        );
    }

    #[test]
    fn review_separates_capture_hardware_policy_and_manual_workflows() {
        let items = items().unwrap();
        let mut local = Snapshot {
            schema: CURRENT_SCHEMA,
            values: BTreeMap::new(),
            omitted: RULES
                .iter()
                .map(|rule| (rule.id.into(), Observation::Unavailable))
                .collect(),
        };
        for id in ["theme.apps_light", "touch.feedback", "gaming.game_mode"] {
            local.omitted.remove(id);
            local.values.insert(id.into(), 1);
        }
        let target = Target {
            build: Some(26100),
            ..Target::default()
        };
        let state = BTreeMap::from([("theme.apps_light", Applicability::PolicyOrProfile)]);
        let coverage = report(&items, &target, Some(&local), &local, &state);
        let row = |id: &str| coverage.rows.iter().find(|row| row.id == id).unwrap();
        assert_eq!(
            row("colors.apps").applicability,
            Applicability::PolicyOrProfile
        );
        assert_eq!(
            row("touch_feedback.indicator").applicability,
            Applicability::HardwareUnavailable
        );
        assert_eq!(
            row("game_mode.enabled").disposition,
            Disposition::CaptureOnly
        );
        assert_eq!(
            row("wifi_credentials.profiles").disposition,
            Disposition::OtherWorkflow
        );
        assert_eq!(
            row("updates.early_updates").disposition,
            Disposition::Excluded
        );
        assert_eq!(row("colors.apps").archived_value, Some(1));
        assert_ne!(row("history.tracking").disposition, Disposition::Restorable);
    }
}
