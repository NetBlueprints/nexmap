//! How long a battery lasts, in the same words wherever it is said.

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
    hours(minutes).map_or_else(|| format!("{} min", whole(minutes)), |h| format!("{h} h"))
}

/// "13 minutes", "1 minute" and "1.5 hours"
pub fn long(minutes: f32) -> String {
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
    }
}
