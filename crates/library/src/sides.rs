//! The sides of a project: what a design holds on each, and which one the person
//! was on last.
//!
//! It is kept among the settings, a row for each project. Everything in a row can be
//! worked out again from the project's file but the side, so an older version that does
//! not know these rows loses nothing by it, and neither does a later one.

use std::collections::HashMap;

use nexmap_model::{Document, Id, Mount};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::{Ahead, Library, Result, Shape, Side, Warranty, ahead, library::entry, now};

const PREFIX: &str = "design:";

fn key(project: &Id) -> String {
    format!("{PREFIX}{project}")
}

impl Shape {
    pub fn of(document: &Document) -> Self {
        let heights: HashMap<&Id, i64> =
            document.racks.iter().map(|r| (&r.id, i64::from(r.ru_height.clamp(0, 1000)))).collect();
        // A unit that is full at the front and at the rear is used once.
        let mut taken: HashMap<&Id, Vec<bool>> = HashMap::new();
        for device in document.devices.iter().filter(|d| d.mount != Some(Mount::Rail)) {
            let Some((rack, height)) = device.rack_id.as_ref().and_then(|r| heights.get_key_value(r)) else {
                continue;
            };
            let units =
                taken.entry(rack).or_insert_with(|| vec![false; usize::try_from(*height).unwrap_or(0)]);
            let first = i64::from(device.ru.unwrap_or(1));
            let last = first + i64::from(device.ru_span.unwrap_or(1).max(1)) - 1;
            for unit in first.max(1)..=last.min(*height) {
                if let Some(unit) = usize::try_from(unit - 1).ok().and_then(|at| units.get_mut(at)) {
                    *unit = true;
                }
            }
        }
        // Where only hosts are written down, those are what there is.
        let tally = document.tally();
        let services = if tally.services > 0 { tally.services } else { tally.hosts };
        let units = taken.values().flatten().filter(|used| **used).count();
        Self {
            network: Self::has_network(document),
            racks: Self::has_racks(document),
            units: u32::try_from(units).unwrap_or(u32::MAX),
            services: u32::try_from(services).unwrap_or(u32::MAX),
            floors: u32::try_from(document.floor_plans.len()).unwrap_or(u32::MAX),
            placed: Self::is_placed(document),
        }
    }

    /// Whether it is about where things stand, and the diagram only has what was put on a floor.
    pub fn is_placed(document: &Document) -> bool {
        !document.floor_plans.is_empty()
            && document.links.is_empty()
            && document.subnets.is_empty()
            && document.objects.is_empty()
            && !document.devices.iter().any(|d| d.is_parked())
    }

    /// Whether anything is drawn on the diagram, or planned for the network. Notes on a
    /// rack's own drawing are not.
    pub fn has_network(document: &Document) -> bool {
        document.is_drawn() || !document.links.is_empty() || !document.subnets.is_empty()
    }

    /// Whether there are racks, or gear waiting for one.
    pub fn has_racks(document: &Document) -> bool {
        !document.racks.is_empty() || document.devices.iter().any(|d| d.is_parked())
    }

    fn read(row: &Value) -> Option<Self> {
        Some(Self {
            network: row["network"].as_bool()?,
            racks: row["racks"].as_bool()?,
            units: row["units"].as_u64()?.try_into().ok()?,
            // Versions that know nothing of them do not say.
            services: row["services"].as_u64().and_then(|n| n.try_into().ok()).unwrap_or(0),
            floors: row["floors"].as_u64().and_then(|n| n.try_into().ok()).unwrap_or(0),
            placed: row["placed"].as_bool().unwrap_or(false),
        })
    }
}

/// What a row says.
#[derive(Default)]
pub(crate) struct Known {
    /// If it is of the file as it is now.
    pub shape: Option<Shape>,
    pub side: Option<Side>,
    pub ahead: Ahead,
}

pub(crate) fn read(text: Option<&str>, hash: Option<&[u8]>) -> Known {
    let Some(row) = text.and_then(|t| serde_json::from_str::<Value>(t).ok()) else { return Known::default() };
    let current = hash.is_some_and(|hash| row["file"].as_str() == Some(&hex(hash)));
    let side = row["side"].as_str().filter(|word| Side::ALL.iter().any(|s| s.word() == *word));
    Known {
        shape: Shape::read(&row).filter(|_| current),
        side: side.map(Side::from_word),
        ahead: ahead::read(&row, hash),
    }
}

