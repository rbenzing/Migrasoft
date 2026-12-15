//! How far this PC's clock is from UTC, for dates that a person will read.

/// TIME_ZONE_INFORMATION: minutes to add to local time to get UTC, and the
/// further minutes for standard and for daylight time.
#[cfg(any(windows, test))]
#[repr(C)]
struct TimeZone {
    bias: i32,
    standard_name: [u16; 32],
    standard_date: [u16; 8],
    standard_bias: i32,
    daylight_name: [u16; 32],
    daylight_date: [u16; 8],
    daylight_bias: i32,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTimeZoneInformation(zone: *mut TimeZone) -> u32;
}

/// Seconds to add to UTC for local time, from what Windows reports: `period`
/// is 1 in standard time and 2 in daylight time. Nothing if it is not an
/// offset any place on Earth has, so that a wrong answer cannot move a date.
#[cfg(any(windows, test))]
fn seconds_east(period: u32, zone: &TimeZone) -> Option<i64> {
    let further = match period {
        0 => 0,
        1 => zone.standard_bias,
        2 => zone.daylight_bias,
        _ => return None,
    };
    let minutes = i64::from(zone.bias).checked_add(i64::from(further))?;
    // From UTC-12 to UTC+14.
    (-14 * 60..=12 * 60)
        .contains(&minutes)
        .then_some(-minutes * 60)
}

/// Seconds to add to a time in UTC to get this PC's local time, now. Zero if
/// Windows cannot say.
#[cfg(windows)]
pub fn seconds_east_of_utc() -> i64 {
    // SAFETY: the call fills in the struct it is given, which is the size
    // and layout Windows documents, and all of whose fields may be zero.
    let mut zone: TimeZone = unsafe { std::mem::zeroed() };
    let period = unsafe { GetTimeZoneInformation(&mut zone) };
    seconds_east(period, &zone).unwrap_or(0)
}

#[cfg(not(windows))]
pub fn seconds_east_of_utc() -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(bias: i32, standard_bias: i32, daylight_bias: i32) -> TimeZone {
        TimeZone {
            bias,
            standard_name: [0; 32],
            standard_date: [0; 8],
            standard_bias,
            daylight_name: [0; 32],
            daylight_date: [0; 8],
            daylight_bias,
        }
    }

    #[test]
    fn the_offset_follows_the_zone_and_the_time_of_year() {
        assert_eq!(std::mem::size_of::<TimeZone>(), 172);
        // New York: five hours behind, four in summer.
        let new_york = zone(300, 0, -60);
        assert_eq!(seconds_east(1, &new_york), Some(-5 * 3600));
        assert_eq!(seconds_east(2, &new_york), Some(-4 * 3600));
        // India has no summer time, and a half hour.
        assert_eq!(seconds_east(0, &zone(-330, 0, 0)), Some(19_800));
        assert_eq!(seconds_east(1, &zone(0, 0, -60)), Some(0));
        // The ends of the Earth, and beyond them.
        assert_eq!(seconds_east(1, &zone(-14 * 60, 0, 0)), Some(14 * 3600));
        assert_eq!(seconds_east(1, &zone(12 * 60, 0, 0)), Some(-12 * 3600));
        assert_eq!(seconds_east(1, &zone(-14 * 60 - 1, 0, 0)), None);
        assert_eq!(seconds_east(1, &zone(i32::MAX, i32::MAX, 0)), None);
        // Windows could not say.
        assert_eq!(seconds_east(u32::MAX, &new_york), None);
    }

    #[test]
    fn this_pcs_offset_is_one_a_clock_can_have() {
        let offset = seconds_east_of_utc();
        assert!((-12 * 3600..=14 * 3600).contains(&offset), "{offset}");
        assert_eq!(offset % 900, 0, "zones differ by quarter hours");
    }
}
