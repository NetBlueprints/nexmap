//! Which automatic versions are dropped as they age.

use std::collections::HashSet;

use crate::Millis;

/// Automatic versions kept per project.
pub const MAX_AUTOMATIC: usize = 50;
/// Named versions a project may hold. They are never dropped, so the person decides.
pub const MAX_NAMED: usize = 100;

const HOUR: Millis = 3_600_000;
const DAY: Millis = 24 * HOUR;

/// Which of one project's automatic versions to drop, given their times newest
/// first. All of the last day stay, then one an hour for a week, then one a
/// day, and never more than [`MAX_AUTOMATIC`].
pub(crate) fn to_drop(newest_first: &[Millis], now: Millis) -> Vec<usize> {
    let mut slots = HashSet::new();
    let mut kept = 0;
    let mut drop = Vec::new();
    for (i, &at) in newest_first.iter().enumerate() {
        let age = now.saturating_sub(at);
        let crowded = age > DAY
            && !slots.insert(if age > 7 * DAY {
                (true, at.div_euclid(DAY))
            } else {
                (false, at.div_euclid(HOUR))
            });
        if crowded || kept >= MAX_AUTOMATIC {
            drop.push(i);
        } else {
            kept += 1;
        }
    }
    drop
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Millis = 1_800_000_000_000;

    #[test]
    fn versions_thin_out_with_age() {
        // Every ten minutes for the last five hours: all stay.
        let recent: Vec<_> = (0..30).map(|i| NOW - i * HOUR / 6).collect();
        assert!(to_drop(&recent, NOW).is_empty());
        // Six an hour, two days ago: one an hour.
        let base = (NOW - 2 * DAY).div_euclid(HOUR) * HOUR;
        let older: Vec<_> = (0..18).map(|i| base + 3 * HOUR - 1 - i * HOUR / 6).collect();
        assert_eq!(older.len() - to_drop(&older, NOW).len(), 3);
        // Hourly, a month ago: one a day.
        let base = (NOW - 30 * DAY).div_euclid(DAY) * DAY;
        let old: Vec<_> = (0..48).map(|i| base + 2 * DAY - 1 - i * HOUR).collect();
        assert_eq!(old.len() - to_drop(&old, NOW).len(), 2);
    }

    #[test]
    fn the_newest_fifty_are_kept() {
        let many: Vec<_> = (0..80).map(|i| NOW - i * 60_000).collect();
        assert_eq!(to_drop(&many, NOW), (50..80).collect::<Vec<_>>());
    }
}
