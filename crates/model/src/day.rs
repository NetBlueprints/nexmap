//! Dates as a person reads them.

use jiff::{Timestamp, tz::TimeZone};

/// The day a time in a file falls on where this computer is, such as `2026-03-14`. A
/// time that cannot be read gives the day it is written with.
pub fn local_day(time: &str) -> String {
    day_in(time, TimeZone::system())
}

fn day_in(time: &str, zone: TimeZone) -> String {
    match time.parse::<Timestamp>() {
        Ok(at) => at.to_zoned_datetime(zone).strftime("%Y-%m-%d").to_string(),
        Err(_) => time.chars().take(10).collect(),
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::{TimeZone, offset};

    use super::day_in;

    #[test]
    fn an_evening_belongs_to_the_day_it_was_there() {
        let at = "2026-03-14T03:30:00.000Z";
        assert_eq!(day_in(at, TimeZone::fixed(offset(-5))), "2026-03-13");
        assert_eq!(day_in(at, TimeZone::fixed(offset(9))), "2026-03-14");
        assert_eq!(day_in("2027-01-01", TimeZone::UTC), "2027-01-01");
        assert_eq!(day_in("", TimeZone::UTC), "");
    }
}