pub(crate) fn hex(hash: &[u8]) -> String {
    hash.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn row(conn: &Connection, project: &Id) -> Result<Value> {
    let text: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key(project)], |r| r.get(0))
        .optional()?;
    // Words a later version put there stay.
    let row = text.and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object);
    Ok(row.unwrap_or_else(|| json!({})))
}

pub(crate) fn write(conn: &Connection, project: &Id, row: &Value) -> Result<()> {
    conn.execute(
        "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = ?2",
        params![key(project), row.to_string()],
    )?;
    Ok(())
}

/// Notes what the file with this hash holds.
pub(crate) fn note(
    conn: &Connection,
    project: &Id,
    shape: Shape,
    warranties: &[Warranty],
    hash: &[u8],
) -> Result<()> {
    let mut now = row(conn, project)?;
    now["file"] = json!(hex(hash));
    now["network"] = json!(shape.network);
    now["racks"] = json!(shape.racks);
    now["units"] = json!(shape.units);
    now["services"] = json!(shape.services);
    now["floors"] = json!(shape.floors);
    now["placed"] = json!(shape.placed);
    ahead::put_warranties(&mut now, warranties, hash);
    write(conn, project, &now)
}

/// Nothing about a protected project is kept in the open, and nothing at all about one
/// that has gone.
pub(crate) fn forget(conn: &Connection, project: &Id) -> Result<()> {
    conn.execute("DELETE FROM settings WHERE key = ?1", [key(project)])?;
    Ok(())
}

impl Library {
    /// Remembers which side of a project the person is on, for the next time it opens.
    /// For a protected project nothing is kept: what is in it decides.
    pub fn set_side(&mut self, project: &Id, side: Side) -> Result<()> {
        let tx = self.write()?;
        if !entry(&tx, project)?.protected {
            let mut now = row(&tx, project)?;
            now["side"] = json!(side.word());
            write(&tx, project, &now)?;
        }
        Ok(tx.commit()?)
    }

