//! Resolve only the fixed preference identifiers in the source catalog.
use crate::settings::{self, Rule};
use migrasoft_winfs::user_preferences::Preference;
use std::io;

fn parameter(id: &str) -> io::Result<Preference> {
    let parameter = match id {
        "mouse.wheel_lines" => Preference::WheelLines,
        "mouse.wheel_chars" => Preference::WheelCharacters,
        "touch.feedback" => Preference::TouchFeedback,
        "keys.sticky_on" => Preference::StickyOn,
        "keys.sticky_shortcut" => Preference::StickyShortcut,
        "keys.sticky_indicator" => Preference::StickyIndicator,
        "keys.sticky_audio" => Preference::StickySound,
        "keys.sticky_lock" => Preference::StickyLock,
        "keys.sticky_two_off" => Preference::StickyTwoOff,
        "keys.filter_on" => Preference::FilterOn,
        "keys.filter_shortcut" => Preference::FilterShortcut,
        "keys.filter_indicator" => Preference::FilterIndicator,
        "keys.filter_audio" => Preference::FilterSound,
        "keys.toggle_on" => Preference::ToggleOn,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unknown Windows system setting",
            ));
        }
    };
    Ok(parameter)
}

pub(super) fn read(rule: &Rule) -> io::Result<u32> {
    let value = parameter(rule.id)?.read()?;
    if !settings::valid_value(rule, &value.into()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "System setting is outside the supported domain",
        ));
    }
    Ok(value)
}

pub(super) fn replace(rule: &Rule, expected: u32, new: u32) -> io::Result<()> {
    if !settings::valid_value(rule, &expected.into()) || !settings::valid_value(rule, &new.into()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid system setting value",
        ));
    }
    parameter(rule.id)?.replace(expected, new)
}
