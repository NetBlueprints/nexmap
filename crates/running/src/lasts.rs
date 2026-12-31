//! How long a battery lasts, in the same words wherever it is said.

/// Stands for a time that nobody knows, when it is certain that it comes.
pub const SOMETIME: f32 = 1e9;

/// How long a battery lasts, as far as that is written down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lasts {
    For(f32),
    /// More is on it than is written down, so it is empty sooner than that.
    AtMost(f32),
    /// Nobody has written down what the battery holds, or else what draws on it.
    Unknown {
        battery: bool,
    },
}

impl Lasts {
    pub fn minutes(self) -> Option<f32> {
        if let Self::For(minutes) = self { Some(minutes) } else { None }
    }

    /// "12 min", "at most 30 min", or that nobody knows.
    pub fn short(self) -> String {
        match self {
            Self::For(minutes) => short(minutes),
            Self::AtMost(minutes) => format!("at most {}", short(minutes)),
            Self::Unknown { .. } => "time not known".into(),
        }
    }

    /// Why nobody can say how long, and what to write down. Nothing where it is known.
    pub fn missing(self) -> Option<&'static str> {
        match self {
            Self::For(_) => None,
            Self::AtMost(_) => Some("Something on it has no watts written down, so it is empty sooner."),
            Self::Unknown { battery: true } => Some("What its battery holds is not written down."),
            Self::Unknown { battery: false } => Some("What draws on it is not written down."),
        }
    }
}

/// "at once", "after 13 minutes", or "when the battery is empty" where nobody knows when that is.
pub fn after(minutes: f32) -> String {
    match minutes {
        m if m <= 0. => "at once".into(),
        m if m >= SOMETIME => "when the battery is empty".into(),
        m => format!("after {}", long(m)),
    }
}

/// Whole minutes, and never none while there is something left.
pub fn whole(minutes: f32) -> u32 {
    if minutes <= 0. { 0 } else { minutes.round().max(1.) as u32 }
}

/// Hours with halves, once there are so many that nobody counts the minutes.
fn hours(minutes: f32) -> Option<f32> {
    (whole(minutes) >= 90).then(|| (minutes / 30.).round() / 2.)
}

/// "13 min" and "1.5 h"
pub fn short(minutes: f32) -> String {
    if minutes >= SOMETIME {
        return "later".into();
    }
    hours(minutes).map_or_else(|| format!("{} min", whole(minutes)), |h| format!("{h} h"))
}

/// "13 minutes", "1 minute" and "1.5 hours"
pub fn long(minutes: f32) -> String {
    if minutes >= SOMETIME {
        return "a time that is not known".into();
    }
    match (hours(minutes), whole(minutes)) {
        (Some(hours), _) => format!("{hours} hours"),
        (_, 1) => "1 minute".into(),
        (_, n) => format!("{n} minutes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_rounded_the_same_way_in_short_and_at_length() {
        let said = [
            (0.2, "1 min", "1 minute"),
            (12.4, "12 min", "12 minutes"),
            (12.6, "13 min", "13 minutes"),
            (89.7, "1.5 h", "1.5 hours"),
            (119., "2 h", "2 hours"),
        ];
        for (minutes, a, b) in said {
            assert_eq!((short(minutes).as_str(), long(minutes).as_str()), (a, b));
        }
        // What stands for a time that nobody knows is never a number of hours.
        assert_eq!(
            (short(SOMETIME).as_str(), after(SOMETIME).as_str()),
            ("later", "when the battery is empty")
        );
        assert_eq!(long(SOMETIME), "a time that is not known");
    }
}
