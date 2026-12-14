//! Bounded, read-only current-user preference inventory. No arbitrary registry reads or writes.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io};

#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub id: &'static str,
    pub label: &'static str,
    pub key: &'static str,
    pub value: &'static str,
    pub min: u32,
    pub max: u32,
    pub encoding: Encoding,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    DecimalString,
    Dword,
    System,
}
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const MOUSE: &str = r"Control Panel\Mouse";
const KEYBOARD: &str = r"Control Panel\Keyboard";
const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
pub const LEGACY_RULE_COUNT: usize = 9;
const REGISTRY_RULE_COUNT: usize = 27;
pub const CURRENT_SCHEMA: u32 = 3;
const fn system(id: &'static str, label: &'static str, max: u32) -> Rule {
    Rule {
        id,
        label,
        key: "",
        value: "",
        min: 0,
        max,
        encoding: Encoding::System,
    }
}
pub const RULES: &[Rule] = &[
    Rule {
        id: "theme.apps_light",
        label: "Light app theme",
        key: THEME,
        value: "AppsUseLightTheme",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "theme.system_light",
        label: "Light Windows theme",
        key: THEME,
        value: "SystemUsesLightTheme",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "theme.transparency",
        label: "Transparency effects",
        key: THEME,
        value: "EnableTransparency",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "mouse.sensitivity",
        label: "Mouse pointer speed",
        key: MOUSE,
        value: "MouseSensitivity",
        min: 1,
        max: 20,
        encoding: Encoding::DecimalString,
    },
    Rule {
        id: "mouse.swap_buttons",
        label: "Swap mouse buttons",
        key: MOUSE,
        value: "SwapMouseButtons",
        min: 0,
        max: 1,
        encoding: Encoding::DecimalString,
    },
    Rule {
        id: "keyboard.delay",
        label: "Keyboard repeat delay",
        key: KEYBOARD,
        value: "KeyboardDelay",
        min: 0,
        max: 3,
        encoding: Encoding::DecimalString,
    },
    Rule {
        id: "keyboard.speed",
        label: "Keyboard repeat speed",
        key: KEYBOARD,
        value: "KeyboardSpeed",
        min: 0,
        max: 31,
        encoding: Encoding::DecimalString,
    },
    Rule {
        id: "explorer.hide_extensions",
        label: "Hide known file extensions",
        key: EXPLORER,
        value: "HideFileExt",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.hidden",
        label: "Hidden files display",
        key: EXPLORER,
        value: "Hidden",
        min: 1,
        max: 2,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.checkbox_selection",
        label: "Item check boxes",
        key: EXPLORER,
        value: "UseCheckBoxes",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.icons_only",
        label: "Always show icons instead of thumbnails",
        key: EXPLORER,
        value: "IconsOnly",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.type_overlay",
        label: "File icon on thumbnails",
        key: EXPLORER,
        value: "ShowTypeOverlay",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.folder_size_tip",
        label: "Folder size in tips",
        key: EXPLORER,
        value: "FolderContentsInfoTip",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.compressed_color",
        label: "Show compressed and encrypted files in color",
        key: EXPLORER,
        value: "ShowCompColor",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.info_tip",
        label: "Show item information tips",
        key: EXPLORER,
        value: "ShowInfoTip",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.preview_handlers",
        label: "Show preview handlers",
        key: EXPLORER,
        value: "ShowPreviewHandlers",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "explorer.separate_process",
        label: "Separate folder processes",
        key: EXPLORER,
        value: "SeparateProcess",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "start.layout",
        label: "Start layout",
        key: EXPLORER,
        value: "Start_Layout",
        min: 0,
        max: 2,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "start.all_pins",
        label: "Show all Start pins",
        key: r"Software\Microsoft\Windows\CurrentVersion\Start",
        value: "ShowAllPinsList",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "start.recommendations",
        label: "Start tips and recommendations",
        key: EXPLORER,
        value: "Start_IrisRecommendations",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "typing.auto_shift",
        label: "Automatic capitalization",
        key: r"Software\Microsoft\input\Settings",
        value: "EnableAutoShiftEngage",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "typing.double_space",
        label: "Double-space punctuation",
        key: r"Software\Microsoft\input\Settings",
        value: "EnableDoubleTapSpace",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "typing.autocorrect",
        label: "Autocorrect",
        key: r"Software\Microsoft\input\Settings",
        value: "EnableAutocorrection",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "typing.multilingual",
        label: "Multilingual suggestions",
        key: r"Software\Microsoft\input\Settings",
        value: "MultilingualEnabled",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "touch.key_background",
        label: "Touch keyboard key backgrounds",
        key: r"Software\Microsoft\TabletTip\1.7",
        value: "IsKeyBackgroundEnabled",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "touch.key_label_size",
        label: "Touch keyboard key label size",
        key: r"Software\Microsoft\TabletTip\1.7",
        value: "KeyLabelSize",
        min: 0,
        max: 2,
        encoding: Encoding::Dword,
    },
    Rule {
        id: "gaming.game_mode",
        label: "Game Mode",
        key: r"Software\Microsoft\GameBar",
        value: "AutoGameModeEnabled",
        min: 0,
        max: 1,
        encoding: Encoding::Dword,
    },
    system("mouse.wheel_lines", "Vertical wheel lines", u32::MAX),
    system("mouse.wheel_chars", "Horizontal wheel characters", 100),
    system("touch.feedback", "Touch contact indicator", 2),
    system("keys.sticky_on", "Sticky Keys", 1),
    system("keys.sticky_shortcut", "Sticky Keys shortcut", 1),
    system("keys.sticky_indicator", "Sticky Keys taskbar indicator", 1),
    system("keys.sticky_audio", "Sticky Keys modifier sound", 1),
    system("keys.sticky_lock", "Sticky Keys double-press lock", 1),
    system(
        "keys.sticky_two_off",
        "Turn off Sticky Keys with two keys",
        1,
    ),
    system("keys.filter_on", "Filter Keys", 1),
    system("keys.filter_shortcut", "Filter Keys shortcut", 1),
    system("keys.filter_indicator", "Filter Keys taskbar indicator", 1),
    system("keys.filter_audio", "Filter Keys keystroke sound", 1),
    system("keys.toggle_on", "Toggle Keys", 1),
];
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Observation {
    Missing,
    Unavailable,
    Invalid,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub schema: u32,
    pub values: BTreeMap<String, u32>,
    pub omitted: BTreeMap<String, Observation>,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Difference {
    Unchanged,
    Different,
    DestinationMissing,
    DestinationUnavailable,
    SourceUnavailable,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Comparison {
    pub id: String,
    pub label: String,
    pub source: Option<u32>,
    pub destination: Option<u32>,
    pub status: Difference,
    pub writable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<&'static str>,
}
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
pub fn rules_for_schema(schema: u32) -> io::Result<&'static [Rule]> {
    match schema {
        1 => Ok(&RULES[..LEGACY_RULE_COUNT]),
        2 => Ok(&RULES[..REGISTRY_RULE_COUNT]),
        CURRENT_SCHEMA => Ok(RULES),
        _ => Err(invalid("unsupported settings schema")),
    }
}
/// Only fixed low-risk preferences are writable. New shell/typing rules remain capture-only
/// until their effective behavior and applicable policy interactions are verified.
pub fn writable(rule: &Rule) -> bool {
    rule.encoding == Encoding::System
        || RULES[..LEGACY_RULE_COUNT].iter().any(|r| r.id == rule.id)
        || matches!(
            rule.id,
            "explorer.checkbox_selection"
                | "explorer.icons_only"
                | "explorer.type_overlay"
                | "explorer.folder_size_tip"
                | "explorer.compressed_color"
                | "explorer.info_tip"
        )
}
pub fn valid_value(rule: &Rule, value: u32) -> bool {
    (rule.min..=rule.max).contains(&value)
        && (rule.id != "mouse.wheel_lines" || value <= 100 || value == u32::MAX)
}

/// Canonical registry representation. Used for exact rollback of numeric strings.
pub fn encode(rule: &Rule, value: u32) -> Option<Vec<u8>> {
    if !valid_value(rule, value) {
        return None;
    }
    Some(match rule.encoding {
        Encoding::System => return None,
        Encoding::Dword => value.to_le_bytes().to_vec(),
        Encoding::DecimalString => value
            .to_string()
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect(),
    })
}
impl Snapshot {
    pub fn validate(&self) -> io::Result<()> {
        let rules = rules_for_schema(self.schema)?;
        if self.values.len() + self.omitted.len() != rules.len() {
            return Err(invalid("unsupported or incomplete settings snapshot"));
        }
        for rule in rules {
            match (self.values.get(rule.id), self.omitted.get(rule.id)) {
                (Some(v), None) if valid_value(rule, *v) => {}
                (None, Some(_)) => {}
                _ => {
                    return Err(invalid(
                        "invalid preference value or duplicate classification",
                    ));
                }
            }
        }
        Ok(())
    }
}
/// Strict registry value decoding: accepts only the expected encoding and bounded range.
pub fn decode(rule: &Rule, kind: Encoding, bytes: &[u8]) -> Option<u32> {
    if rule.encoding != kind {
        return None;
    }
    let value = match kind {
        Encoding::System => return None,
        Encoding::Dword => u32::from_le_bytes(bytes.try_into().ok()?),
        Encoding::DecimalString => {
            if bytes.len() < 4 || bytes.len() > 24 || !bytes.len().is_multiple_of(2) {
                return None;
            }
            let mut units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect();
            if units.pop() != Some(0) || units.iter().any(|u| !(48..=57).contains(u)) {
                return None;
            }
            String::from_utf16(&units).ok()?.parse::<u32>().ok()?
        }
    };
    valid_value(rule, value).then_some(value)
}
pub fn compare(source: &Snapshot, destination: &Snapshot) -> io::Result<Vec<Comparison>> {
    source.validate()?;
    destination.validate()?;
    Ok(RULES
        .iter()
        .map(|r| {
            let a = source.values.get(r.id).copied();
            let b = destination.values.get(r.id).copied();
            let status = match (a, b) {
                (None, _) => Difference::SourceUnavailable,
                (Some(x), Some(y)) if x == y => Difference::Unchanged,
                (Some(_), Some(_)) => Difference::Different,
                (Some(_), None) if destination.omitted.get(r.id) == Some(&Observation::Missing) => {
                    Difference::DestinationMissing
                }
                _ => Difference::DestinationUnavailable,
            };
            Comparison {
                id: r.id.into(),
                label: r.label.into(),
                source: a,
                destination: b,
                status,
                writable: writable(r),
                unavailable_reason: None,
            }
        })
        .collect())
}
#[cfg(windows)]
pub(crate) fn windows_build() -> io::Result<u32> {
    use winreg::{RegKey, enums::*};
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        KEY_READ | KEY_WOW64_64KEY,
    )?;
    let build: String = key.get_value("CurrentBuildNumber")?;
    build
        .parse()
        .map_err(|_| invalid("Windows build number unavailable"))
}

