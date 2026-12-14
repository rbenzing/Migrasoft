//! The Windows settings a backup carries: a fixed list, read for the signed-in
//! user. Nothing outside the list is read.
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
    /// Free text in the registry, such as a date format. `max` is its longest
    /// length in characters.
    Text,
}
/// What a setting holds: a number for most, text for the region formats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(u32),
    Text(String),
}
impl From<u32> for Value {
    fn from(number: u32) -> Self {
        Self::Number(number)
    }
}
impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const MOUSE: &str = r"Control Panel\Mouse";
const KEYBOARD: &str = r"Control Panel\Keyboard";
const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const SEARCH: &str = r"Software\Microsoft\Windows\CurrentVersion\Search";
const DESKTOP: &str = r"Control Panel\Desktop";
const REGION: &str = r"Control Panel\International";
/// Windows allows a format 79 characters.
const MAX_TEXT: u32 = 79;
/// The theme, mouse, keyboard and first File Explorer settings head the list
/// and are all applied on the new PC.
const FIRST_APPLIED: usize = 9;
/// Changes when the list of settings does, so a backup made with another list is refused.
pub const CURRENT_SCHEMA: u32 = 4;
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
const fn dword(
    id: &'static str,
    label: &'static str,
    key: &'static str,
    value: &'static str,
    max: u32,
) -> Rule {
    Rule {
        id,
        label,
        key,
        value,
        min: 0,
        max,
        encoding: Encoding::Dword,
    }
}
/// A number that Windows keeps as text, for the desktop picture.
const fn desktop(id: &'static str, label: &'static str, value: &'static str, max: u32) -> Rule {
    Rule {
        id,
        label,
        key: DESKTOP,
        value,
        min: 0,
        max,
        encoding: Encoding::DecimalString,
    }
}
/// One of the formats on the Region page of Settings.
const fn region(id: &'static str, label: &'static str, value: &'static str) -> Rule {
    Rule {
        id,
        label,
        key: REGION,
        value,
        min: 0,
        max: MAX_TEXT,
        encoding: Encoding::Text,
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
    dword(
        "taskbar.alignment",
        "Taskbar alignment",
        EXPLORER,
        "TaskbarAl",
        1,
    ),
    dword(
        "taskbar.task_view",
        "Task View button",
        EXPLORER,
        "ShowTaskViewButton",
        1,
    ),
    dword(
        "taskbar.search",
        "Taskbar search box",
        SEARCH,
        "SearchboxTaskbarMode",
        3,
    ),
    // Windows refuses a program's write to this one, so it is only listed.
    dword(
        "taskbar.widgets",
        "Widgets button",
        EXPLORER,
        "TaskbarDa",
        1,
    ),
    desktop(
        "desktop.picture_fit",
        "Desktop picture fit",
        "WallpaperStyle",
        22,
    ),
    desktop(
        "desktop.picture_tile",
        "Desktop picture tiling",
        "TileWallpaper",
        1,
    ),
    region("region.short_date", "Short date format", "sShortDate"),
    region("region.long_date", "Long date format", "sLongDate"),
    region("region.short_time", "Short time format", "sShortTime"),
    region("region.long_time", "Long time format", "sTimeFormat"),
    region("region.year_month", "Year and month format", "sYearMonth"),
    region("region.am", "AM symbol", "s1159"),
    region("region.pm", "PM symbol", "s2359"),
    region("region.date_separator", "Date separator", "sDate"),
    region("region.time_separator", "Time separator", "sTime"),
    region("region.date_order", "Date order", "iDate"),
    region("region.clock", "12 or 24 hour clock", "iTime"),
    region("region.hour_zero", "Leading zero in hours", "iTLZero"),
    region(
        "region.first_day",
        "First day of the week",
        "iFirstDayOfWeek",
    ),
    region("region.decimal", "Decimal symbol", "sDecimal"),
    region("region.thousands", "Digit grouping symbol", "sThousand"),
    region("region.grouping", "Digit grouping", "sGrouping"),
    region("region.digits", "Digits after the decimal", "iDigits"),
    region("region.leading_zero", "Leading zero", "iLZero"),
    region(
        "region.negative_number",
        "Negative number format",
        "iNegNumber",
    ),
    region("region.negative_sign", "Negative sign", "sNegativeSign"),
    region("region.list", "List separator", "sList"),
    region("region.measure", "Measurement system", "iMeasure"),
    region("region.currency", "Currency symbol", "sCurrency"),
    region(
        "region.currency_decimal",
        "Currency decimal symbol",
        "sMonDecimalSep",
    ),
    region(
        "region.currency_thousands",
        "Currency grouping symbol",
        "sMonThousandSep",
    ),
    region(
        "region.currency_grouping",
        "Currency digit grouping",
        "sMonGrouping",
    ),
    region(
        "region.currency_digits",
        "Currency digits after the decimal",
        "iCurrDigits",
    ),
    region(
        "region.currency_positive",
        "Positive currency format",
        "iCurrency",
    ),
    region(
        "region.currency_negative",
        "Negative currency format",
        "iNegCurr",
    ),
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
    pub values: BTreeMap<String, Value>,
    pub omitted: BTreeMap<String, Observation>,
}
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
/// True for the settings the app applies on the new PC. The rest are read and
/// listed for the user to set by hand.
pub fn writable(rule: &Rule) -> bool {
    rule.encoding == Encoding::System
        || rule.encoding == Encoding::Text
        || RULES[..FIRST_APPLIED].iter().any(|r| r.id == rule.id)
        || matches!(
            rule.id,
            "explorer.checkbox_selection"
                | "explorer.icons_only"
                | "explorer.type_overlay"
                | "explorer.folder_size_tip"
                | "explorer.compressed_color"
                | "explorer.info_tip"
                | "taskbar.alignment"
                | "taskbar.task_view"
                | "taskbar.search"
                | "desktop.picture_fit"
                | "desktop.picture_tile"
        )
}
/// What Windows does when the setting has no value in the registry, for the
/// settings a new PC starts without. Such a setting is read as this value, and
/// writing another one creates it.
pub fn absent(rule: &Rule) -> Option<u32> {
    match rule.id {
        // Centred, and shown.
        "taskbar.alignment" | "taskbar.task_view" => Some(1),
        _ => None,
    }
}
pub fn valid_value(rule: &Rule, value: &Value) -> bool {
    match (rule.encoding, value) {
        (Encoding::Text, Value::Text(text)) => {
            text.encode_utf16().count() <= rule.max as usize && !text.chars().any(char::is_control)
        }
        (Encoding::Text, Value::Number(_)) | (_, Value::Text(_)) => false,
        (_, Value::Number(number)) => {
            (rule.min..=rule.max).contains(number)
                && (rule.id != "mouse.wheel_lines" || *number <= 100 || *number == u32::MAX)
        }
    }
}

fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Canonical registry representation. Used for exact rollback of numeric strings.
pub fn encode(rule: &Rule, value: &Value) -> Option<Vec<u8>> {
    if !valid_value(rule, value) {
        return None;
    }
    match (rule.encoding, value) {
        (Encoding::Dword, Value::Number(number)) => Some(number.to_le_bytes().to_vec()),
        (Encoding::DecimalString, Value::Number(number)) => Some(utf16_bytes(&number.to_string())),
        (Encoding::Text, Value::Text(text)) => Some(utf16_bytes(text)),
        _ => None,
    }
}
impl Snapshot {
    pub fn validate(&self) -> io::Result<()> {
        if self.schema != CURRENT_SCHEMA {
            return Err(invalid("unsupported settings schema"));
        }
        if self.values.len() + self.omitted.len() != RULES.len() {
            return Err(invalid("unsupported or incomplete settings snapshot"));
        }
        for rule in RULES {
            match (self.values.get(rule.id), self.omitted.get(rule.id)) {
                (Some(v), None) if valid_value(rule, v) => {}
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
pub fn decode(rule: &Rule, kind: Encoding, bytes: &[u8]) -> Option<Value> {
    if rule.encoding != kind {
        return None;
    }
    let units = || -> Option<Vec<u16>> {
        bytes.len().is_multiple_of(2).then(|| {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect()
        })
    };
    let value = match kind {
        Encoding::System => return None,
        Encoding::Dword => Value::Number(u32::from_le_bytes(bytes.try_into().ok()?)),
        Encoding::DecimalString => {
            if bytes.len() < 4 || bytes.len() > 24 {
                return None;
            }
            let mut units = units()?;
            if units.pop() != Some(0) || units.iter().any(|u| !(48..=57).contains(u)) {
                return None;
            }
            Value::Number(String::from_utf16(&units).ok()?.parse::<u32>().ok()?)
        }
        Encoding::Text => {
            let mut units = units()?;
            // Some programs store text without the zero that ends it.
            if units.last() == Some(&0) {
                units.pop();
            }
            Value::Text(String::from_utf16(&units).ok()?)
        }
    };
    valid_value(rule, &value).then_some(value)
}
/// How a registry value of Windows' type `kind` is read for `rule`.
#[cfg(windows)]
pub(crate) fn encoding_of(rule: &Rule, kind: &winreg::enums::RegType) -> Option<Encoding> {
    use winreg::enums::*;
    match kind {
        REG_DWORD => Some(Encoding::Dword),
        REG_SZ if rule.encoding == Encoding::Text => Some(Encoding::Text),
        REG_SZ => Some(Encoding::DecimalString),
        _ => None,
    }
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
                    snapshot.values.insert(rule.id.into(), Value::Number(value));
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
            .map(|k| k.get_raw_value(rule.value))
        {
            Ok(Ok(v)) => {
                let value =
                    encoding_of(rule, &v.vtype).and_then(|kind| decode(rule, kind, &v.bytes));
                if let Some(value) = value {
                    snapshot.values.insert(rule.id.into(), value);
                    continue;
                }
                Observation::Invalid
            }
            // The key is there and the value is not: Windows acts on its default.
            Ok(Err(e)) if e.kind() == io::ErrorKind::NotFound => match absent(rule) {
                Some(default) => {
                    snapshot
                        .values
                        .insert(rule.id.into(), Value::Number(default));
                    continue;
                }
                None => Observation::Missing,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Observation::Missing,
            Ok(Err(_)) | Err(_) => Observation::Unavailable,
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
            schema: CURRENT_SCHEMA,
            values: BTreeMap::new(),
            omitted: RULES
                .iter()
                .map(|r| (r.id.into(), Observation::Missing))
                .collect(),
        }
    }
    fn set(s: &mut Snapshot, id: &str, v: u32) {
        s.omitted.remove(id);
        s.values.insert(id.into(), v.into());
    }
    #[test]
    fn strict_dword() {
        let r = &RULES[0];
        assert_eq!(
            decode(r, Encoding::Dword, &1u32.to_le_bytes()),
            Some(1.into())
        );
        assert_eq!(decode(r, Encoding::Dword, &2u32.to_le_bytes()), None);
        assert_eq!(decode(r, Encoding::Dword, &[1]), None);
        assert_eq!(decode(r, Encoding::DecimalString, &[49, 0, 0, 0]), None);
    }
    #[test]
    fn strict_string() {
        let r = &RULES[3];
        for (bytes, expected) in [
            (vec![49, 0, 48, 0, 0, 0], Some(Value::Number(10))),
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
        s.values.insert(RULES[0].id.into(), 1.into());
        assert!(s.validate().is_err());
        let mut s = empty();
        set(&mut s, RULES[0].id, 2);
        assert!(s.validate().is_err());
    }
    #[test]
    fn rejects_unknown_serialized_fields() {
        assert!(
            serde_json::from_str::<Snapshot>(
                r#"{"schema":4,"values":{},"omitted":{},"registry_path":"evil"}"#
            )
            .is_err()
        );
    }
    #[test]
    fn another_schema_or_a_missing_setting_is_refused() {
        let complete = empty();
        assert!(complete.validate().is_ok());
        for schema in [0, CURRENT_SCHEMA - 1, CURRENT_SCHEMA + 1] {
            let mut other = complete.clone();
            other.schema = schema;
            assert!(other.validate().is_err(), "schema {schema}");
        }
        let mut short = complete.clone();
        short.omitted.remove(RULES[RULES.len() - 1].id);
        assert!(short.validate().is_err());
    }
    #[test]
    fn catalog_unique_and_roundtrips_boundaries() {
        let mut ids = std::collections::BTreeSet::new();
        let mut paths = std::collections::BTreeSet::new();
        for rule in RULES {
            assert!(ids.insert(rule.id));
            // The smallest and largest values a rule allows, and one past the largest.
            let (least, most, beyond): (Value, Value, Value) = if rule.encoding == Encoding::Text {
                let text = |length: u32| Value::Text("d".repeat(length as usize));
                (text(rule.min), text(rule.max), text(rule.max + 1))
            } else {
                (
                    rule.min.into(),
                    rule.max.into(),
                    rule.max.wrapping_add(1).into(),
                )
            };
            assert!(valid_value(rule, &least) && valid_value(rule, &most));
            if rule.encoding == Encoding::System {
                continue;
            }
            assert!(paths.insert((
                rule.key.to_ascii_lowercase(),
                rule.value.to_ascii_lowercase()
            )));
            for value in [least, most] {
                let bytes = encode(rule, &value).unwrap();
                assert_eq!(decode(rule, rule.encoding, &bytes), Some(value));
            }
            assert!(encode(rule, &beyond).is_none(), "{}", rule.id);
        }
        assert_eq!(RULES.len(), 76);
        assert_eq!(RULES.iter().filter(|rule| writable(rule)).count(), 63);
        let wheel = RULES.iter().find(|r| r.id == "mouse.wheel_lines").unwrap();
        assert!(valid_value(wheel, &100.into()) && valid_value(wheel, &u32::MAX.into()));
        assert!(!valid_value(wheel, &101.into()));
    }
    #[test]
    fn text_is_read_with_or_without_its_ending_and_never_with_control_characters() {
        let rule = RULES.iter().find(|r| r.id == "region.short_date").unwrap();
        let bytes =
            |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let date = Some(Value::from("d/M/yyyy"));
        assert_eq!(decode(rule, Encoding::Text, &bytes("d/M/yyyy\0")), date);
        assert_eq!(decode(rule, Encoding::Text, &bytes("d/M/yyyy")), date);
        assert_eq!(decode(rule, Encoding::Text, &bytes("\0")), Some("".into()));
        assert_eq!(decode(rule, Encoding::Text, &bytes("d/M\0yyyy\0")), None);
        assert_eq!(decode(rule, Encoding::Text, &bytes("d\n")), None);
        assert_eq!(
            decode(rule, Encoding::Text, &[100]),
            None,
            "half a character"
        );
        // A number is not text, and text is not a number.
        assert!(!valid_value(rule, &7.into()));
        assert!(!valid_value(&RULES[0], &"1".into()));
        assert!(encode(&RULES[0], &"1".into()).is_none());
    }
    #[test]
    fn a_setting_a_new_pc_starts_without_has_the_value_windows_acts_on() {
        let default = |id: &str| absent(RULES.iter().find(|r| r.id == id).unwrap());
        assert_eq!(default("taskbar.alignment"), Some(1));
        assert_eq!(default("taskbar.task_view"), Some(1));
        // What Windows does without these differs from one version to the next.
        assert_eq!(default("taskbar.search"), None);
        assert_eq!(default("theme.apps_light"), None);
    }
    #[cfg(windows)]
    #[test]
    fn live_read_only_capture() {
        capture().unwrap().validate().unwrap();
    }
}
