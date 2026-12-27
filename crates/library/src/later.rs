//! What a person has put away until tomorrow, out of what the library says is next.
//!
//! It is one row among the settings, for one day. NexMap 0.5.0 uses the same catalogue and
//! leaves rows that it does not know alone, so nothing here can be in its way. Only ids and
//! facts that stand in the open anyway are in it, never a name.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use time::Date;

use crate::{Library, Result, library::date_text};

const KEY: &str = "notNow";

/// What was put away, each with a mark that tells how it was then. Another mark means that
/// something about it has changed, and it is no longer away.
pub type PutAway = HashMap<String, String>;

fn row(conn: &Connection) -> Result<Value> {
    let text: Option<String> =
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [KEY], |r| r.get(0)).optional()?;
    let row = text.and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object);
    Ok(row.unwrap_or_else(|| json!({})))
}

/// Only of that day itself. A clock that was wrong for a while hides nothing for longer.
fn of_day(row: &Value, day: Date) -> PutAway {
    let lines = row["lines"].as_object().filter(|_| row["day"].as_str() == Some(&date_text(day)));
    let lines = lines.into_iter().flatten();
    lines.filter_map(|(key, mark)| Some((key.clone(), mark.as_str()?.to_owned()))).collect()
}

impl Library {
    /// What was put away on this day.
    pub fn put_away(&self, day: Date) -> Result<PutAway> {
        Ok(of_day(&row(&self.conn)?, day))
    }

    /// Puts things away for the rest of this day, or brings those without a mark back.
    /// Whatever was put away on another day is forgotten.
    pub fn set_away(&mut self, day: Date, changes: &[(String, Option<String>)]) -> Result<()> {
        let tx = self.write()?;
        // Words a later version put there stay.
        let mut now = row(&tx)?;
        let mut lines = of_day(&now, day);
        for (key, mark) in changes {
            match mark {
                Some(mark) => drop(lines.insert(key.clone(), mark.clone())),
                None => drop(lines.remove(key)),
            }
        }
        (now["day"], now["lines"]) = (json!(date_text(day)), json!(lines));
        tx.execute(
            "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = ?2",
            params![KEY, now.to_string()],
        )?;
        Ok(tx.commit()?)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::Places;

    #[test]
    fn what_is_put_away_is_back_on_any_other_day_and_when_asked() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
        let (mut library, _) = Library::open(places.clone()).unwrap();
        let (today, tomorrow) = (date!(2026 - 03 - 10), date!(2026 - 03 - 11));
        let put = |key: &str| (key.to_owned(), Some("as it was".to_owned()));
        library.set_away(today, &[put("a"), put("b")]).unwrap();
        // From another window, at the same time.
        let (mut other, _) = Library::open(places).unwrap();
        other.set_away(today, &[put("c"), ("b".into(), None)]).unwrap();
        let mut away: Vec<_> = library.put_away(today).unwrap().into_keys().collect();
        away.sort();
        assert_eq!(away, ["a", "c"]);
        // Also when the clock is put back.
        for day in [tomorrow, date!(2026 - 03 - 09), date!(2020 - 01 - 01)] {
            assert!(library.put_away(day).unwrap().is_empty());
        }
        library.set_away(tomorrow, &[put("d")]).unwrap();
        assert!(library.put_away(today).unwrap().is_empty(), "nothing piles up");
    }

    #[test]
    fn what_cannot_be_read_hides_nothing_and_is_kept_as_far_as_it_is_known() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
        let (mut library, _) = Library::open(places).unwrap();
        let today = date!(2026 - 03 - 10);
        for odd in [json!(7), json!([1]), json!({ "day": 3, "lines": "x" }), json!({ "lines": { "a": 1 } })] {
            library.set_setting(KEY, &odd).unwrap();
            assert!(library.put_away(today).unwrap().is_empty());
        }
        library.set_setting(KEY, &json!({ "weeks": 2 })).unwrap();
        library.set_away(today, &[("a".into(), Some(String::new()))]).unwrap();
        assert_eq!(library.setting(KEY).unwrap().unwrap()["weeks"], 2);
        assert_eq!(library.put_away(today).unwrap().len(), 1);
    }
}
