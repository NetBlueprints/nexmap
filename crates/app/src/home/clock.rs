//! The time where the person is.

use jiff::{Timestamp, ZonedDateTime, civil, tz::TimeZone};
use nexmap_library::Millis;
use time::{Date, Month};

#[derive(Clone)]
pub struct Clock {
    pub now: Millis,
    pub today: Date,
    zone: TimeZone,
}

impl Clock {
    pub fn read() -> Self {
        let now = ZonedDateTime::now();
        Self {
            now: now.timestamp().as_millisecond(),
            today: from_civil(now.date()),
            zone: now.time_zone().clone(),
        }
    }

    /// Noon on a day of one's own choice, somewhere.
    #[cfg(test)]
    pub fn at_noon(today: Date) -> Self {
        const EAST: i64 = 2;
        let days = i64::from(today.to_julian_day() - 2_440_588);
        let zone = TimeZone::fixed(jiff::tz::offset(EAST as i8));
        Self { now: (days * 24 + 12 - EAST) * 3_600_000, today, zone }
    }

    fn at(&self, millis: Millis) -> Option<ZonedDateTime> {
        Some(Timestamp::from_millisecond(millis).ok()?.to_zoned_datetime(self.zone.clone()))
    }

    pub fn date(&self, millis: Millis) -> Date {
        self.at(millis).map_or(self.today, |t| from_civil(t.date()))
    }

    /// The time of day, as "14:32".
    pub fn time(&self, millis: Millis) -> String {
        self.at(millis).map_or_else(String::new, |t| format!("{:02}:{:02}", t.hour(), t.minute()))
    }

    pub fn hour(&self) -> i8 {
        self.at(self.now).map_or(12, |t| t.hour())
    }
}

/// The library and the calendar each have a date type of their own.
pub fn from_civil(date: civil::Date) -> Date {
    Month::try_from(date.month().unsigned_abs())
        .ok()
        .and_then(|month| Date::from_calendar_date(date.year().into(), month, date.day().unsigned_abs()).ok())
        .unwrap_or(Date::MIN)
}

pub fn to_civil(date: Date) -> Option<civil::Date> {
    let year = i16::try_from(date.year()).ok()?;
    let month = i8::try_from(u8::from(date.month())).ok()?;
    civil::Date::new(year, month, i8::try_from(date.day()).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_survive_the_trip_to_the_calendar_and_back() {
        for text in ["2024-02-29", "2026-12-31"] {
            let there: civil::Date = text.parse().expect("a date");
            assert_eq!(to_civil(from_civil(there)), Some(there));
        }
    }
}
