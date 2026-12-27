//! What a design has to say about the days to come: warranties that end, and what the checks
//! found wrong. The list of projects tells it without opening a file, as the file was read
//! for other reasons the last time it changed.
//!
//! It stands in the row that [`crate::sides`] keeps for a project, and goes with it: nothing
//! of a protected project is there. Each part says which file it is about, because an older
//! version may save the file and leave these words behind.

use std::collections::BTreeMap;

use nexmap_model::{Document, Id};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::Date;

use crate::{
    Millis, Result, Subject,
    design::tidy_name,
    library::{date_text, parse_date},
    sides::{hex, row, write},
};

/// Names kept of the devices whose warranty ends on one day.
const NAMES: usize = 3;
/// Days on which warranties end, the soonest first.
const DAYS: usize = 200;
/// Faults kept with their words. More are only counted.
const FAULTS: usize = 5;

/// The file that was looked at last.
const LOOKED: &str = "looked";

/// Devices whose warranty ends on one day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warranty {
    pub ends: Date,
    pub devices: u32,
    /// The first few of their names.
    pub names: Vec<String>,
    /// The first of them.
    pub device: Id,
}

/// Something wrong with a design, or missing from it, and what to do about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fault {
    /// In the words of a task: "Give ACC-1 and ACC-2 different addresses".
    pub to_do: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<Id>,
    /// As a task that watches it would name it.
    pub subject: Subject,
}

/// What the checks found in a file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Faults {
    /// Definitely wrong, all of them.
    pub wrong: u32,
    /// The first few of those.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub first: Vec<Fault>,
    /// Parts that belong between two ports and are not there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parts: Option<Fault>,
}

/// What the list knows about the days to come of a project. Empty for a protected one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ahead {
    /// The soonest first.
    pub warranties: Vec<Warranty>,
    pub faults: Faults,
}

/// The warranties of a design, but for those that ended more than a month ago.
pub(crate) fn warranties(document: &Document, now: Millis) -> Vec<Warranty> {
    let today = time::OffsetDateTime::from_unix_timestamp(now / 1000).map_or(Date::MIN, |t| t.date());
    let since = today.saturating_sub(time::Duration::days(31));
    let mut days: BTreeMap<Date, Warranty> = BTreeMap::new();
    for device in document.devices.iter() {
        let ends = device.warranty_expiry.as_deref().and_then(|text| parse_date(text.trim()));
        let Some(ends) = ends.filter(|day| *day >= since) else { continue };
        let day = days.entry(ends).or_insert_with(|| Warranty {
            ends,
            devices: 0,
            names: Vec::new(),
            device: device.id.clone(),
        });
        day.devices += 1;
        if day.names.len() < NAMES {
            day.names.push(tidy_name(&device.name).unwrap_or_else(|| device.device_type.label().into()));
        }
    }
    days.into_values().take(DAYS).collect()
}

/// Whether the file with this hash has been looked at for all this. 0.5.0 counts the problems
/// of a file too, and notes only their number.
pub(crate) fn is_looked_at(text: Option<&str>, hash: &[u8]) -> bool {
    let row = text.and_then(|text| serde_json::from_str::<Value>(text).ok());
    row.is_some_and(|row| row[LOOKED].as_str() == Some(&hex(hash)))
}

pub(crate) fn read(row: &Value, hash: Option<&[u8]>) -> Ahead {
    let file = hash.map(hex);
    let of = |part: &'static str| {
        let part = &row[part];
        (file.is_some() && part["file"].as_str() == file.as_deref()).then_some(part)
    };
    let warranty = |entry: &Value| {
        Some(Warranty {
            ends: parse_date(entry["ends"].as_str()?)?,
            devices: entry["devices"].as_u64()?.try_into().ok()?,
            names: entry["names"].as_array()?.iter().filter_map(|n| n.as_str().map(str::to_owned)).collect(),
            device: entry["device"].as_str()?.into(),
        })
    };
    let list = of("warranty").and_then(|part| part["list"].as_array());
    Ahead {
        warranties: list.into_iter().flatten().filter_map(warranty).collect(),
        faults: of("faults")
            .and_then(|part| serde_json::from_value(part["found"].clone()).ok())
            .unwrap_or_default(),
    }
}

/// Puts the warranties of the file with this hash into a project's row.
pub(crate) fn put_warranties(row: &mut Value, warranties: &[Warranty], hash: &[u8]) {
    let list: Vec<Value> = warranties
        .iter()
        .map(|w| json!({ "ends": date_text(w.ends), "devices": w.devices, "names": w.names, "device": w.device }))
        .collect();
    if list.is_empty() {
        // Most have none, and every row is read for the list.
        row.as_object_mut().map(|row| row.remove("warranty"));
    } else {
        row["warranty"] = json!({ "file": hex(hash), "list": list });
    }
}