#[cfg(windows)]
pub fn capture() -> io::Result<Snapshot> {
    use winreg::{RegKey, enums::*};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let mut snapshot = Snapshot {
        schema: CURRENT_SCHEMA,
        values: BTreeMap::new(),
        omitted: BTreeMap::new(),
    };
    for rule in RULES {
        if rule.encoding == Encoding::System {
            match crate::settings_native::read(rule) {
                Ok(value) => {
                    snapshot.values.insert(rule.id.into(), value);
                }
                Err(error) => {
                    let status = if error.kind() == io::ErrorKind::InvalidData {
                        Observation::Invalid
                    } else {
                        Observation::Unavailable
                    };
                    snapshot.omitted.insert(rule.id.into(), status);
                }
            }
            continue;
        }
        let observation = match root
            .open_subkey_with_flags(rule.key, KEY_READ)
            .and_then(|k| k.get_raw_value(rule.value))
        {
            Ok(v) => {
                let encoding = match v.vtype {
                    REG_DWORD => Some(Encoding::Dword),
                    REG_SZ => Some(Encoding::DecimalString),
                    _ => None,
                };
                if let Some(value) = encoding.and_then(|kind| decode(rule, kind, &v.bytes)) {
                    snapshot.values.insert(rule.id.into(), value);
                    continue;
                }
                Observation::Invalid
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Observation::Missing,
            Err(_) => Observation::Unavailable,
        };
        snapshot.omitted.insert(rule.id.into(), observation);
    }
    snapshot.validate()?;
    Ok(snapshot)
}
#[cfg(not(windows))]
pub fn capture() -> io::Result<Snapshot> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows required",
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn empty() -> Snapshot {
        Snapshot {
            schema: 1,
            values: BTreeMap::new(),
            omitted: RULES[..LEGACY_RULE_COUNT]
                .iter()
                .map(|r| (r.id.into(), Observation::Missing))
                .collect(),
        }
    }
    fn set(s: &mut Snapshot, id: &str, v: u32) {
        s.omitted.remove(id);
        s.values.insert(id.into(), v);
    }
    #[test]
    fn strict_dword() {
        let r = &RULES[0];
        assert_eq!(decode(r, Encoding::Dword, &1u32.to_le_bytes()), Some(1));
        assert_eq!(decode(r, Encoding::Dword, &2u32.to_le_bytes()), None);
        assert_eq!(decode(r, Encoding::Dword, &[1]), None);
        assert_eq!(decode(r, Encoding::DecimalString, &[49, 0, 0, 0]), None);
    }
    #[test]
    fn strict_string() {
        let r = &RULES[3];
        for (bytes, expected) in [
            (vec![49, 0, 48, 0, 0, 0], Some(10)),
            (vec![50, 0, 49, 0, 0, 0], None),
            (vec![49, 0], None),
            (vec![49, 0, 0, 0, 0, 0], None),
            (vec![49, 0, 0, 0, 50, 0, 0, 0], None),
        ] {
            assert_eq!(decode(r, Encoding::DecimalString, &bytes), expected);
        }
    }
    #[test]
    fn validation_rejects_unknown_missing_duplicate_range() {
        let mut s = empty();
        assert!(s.validate().is_ok());
        s.omitted.remove(RULES[0].id);
        s.omitted.insert("evil.path".into(), Observation::Missing);
        assert!(s.validate().is_err());
        let mut s = empty();
        s.values.insert(RULES[0].id.into(), 1);
        assert!(s.validate().is_err());
        let mut s = empty();
        set(&mut s, RULES[0].id, 2);
        assert!(s.validate().is_err());
    }
    #[test]
    fn differences_fail_closed() {
        let mut a = empty();
        let mut b = empty();
        set(&mut a, RULES[0].id, 1);
        set(&mut b, RULES[0].id, 0);
        set(&mut a, RULES[1].id, 1);
        set(&mut b, RULES[1].id, 1);
        set(&mut a, RULES[2].id, 0);
        set(&mut a, RULES[3].id, 10);
        b.omitted
            .insert(RULES[3].id.into(), Observation::Unavailable);
        let diff = compare(&a, &b).unwrap();
        assert_eq!(diff[0].status, Difference::Different);
        assert_eq!(diff[1].status, Difference::Unchanged);
        assert_eq!(diff[2].status, Difference::DestinationMissing);
        assert_eq!(diff[3].status, Difference::DestinationUnavailable);
        assert_eq!(diff[4].status, Difference::SourceUnavailable);
    }
    #[test]
    fn rejects_unknown_serialized_fields() {
        assert!(
            serde_json::from_str::<Snapshot>(
                r#"{"schema":1,"values":{},"omitted":{},"registry_path":"evil"}"#
            )
            .is_err()
        );
    }
    #[test]
    fn legacy_and_current_schema_coverage() {
        let old = empty();
        assert!(old.validate().is_ok());
        let mut new = old.clone();
        new.schema = CURRENT_SCHEMA;
        assert!(new.validate().is_err());
        for r in &RULES[LEGACY_RULE_COUNT..] {
            new.omitted.insert(r.id.into(), Observation::Missing);
        }
        assert!(new.validate().is_ok());
        assert_eq!(compare(&old, &new).unwrap().len(), RULES.len());
        assert_eq!(
            compare(&old, &new).unwrap()[LEGACY_RULE_COUNT].status,
            Difference::SourceUnavailable
        );
        new.schema = 4;
        assert!(new.validate().is_err());
    }
    #[test]
    fn catalog_unique_and_roundtrips_boundaries() {
        let mut ids = std::collections::BTreeSet::new();
        let mut paths = std::collections::BTreeSet::new();
        for rule in RULES {
            assert!(ids.insert(rule.id));
            assert!(valid_value(rule, rule.min) && valid_value(rule, rule.max));
            if rule.encoding == Encoding::System {
                continue;
            }
            assert!(paths.insert((
                rule.key.to_ascii_lowercase(),
                rule.value.to_ascii_lowercase()
            )));
            for value in [rule.min, rule.max] {
                let bytes = encode(rule, value).unwrap();
                assert_eq!(decode(rule, rule.encoding, &bytes), Some(value));
            }
            assert!(encode(rule, rule.max + 1).is_none());
        }
        assert_eq!(RULES.iter().filter(|rule| writable(rule)).count(), 29);
        assert!(!valid_value(&RULES[REGISTRY_RULE_COUNT], 101));
    }
    #[cfg(windows)]
    #[test]
    fn live_read_only_capture() {
        capture().unwrap().validate().unwrap();
    }
}