    /// Looks into the files whose sides are not known yet, or not any more: those from
    /// before this was kept, and those an older version has saved since.
    pub(crate) fn look_at_sides(&mut self) -> Result<()> {
        let unknown: Vec<(Id, std::path::PathBuf, Vec<u8>)> = {
            let mut all = self.conn.prepare(
                "SELECT p.id, p.path, p.file_hash, s.value FROM projects p
                 LEFT JOIN settings s ON s.key = ?1 || p.id
                 WHERE NOT p.protected AND NOT p.missing AND p.racks > 0 AND p.file_hash IS NOT NULL",
            )?;
            let mut rows = all.query([PREFIX])?;
            let mut unknown = Vec::new();
            while let Some(r) = rows.next()? {
                let hash: Vec<u8> = r.get(2)?;
                if read(r.get::<_, Option<String>>(3)?.as_deref(), Some(&hash)).shape.is_none() {
                    unknown.push((crate::library::id(r, 0)?, r.get::<_, String>(1)?.into(), hash));
                }
            }
            unknown
        };
        for (project, path, hash) in unknown {
            // One that cannot be read now is only a little less well described.
            let Ok((bytes, stamp)) = crate::files::read(&path) else { continue };
            if stamp.hash == *hash
                && let Ok(read) = crate::design::parse(&bytes)
            {
                let warranties = ahead::warranties(&read.document, now());
                note(&self.conn, &project, Shape::of(&read.document), &warranties, &hash)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType, Rack};

    use super::*;
    use crate::{Mode, NewProject, OnConflict, Places};

    fn library() -> (tempfile::TempDir, Library) {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
        let (library, _) = Library::open(places).unwrap();
        (folder, library)
    }

    /// Two racks, with three units taken: one of them at the front and at the rear.
    fn racks() -> Document {
        let mut d = Document::new("Racks");
        let layer = d.layers.at(0).unwrap().id.clone();
        for id in ["r1", "r2"] {
            d.racks.insert(Rack { id: id.into(), ..Rack::new(id, 12) });
        }
        let mut gear = |rack: &str, ru: i32, span: i32, mount: Mount| {
            d.devices.insert(Device {
                rack_id: Some(rack.into()),
                ru: Some(ru),
                ru_span: Some(span),
                mount: Some(mount),
                ..Device::new(DeviceType::Server, -9999., -9999., layer.clone())
            });
        };
        gear("r1", 1, 2, Mount::Rack);
        gear("r1", 2, 1, Mount::Rack);
        gear("r2", 12, 40, Mount::Rack);
        gear("r2", 1, 12, Mount::Rail);
        d
    }

    #[test]
    fn a_design_is_what_is_in_it() {
        let shape = |d: &Document| Shape::of(d);
        let blank = shape(&Document::new("Blank"));
        assert!(blank.is_blank() && blank.only().is_none());
        assert_eq!(blank.opens_on(Some(Side::Racks)), Side::Racks);
        assert_eq!(blank.opens_on(None), Side::Diagram);
        let mut design = racks();
        assert_eq!(
            shape(&design),
            Shape { network: false, racks: true, units: 3, services: 0, floors: 0, placed: false }
        );
        assert_eq!(shape(&design).opens_on(Some(Side::Diagram)), Side::Racks);
        let layer = design.layers.at(0).unwrap().id.clone();
        design.devices.insert(Device::new(DeviceType::Router, 0., 0., layer));
        assert!(shape(&design).is_both());
        assert_eq!(shape(&design).opens_on(None), Side::Diagram);
        assert_eq!(shape(&design).opens_on(Some(Side::Racks)), Side::Racks);
        assert_eq!(shape(&design).opens_on(Some(Side::Services)), Side::Diagram, "nothing runs there");
        design.services.insert(nexmap_model::Service::new("Films"));
        assert_eq!(shape(&design).opens_on(Some(Side::Services)), Side::Services);
        assert_eq!((shape(&design).services, shape(&design).is_both()), (1, true));
    }

    #[test]
    fn the_list_knows_the_shape_and_the_side_and_finds_them_again() {
        let (_folder, mut library) = library();
        let opened = library.create_project(racks(), &NewProject::default()).unwrap();
        let id = opened.project.id().clone();
        let units = |l: &Library| l.project(&id).unwrap().shape.map(|s| s.units);
        assert_eq!((units(&library), library.project(&id).unwrap().side), (Some(3), None));
        library.set_side(&id, Side::Racks).unwrap();
        assert_eq!(library.project(&id).unwrap().side, Some(Side::Racks));
        // An older version saves the file and says nothing of its shape.
        drop(opened);
        let stale = |l: &Library| {
            l.conn.execute("UPDATE projects SET file_hash = x'00' WHERE id = ?1", [id.as_str()]).unwrap()
        };
        stale(&library);
        assert_eq!(units(&library), Some(0), "not known, but still racks");
        library.conn.execute("UPDATE projects SET file_mtime = 0", []).unwrap();
        library.rescan().unwrap();
        assert_eq!(units(&library), Some(3));
        // A catalogue from before this was kept.
        library.conn.execute("DELETE FROM settings WHERE key LIKE 'design:%'", []).unwrap();
        library.rescan().unwrap();
        assert_eq!((units(&library), library.project(&id).unwrap().side), (Some(3), None));
    }

    #[test]
    fn nothing_is_kept_in_the_open_about_a_protected_project_or_one_that_has_gone() {
        let (_folder, mut library) = library();
        let rows = |l: &Library| -> i64 {
            let sql = "SELECT count(*) FROM settings WHERE key LIKE 'design:%'";
            l.conn.query_row(sql, [], |r| r.get(0)).unwrap()
        };
        let mut opened = library.create_project(racks(), &NewProject::default()).unwrap();
        let id = opened.project.id().clone();
        assert_eq!(rows(&library), 1);
        let document = opened.document.clone();
        let _ = library.set_password(&mut opened.project, &document, Some("an invented password")).unwrap();
        library.set_side(&id, Side::Racks).unwrap();
        let listed = library.project(&id).unwrap();
        assert_eq!((rows(&library), listed.shape, listed.side), (0, None, None));
        let _ = library.set_password(&mut opened.project, &document, None).unwrap();
        assert_eq!(rows(&library), 1);
        let _ = library.save(&mut opened.project, &document, OnConflict::Stop).unwrap();
        drop(opened);
        drop(library.open_project(&id, None, Mode::View).unwrap());
        library.trash_project(&id).unwrap();
        let _ = library.delete_forever(&id).unwrap();
        assert_eq!(rows(&library), 0);
    }
}