/// Notes what a look at the file with this hash has found.
pub(crate) fn note(
    conn: &Connection,
    project: &Id,
    warranties: &[Warranty],
    faults: &Faults,
    hash: &[u8],
) -> Result<()> {
    let mut now = row(conn, project)?;
    let before = now.clone();
    now[LOOKED] = json!(hex(hash));
    put_warranties(&mut now, warranties, hash);
    if *faults == Faults::default() {
        now.as_object_mut().map(|row| row.remove("faults"));
    } else {
        let faults = Faults { first: faults.first.iter().take(FAULTS).cloned().collect(), ..faults.clone() };
        now["faults"] = json!({ "file": hex(hash), "found": faults });
    }
    if now == before { Ok(()) } else { write(conn, project, &now) }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType};
    use time::macros::date;

    use super::*;
    use crate::{Counted, Library, NewProject, Places};

    /// Devices whose warranties end on these days.
    fn design(ends: &[&str]) -> Document {
        let mut design = Document::new("Depot");
        for (n, ends) in ends.iter().enumerate() {
            let mut device = Device::new(DeviceType::Switch, 0., 0., "l".into());
            (device.id, device.name) = (format!("d{n}").into(), format!("SW-{n}"));
            device.warranty_expiry = Some((*ends).into());
            design.devices.insert(device);
        }
        design
    }

    fn found() -> Faults {
        let subject =
            Subject { kind: Subject::FINDING.into(), code: "duplicate-ip".into(), ..Subject::default() };
        let fault = Fault { to_do: "Name SW-0".into(), object: Some("d0".into()), subject };
        Faults { wrong: 1, first: vec![fault], parts: None }
    }

    #[test]
    fn warranties_are_told_by_their_day() {
        let now = 1_773_100_800_000; // 10 March 2026
        let text =
            ["2027-01-31", "2026-04-01", "soon", "2026-04-01", "2020-01-01", " 2026-04-01 ", "2026-04-01"];
        let days = warranties(&design(&text), now);
        assert_eq!(
            days.iter().map(|w| (w.ends, w.devices)).collect::<Vec<_>>(),
            [(date!(2026 - 04 - 01), 4), (date!(2027 - 01 - 31), 1)]
        );
        assert_eq!((days[0].names.len(), days[0].device.as_str()), (NAMES, "d1"));
    }

    #[test]
    fn it_is_known_for_the_file_as_it_is_and_never_for_a_protected_one() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
        let (mut library, _) = Library::open(places).unwrap();
        let far = design(&["2999-01-31"]);
        let mut opened = library.create_project(far.clone(), &NewProject::default()).unwrap();
        let id = opened.project.id().clone();
        let ahead = |l: &Library| l.project(&id).unwrap().ahead;
        assert_eq!((ahead(&library).warranties.len(), ahead(&library).faults), (1, Faults::default()));
        let count = |l: &mut Library| {
            let of = l.uncounted().unwrap().remove(0);
            assert!(l.count_issues(&of, &Counted::new(&of.read().unwrap(), 1, found())).unwrap());
        };
        count(&mut library);
        assert_eq!(ahead(&library).faults, found());
        assert!(library.uncounted().unwrap().is_empty());

        // NexMap 0.5.0 saves the file. It notes the new file in this row and leaves the rest.
        let mut row = library.setting(&format!("design:{id}")).unwrap().unwrap();
        row["file"] = "0000000000000000".into();
        library.set_setting(&format!("design:{id}"), &row).unwrap();
        library.conn.execute("UPDATE projects SET file_hash = zeroblob(32)", []).unwrap();
        assert_eq!(ahead(&library), Ahead::default(), "what is old is not told");

        library.conn.execute("UPDATE projects SET file_mtime = 0", []).unwrap();
        library.rescan().unwrap();
        assert_eq!(ahead(&library).warranties.len(), 1);
        // It has counted the problems as well. That is no reason not to look for more.
        let mut row = library.setting(&format!("design:{id}")).unwrap().unwrap();
        (row["looked"], row["faults"]["file"]) = ("0000000000000000".into(), "0000000000000000".into());
        library.set_setting(&format!("design:{id}"), &row).unwrap();
        library.set_open_issues(&id, Some(1)).unwrap();
        count(&mut library);
        assert_eq!(ahead(&library).faults, found());

        let document = opened.document.clone();
        let _ = library.set_password(&mut opened.project, &document, Some("invented words")).unwrap();
        assert_eq!(ahead(&library), Ahead::default());
        let rows: i64 = library
            .conn
            .query_row("SELECT count(*) FROM settings WHERE value LIKE '%SW-0%'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "its names are not in the open");
        library.add_milestone(&id, "Cutover", Some(date!(2026 - 04 - 01))).unwrap();
        assert_eq!(library.open_milestones().unwrap().len(), 1, "it is open here");
        drop(opened);
        assert!(library.open_milestones().unwrap().is_empty());
    }
}
