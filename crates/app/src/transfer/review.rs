//! What an import would do, worked out away from the interface into something
//! that is quick to draw.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use gpui_kit::{RenderImage, SharedString};
use nexmap_engine::topology::display_name;
use nexmap_import::{
    Edit, Field, Format, Group, ImportError, Match, MatchedBy, Picture, Preview, Question, Source,
    StencilChoice, TableKind, Target, Totals, is_picture, looks_like_compose, read, read_picture, read_text,
};
use nexmap_model::{DeviceType, Document, Id, hidden};
use nexmap_plan::sites::is_site_zone;

use super::save;
use crate::editor::preview_picture;

/// Pages drawn small, and shapes in all of them, before it takes too long.
const MOST_MAPS: usize = 24;
const MOST_MAPPED: usize = 6_000;

pub enum Input {
    File(PathBuf),
    Text(String),
}

/// Why nothing could be read.
#[derive(Clone, Debug)]
pub struct Trouble {
    pub why: SharedString,
    /// It is a project of ours, to be opened instead.
    pub project: bool,
    /// It is a Docker Compose file. Its services belong in Lifelines, and this is its text.
    pub compose: Option<String>,
}

impl Trouble {
    pub fn new(why: impl Into<SharedString>) -> Self {
        Self { why: why.into(), project: false, compose: None }
    }
}

/// One line of the list.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub group: Group,
    pub on: bool,
    pub section: usize,
    pub label: SharedString,
    pub from: Option<SharedString>,
    pub to: SharedString,
    pub source: Option<SharedString>,
    /// What to look at before it is added.
    pub about: Option<SharedString>,
    /// That it asks for something else than a number of devices.
    pub amount: Option<SharedString>,
    needs: Vec<usize>,
}

/// A page of a drawing, small: devices as dots, links as lines, from 0 to 1.
#[derive(Clone, Debug, Default)]
pub struct Map {
    pub dots: Vec<[f32; 2]>,
    pub lines: Vec<[usize; 2]>,
}

#[derive(Clone, Debug)]
pub struct PageCard {
    pub name: SharedString,
    pub on: bool,
    pub shapes: usize,
    pub links: usize,
}

#[derive(Clone, Debug)]
pub struct Stencil {
    pub key: String,
    pub name: SharedString,
    pub about: SharedString,
    pub known: bool,
    /// What its shapes were taken for.
    pub guess: SharedString,
    pub choice: Option<StencilChoice>,
}

#[derive(Clone, Debug)]
pub struct Speaker {
    pub key: String,
    pub name: SharedString,
    pub found: Match,
    /// Why this device, or what to do.
    pub how: &'static str,
    /// Devices of the design it could be, by name.
    pub candidates: Vec<(Id, SharedString)>,
}

#[derive(Clone, Debug)]
pub struct Column {
    pub field: Field,
    pub column: Option<usize>,
    /// What the first rows hold there.
    pub sample: SharedString,
    /// Nothing can be imported until this is matched.
    pub missing: bool,
}

/// The choices that belong to what was read.
#[derive(Clone, Debug)]
pub enum Controls {
    None,
    Table {
        kind: TableKind,
        /// The sheets of a workbook that has several, and the one that is read.
        sheets: Vec<SharedString>,
        sheet: usize,
        /// The rows that may hold the headings, and which of them does.
        first: Vec<(usize, SharedString)>,
        heading_row: usize,
        headings: Vec<SharedString>,
        columns: Vec<Column>,
        unused: Vec<String>,
        /// Names in a table of services that only the person knows, the open ones first.
        questions: Vec<Question>,
        /// Whether a blank place is that of the row above, where some are blank.
        blank_repeats: Option<bool>,
    },
    Drawing {
        pages: Vec<PageCard>,
        stencils: Vec<Stencil>,
        with_notes: bool,
    },
    Output {
        commands: Vec<&'static str>,
        speakers: Vec<Speaker>,
    },
}

#[derive(Clone, Debug)]
pub struct Review {
    pub format: Format,
    /// By section, in the order sections first came up.
    pub rows: Vec<Row>,
    pub sections: Vec<SharedString>,
    /// What was not used and why.
    pub left_out: Vec<SharedString>,
    /// What is worth knowing about the rest.
    pub notes: Vec<SharedString>,
    /// How many rows bring another number than they ask for.
    pub amounts: usize,
    pub skipped: usize,
    /// Cables that wait for ports the design does not have, if there are any.
    pub missing_ports: Option<usize>,
    /// What looks like a password, and is left out unless it is ticked.
    pub withheld: Vec<crate::secrets::Row>,
    pub totals: Totals,
    /// The zones that a list gets when it is put in order.
    pub zones: usize,
    pub controls: Controls,
    /// Whether each row would be applied: ticked, with all it needs.
    pub used: Vec<bool>,
}

impl Review {
    pub fn new(preview: &Preview, design: &Document) -> Self {
        let mut sections: Vec<SharedString> = Vec::new();
        let mut known: HashMap<&str, usize> = HashMap::new();
        let mut order: Vec<(usize, usize)> = Vec::with_capacity(preview.changes.len());
        for (i, change) in preview.changes.iter().enumerate() {
            let section = *known.entry(&change.section).or_insert_with(|| {
                sections.push(change.section.clone().into());
                sections.len() - 1
            });
            order.push((section, i));
        }
        order.sort_unstable();
        let place: HashMap<&str, usize> =
            order.iter().enumerate().map(|(row, (_, i))| (preview.changes[*i].id.as_str(), row)).collect();
        let rows = order
            .iter()
            .map(|(section, i)| {
                let change = &preview.changes[*i];
                Row {
                    id: change.id.clone(),
                    group: change.group,
                    on: change.on,
                    section: *section,
                    label: change.label.clone().into(),
                    from: change.from.clone().map(Into::into),
                    to: change.to.clone().into(),
                    source: change.source.clone().map(Into::into),
                    about: change.about.clone().map(Into::into),
                    amount: change.amount.clone().map(Into::into),
                    // One that is missing can never be met, which is what the engine makes of it too.
                    needs: change
                        .needs
                        .iter()
                        .map(|n| place.get(n.as_str()).copied().unwrap_or(usize::MAX))
                        .collect(),
                }
            })
            .collect();
        let mut review = Self {
            format: preview.format,
            rows,
            sections,
            left_out: preview.left_out.iter().map(|n| n.clone().into()).collect(),
            notes: preview.notes.iter().map(|n| n.clone().into()).collect(),
            amounts: preview.amounts,
            skipped: preview.skipped,
            missing_ports: Some(preview.missing_ports).filter(|n| *n > 0),
            withheld: preview
                .withheld
                .iter()
                .map(|w| crate::secrets::Row {
                    key: w.id.clone(),
                    words: w.words.clone().into(),
                    keep: w.keep,
                })
                .collect(),
            totals: preview.totals(),
            zones: zones(preview, design),
            controls: controls(preview, design),
            used: Vec::new(),
        };
        review.settle();
        review
    }

    /// Works out again which rows count.
    pub fn settle(&mut self) {
        let on = |i: &usize| self.rows.get(*i).is_some_and(|r| r.on);
        self.used = self.rows.iter().map(|r| r.on && r.needs.iter().all(on)).collect();
    }

    pub fn count(&self, group: Group) -> usize {
        self.rows.iter().filter(|r| r.group == group).count()
    }

    /// The rows that change with this one: turning a link on brings its devices.
    pub fn with_needs(&self, row: usize, on: bool) -> Vec<usize> {
        let mut out = vec![row];
        if on && let Some(row) = self.rows.get(row) {
            out.extend(row.needs.iter().copied().filter(|n| *n < self.rows.len()));
        }
        out
    }

    /// What the rows with something to look at come to, for the line at the foot.
    pub fn doubles(&self) -> Option<String> {
        let marked = || self.rows.iter().filter(|r| r.about.is_some());
        let left = marked().filter(|r| !r.on && r.group == Group::Conflict).count();
        let shared = marked().filter(|r| r.on).count();
        let left = (left > 0).then(|| {
            format!("Leaves out {} in your design already.", save::count(left, "that is", "that are"))
        });
        let shared = (shared > 0)
            .then(|| format!("{} a name or an address.", save::count(shared, "row shares", "rows share")));
        let said: Vec<String> = left.into_iter().chain(shared).collect();
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// "Needs core-sw1", for a row that is ticked and still would not happen.
    pub fn lacks(&self, row: usize) -> Option<SharedString> {
        let needs = &self.rows.get(row)?.needs;
        let missing = needs.iter().find(|n| self.rows.get(**n).is_none_or(|r| !r.on))?;
        let name = self.rows.get(*missing).map_or("a device that is left out".into(), |r| r.label.clone());
        Some(format!("Needs {name}").into())
    }
}

/// What the first rows hold, unless the column or the row says that it is a secret.
fn samples_of(table: &nexmap_import::Table, field: Field) -> String {
    let heading = table.column(field).and_then(|c| table.headings().get(c));
    if heading.is_some_and(|h| nexmap_model::is_secret_name(h)) {
        return "…".into();
    }
    table.samples(field).iter().map(|s| hidden(s)).collect::<Vec<_>>().join(", ")
}

/// Each row as one line of a menu: "Asset Tag \u{b7} Hostname \u{b7} Category". What stands below a
/// word such as "Password" is not shown, whichever row has the headings.
fn in_short(rows: &[&[String]]) -> Vec<SharedString> {
    let mut covered: HashSet<usize> = HashSet::new();
    let line = |row: &&[String]| {
        let filled = row.iter().enumerate().filter(|(_, c)| !c.trim().is_empty());
        let cells: Vec<&str> =
            filled.map(|(i, c)| if covered.contains(&i) { "\u{2026}" } else { c.trim() }).take(8).collect();
        let all = hidden(&cells.join(" \u{b7} "));
        let named = row.iter().enumerate().filter(|(_, c)| nexmap_model::is_secret_name(c));
        covered.extend(named.map(|(i, _)| i));
        let mut out: String = all.chars().take(56).collect();
        if out.len() < all.len() {
            out.push('\u{2026}');
        }
        out.into()
    };
    rows.iter().map(line).collect()
}

fn controls(preview: &Preview, design: &Document) -> Controls {
    match &preview.source {
        Source::Graph(_) => Controls::None,
        Source::Table(table) => {
            let missing = table.missing_column();
            let columns = table
                .kind()
                .fields()
                .map(|field| {
                    let column = table.column(field);
                    Column {
                        field,
                        column,
                        sample: samples_of(table, field).into(),
                        missing: missing == Some(field),
                    }
                })
                .collect();
            let headings = table.headings().iter().enumerate().map(|(i, h)| {
                if h.is_empty() { format!("Column {}", i + 1).into() } else { hidden(h).into() }
            });
            let (mut rows, mut numbers) = (table.first_rows(), Vec::from_iter(0..table.first_rows().len()));
            if let Some((number, row)) = table.next_headings() {
                rows.push(row);
                numbers.push(number);
            }
            let is_services = table.kind() == TableKind::Services;
            let has_blanks = is_services && (table.has_blank_places() || table.services.blank_repeats);
            Controls::Table {
                kind: table.kind(),
                sheets: table.sheets().into_iter().map(|name| hidden(name).into()).collect(),
                sheet: table.sheet(),
                first: numbers.into_iter().zip(in_short(&rows)).collect(),
                heading_row: table.heading_row(),
                headings: headings.collect(),
                columns,
                unused: table.unused_columns().into_iter().map(hidden).collect(),
                questions: preview.questions.clone(),
                blank_repeats: has_blanks.then_some(table.services.blank_repeats),
            }
        }
        Source::Drawing(drawing) => {
            let pages = drawing.pages().iter().enumerate().map(|(i, page)| PageCard {
                name: hidden(&page.name).into(),
                on: drawing.chosen_pages.contains(&i),
                shapes: page.shapes.len(),
                links: page.link_count(),
            });
            let stencils = drawing.stencil_uses().into_iter().map(|used| {
                let kinds: Vec<&str> = used.kinds.iter().take(3).map(DeviceType::label).collect();
                let shapes = save::count(used.count, "shape", "shapes");
                Stencil {
                    name: if used.stencil.is_empty() {
                        "Plain shapes".into()
                    } else {
                        hidden(&used.stencil).into()
                    },
                    about: if used.example.is_empty() {
                        shapes
                    } else {
                        format!("{shapes}, such as {}", hidden(&used.example))
                    }
                    .into(),
                    known: used.known,
                    guess: kinds.join(", ").into(),
                    choice: drawing.stencils.get(&used.stencil).cloned(),
                    key: used.stencil,
                }
            });
            Controls::Drawing {
                pages: pages.collect(),
                stencils: stencils.collect(),
                with_notes: drawing.with_notes,
            }
        }
        Source::Output(output) => {
            let name = |id: &Id| {
                let device = design.devices.get(id.as_str())?;
                Some((id.clone(), SharedString::from(display_name(device).to_owned())))
            };
            let speakers = output.devices().iter().zip(output.matches(design)).map(|(device, found)| {
                let how = match (&found.target, found.by) {
                    _ if found.is_unclear() => "Could be more than one device. Choose which.",
                    (Target::LeaveOut, _) => "Left out, with its links.",
                    (Target::New, _) => "Not in the design yet.",
                    (_, Some(MatchedBy::Name)) => "Found by its name.",
                    (_, Some(MatchedBy::Serial)) => "Found by its serial number.",
                    (_, Some(MatchedBy::Address)) => "Found by its address.",
                    (_, Some(MatchedBy::Selection)) => {
                        "The output has no name, so this is the selected device."
                    }
                    (_, _) => "Your choice.",
                };
                let mut ids = found.candidates.clone();
                if let Target::Existing(id) = &found.target
                    && !ids.contains(id)
                {
                    ids.push(id.clone());
                }
                Speaker {
                    key: device.key.clone(),
                    name: hidden(&device.name).into(),
                    how,
                    candidates: ids.iter().filter_map(name).collect(),
                    found,
                }
            });
            let mut speakers: Vec<Speaker> = speakers.collect();
            // Those that need an answer come first.
            speakers.sort_by_key(|s| !s.found.is_unclear());
            Controls::Output { commands: output.commands().iter().map(|c| c.label()).collect(), speakers }
        }
    }
}

/// Everything known after reading.
pub struct Read {
    pub preview: Preview,
    pub review: Review,
    pub maps: Arc<Vec<Map>>,
}

/// What a file or some text turned out to be.
pub enum Found {
    Changes(Box<Read>),
    /// Something to draw over, such as a floor plan.
    /// With how it looks, if it can be shown.
    Picture(Picture, Option<Arc<RenderImage>>),
}

fn known(error: ImportError) -> Trouble {
    Trouble { project: error == ImportError::IsProject, ..Trouble::new(error.to_string()) }
}

/// The same, once it is looked at whether the text is a Compose file.
fn known_of(text: &[u8]) -> impl FnOnce(ImportError) -> Trouble {
    move |error| match str::from_utf8(text) {
        Ok(text) if looks_like_compose(text) => Trouble {
            compose: Some(text.to_owned()),
            ..Trouble::new(
                "This is a Docker Compose file. Its services go into Lifelines, so import it on its own.",
            )
        },
        _ => known(error),
    }
}

/// Reads a file or text, whatever it holds.
pub fn look(input: Input, design: &Document, selected: Option<Id>) -> Result<Found, Trouble> {
    let Input::File(path) = input else {
        return digest(input, design, selected).map(|read| Found::Changes(Box::new(read)));
    };
    let bytes = save::read(&path).map_err(Trouble::new)?;
    if is_picture(&bytes) {
        let picture = read_picture(&bytes).map_err(known)?;
        let shown = preview_picture(&picture.href);
        return Ok(Found::Picture(picture, shown));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    settle(read(&bytes, name.as_deref(), design).map_err(known_of(&bytes))?, design, selected)
        .map(|read| Found::Changes(Box::new(read)))
}

/// Reads a table, a drawing or command output. `selected` is the device the person is
/// looking at.
pub fn digest(input: Input, design: &Document, selected: Option<Id>) -> Result<Read, Trouble> {
    let preview = match input {
        Input::File(path) => {
            let bytes = save::read(&path).map_err(Trouble::new)?;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            read(&bytes, name.as_deref(), design).map_err(known_of(&bytes))?
        }
        Input::Text(text) => match read_text(&text, design) {
            // Rows whose headings say nothing to the engine are still rows. The
            // person can say what each column is.
            Err(ImportError::Unrecognised) if looks_like_rows(&text) => {
                read(text.as_bytes(), Some("pasted.csv"), design)
            }
            read => read,
        }
        .map_err(known_of(text.as_bytes()))?,
    };
    settle(preview, design, selected)
}

fn settle(mut preview: Preview, design: &Document, selected: Option<Id>) -> Result<Read, Trouble> {
    if let (Source::Output(output), Some(selected)) = (&mut preview.source, selected) {
        output.selected = Some(selected);
        preview.refresh(design);
    }
    let maps = Arc::new(maps(&preview));
    let review = Review::new(&preview, design);
    Ok(Read { preview, review, maps })
}

/// Whether the first lines all split into the same number of cells, as rows copied
/// from a spreadsheet do and sentences do not.
fn looks_like_rows(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(4).collect();
    // One comma a line may well be prose.
    [('\t', 1), (';', 2), (',', 2)].into_iter().any(|(mark, least)| {
        let mut counts = lines.iter().map(|line| line.matches(mark).count());
        let first = counts.next().unwrap_or(0);
        lines.len() > 1 && first >= least && counts.all(|n| n == first)
    })
}

/// A small picture of each page, from where its devices would go.
fn maps(preview: &Preview) -> Vec<Map> {
    let Source::Drawing(drawing) = &preview.source else { return Vec::new() };
    let shapes: usize = drawing.pages().iter().map(|p| p.shapes.len()).sum();
    if drawing.pages().len() > MOST_MAPS || shapes > MOST_MAPPED {
        return Vec::new();
    }
    let empty = Document::new("");
    (0..drawing.pages().len())
        .map(|page| {
            let mut alone = preview.clone();
            if let Source::Drawing(drawing) = &mut alone.source {
                drawing.chosen_pages = BTreeSet::from([page]);
                drawing.with_notes = false;
            }
            alone.refresh(&empty);
            map(&alone)
        })
        .collect()
}

fn map(preview: &Preview) -> Map {
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut spots: Vec<(f64, f64)> = Vec::new();
    let edits = || preview.changes.iter().flat_map(|c| &c.edits);
    for edit in edits() {
        if let Edit::AddDevice(device) = edit {
            places.insert(device.id.as_str(), spots.len());
            spots.push((device.x + device.width / 2., device.y + device.height / 2.));
        }
    }
    let span = |values: &dyn Fn(&(f64, f64)) -> f64| {
        spots.iter().map(values).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)))
    };
    let ((left, right), (top, bottom)) = (span(&|s| s.0), span(&|s| s.1));
    // One scale both ways, so the page keeps its shape.
    let whole = (right - left).max(bottom - top).max(1.);
    let dots = spots
        .iter()
        .map(|(x, y)| {
            let middle = |v: f64, low: f64, high: f64| (0.5 + (v - (low + high) / 2.) / whole) as f32;
            [middle(*x, left, right), middle(*y, top, bottom)]
        })
        .collect();
    let lines = edits()
        .filter_map(|edit| match edit {
            Edit::AddLink(link) => {
                Some([*places.get(link.source_id.as_str())?, *places.get(link.target_id.as_str())?])
            }
            _ => None,
        })
        .collect();
    Map { dots, lines }
}

/// Counted on a copy, so that what is said before the import is what comes.
pub fn zones(preview: &Preview, design: &Document) -> usize {
    // A list of thousands is not put in order, and a design with something in it is left alone.
    let few = (1..=3_000).contains(&preview.totals().devices);
    if !few || !design.devices.is_empty() || !matches!(preview.source, Source::Table(_)) {
        return 0;
    }
    let mut after = design.clone();
    preview.apply(&mut after);
    crate::editor::zones_to_come(design, &after)
}

/// What an import has brought, counted in the design itself and not in what was planned.
pub fn landed(before: &Document, after: &Document, updates: usize) -> (Totals, usize) {
    let objects = || after.objects.iter().filter(|o| !before.objects.contains(o.id.as_str()));
    let zones = objects().filter(|o| is_site_zone(&o.id)).count();
    let totals = Totals {
        devices: after.devices.iter().filter(|o| !before.devices.contains(o.id.as_str())).count(),
        links: after.links.iter().filter(|o| !before.links.contains(o.id.as_str())).count(),
        vlans: after.vlans.iter().filter(|o| !before.vlans.contains(o.id.as_str())).count(),
        subnets: after.subnets.iter().filter(|o| !before.subnets.contains(o.id.as_str())).count(),
        cables: after.rack_cables.iter().filter(|o| !before.rack_cables.contains(o.id.as_str())).count(),
        objects: objects().count() - zones,
        services: after.services.iter().filter(|o| !before.services.contains(o.id.as_str())).count(),
        people: after.people.iter().filter(|o| !before.people.contains(o.id.as_str())).count(),
        updates,
    };
    (totals, zones)
}

/// What an import adds and changes, in words, with the zones that it draws round places. `done` once
/// it has.
pub fn summary(totals: &Totals, zones: usize, done: bool) -> String {
    let word = |now: &'static str, then: &'static str| if done { then } else { now };
    let parts: Vec<String> = [
        (totals.services, "service", "services"),
        (totals.devices, "device", "devices"),
        (totals.links, "link", "links"),
        (totals.cables, "patch cable", "patch cables"),
        (totals.vlans, "VLAN", "VLANs"),
        (totals.subnets, "subnet", "subnets"),
        (totals.objects, "note or zone", "notes and zones"),
        (totals.people, "person or team", "people and teams"),
    ]
    .into_iter()
    .filter(|(n, _, _)| *n > 0)
    .map(|(n, one, many)| save::count(n, one, many))
    .collect();
    let adds = match parts.as_slice() {
        [] => String::new(),
        [only] => format!("{} {only}.", word("Adds", "Added")),
        [first @ .., last] => format!("{} {} and {last}.", word("Adds", "Added"), first.join(", ")),
    };
    let changes = match totals.updates {
        0 => String::new(),
        n => {
            let makes = word("Makes", "Made");
            format!("{makes} {} to what is there.", save::count(n, "change", "changes"))
        }
    };
    let drawn = match zones {
        0 => String::new(),
        n => format!("{} a zone round each of the {n} places on the diagram.", word("Draws", "Drew")),
    };
    let said: Vec<String> = [adds, drawn, changes].into_iter().filter(|s| !s.is_empty()).collect();
    if said.is_empty() { "Nothing is ticked.".into() } else { said.join(" ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Read {
        match digest(Input::Text(text.into()), &Document::new("Test"), None) {
            Ok(read) => read,
            Err(trouble) => panic!("{}", trouble.why),
        }
    }

    #[test]
    fn a_link_brings_the_devices_it_needs_and_says_when_one_is_missing() {
        let read =
            text(r#"{"devices":[{"name":"sw1"},{"name":"sw2"}],"links":[{"source":"sw1","target":"sw2"}]}"#);
        let mut review = read.review;
        let link = review.rows.iter().position(|r| review.sections[r.section] == "Links").unwrap();
        assert!(review.used[link]);
        let device = review.rows.iter().position(|r| r.label == "sw1").unwrap();
        review.rows[device].on = false;
        review.settle();
        assert!(!review.used[link]);
        assert_eq!(review.lacks(link).as_deref(), Some("Needs sw1"));
        assert!(review.with_needs(link, true).contains(&device));
        assert_eq!(review.with_needs(link, false), [link]);
    }

    #[test]
    fn a_summary_reads_as_a_sentence() {
        let totals = Totals { devices: 1, links: 2, vlans: 3, ..Default::default() };
        assert_eq!(summary(&totals, 0, false), "Adds 1 device, 2 links and 3 VLANs.");
        assert_eq!(summary(&Totals::default(), 0, false), "Nothing is ticked.");
        let totals = Totals { updates: 1, ..Default::default() };
        assert_eq!(summary(&totals, 0, false), "Makes 1 change to what is there.");
    }

    #[test]
    fn the_zones_that_a_list_gets_are_said_before_and_after() {
        let rows = (0..14).map(|n| format!("sw-{n},switch,{}\n", ["North", "South"][n % 2]));
        let csv = format!("Name,Type,Site\n{}", rows.collect::<String>());
        let design = Document::new("Test");
        let Ok(read) = digest(Input::Text(csv), &design, None) else { panic!("a list") };
        let before = summary(&read.review.totals, read.review.zones, false);
        assert_eq!(before, "Adds 14 devices. Draws a zone round each of the 2 places on the diagram.");
        let mut after = design.clone();
        let applied = read.preview.apply(&mut after);
        let after = crate::editor::in_order(&design, &after, &applied.devices).expect("in order");
        let (totals, zones) = landed(&design, &after, 0);
        assert_eq!(summary(&totals, zones, false), before);
        assert_eq!(
            summary(&totals, zones, true),
            "Added 14 devices. Drew a zone round each of the 2 places on the diagram."
        );
    }

    /// Whatever is read, nothing that the window shows has a password in it, also where that
    /// stands in a name. The things come in all the same.
    #[test]
    fn no_word_of_the_window_has_a_password_in_it() {
        const MARK: &str = "Zebra99x";
        let names = ["pw: Zebra99x", "admin / pw: Zebra99x", "NAS password: Zebra99x, attic"];
        let [a, b, c] = names;
        let drawio = format!(
            r#"<mxfile><diagram name="{a}"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" value="{a}" vertex="1"/><mxCell id="2" value="{b}" vertex="1"/><mxCell id="3" value="{c}" edge="1" source="1" target="2"/><mxCell id="4" value="{c}" vertex="1"/></root></mxGraphModel></diagram></mxfile>"#
        );
        let graphml = format!(
            r#"<graphml><graph><node id="{a}"/><node id="n"><data key="label">{b}</data></node><edge source="{a}" target="n"/><edge source="{a}" target="{c}"/></graph></graphml>"#
        );
        let nmap = format!(
            r#"<nmaprun><host><status state="up"/><address addr="10.0.0.1" addrtype="ipv4"/><hostnames><hostname name="{a}"/></hostnames><os><osmatch name="{b}"/></os></host></nmaprun>"#
        );
        let list = |heads: &str| format!("{heads}\n{a}\t{b}\t{c}\nnas\t{c}\t{a}\n{b}\tnas\tx\n");
        let topology = serde_json::json!({
            "devices": [{ "name": a, "notes": b, "model": c }, { "name": b, "location": a }],
            "links": [{ "source": a, "target": b, "name": c }, { "source": a, "target": c }],
        });
        let netbox = serde_json::json!({
            "count": 2, "next": null, "previous": null,
            "results": [
                { "id": 1, "name": a, "device_type": { "model": b, "manufacturer": { "name": c } },
                  "device_role": { "name": a }, "site": { "name": b }, "comments": c, "serial": a,
                  "primary_ip": { "address": "10.0.0.1/24" } },
                { "id": 2, "name": c, "device_type": { "model": a }, "site": { "name": c } }
            ],
        });
        let output = format!(
            "SW1#show interfaces status\nPort      Name               Status       Vlan       Duplex  Speed Type\n\
             Gi1/0/1   {a}       connected    1          a-full  a-1000 10/100/1000BaseTX\n\
             SW1#show vlan brief\nVLAN Name                             Status    Ports\n\
             10   pw:Zebra99x                      active    Gi1/0/1\n"
        );
        let kinds: [(&str, String); 10] = [
            ("draw.io", drawio),
            ("GraphML", graphml),
            ("Nmap", nmap),
            ("devices", list("name\tmodel\tnotes")),
            ("links", list("source\ttarget\tname")),
            ("a column of them", format!("name\tpassword\nnas\t{MARK}\n{a}\t{MARK}\n")),
            ("a table nobody knows", format!("box\twhere\tpassword\n{a}\t{b}\t{MARK}\n{c}\tx\t{MARK}\n")),
            ("topology", topology.to_string()),
            ("NetBox", netbox.to_string()),
            ("output", output),
        ];
        for (kind, given) in kinds {
            let mut design = Document::new("Test");
            // One of them is there already, so that it can differ.
            let own = nexmap_model::Device::new(DeviceType::Nas, 0., 0., "x".into());
            design.devices.insert(nexmap_model::Device {
                name: "nas".into(),
                model: Some("old".into()),
                ..own
            });
            let read = match digest(Input::Text(given), &design, None) {
                Ok(read) => read,
                Err(trouble) => {
                    assert!(!trouble.why.contains(MARK), "{kind}: {}", trouble.why);
                    panic!("{kind} is not read: {}", trouble.why);
                }
            };
            let review = read.review;
            let mut words: Vec<String> = review.sections.iter().map(ToString::to_string).collect();
            for row in &review.rows {
                words.extend([row.label.to_string(), row.to.to_string()]);
                words.extend(row.from.iter().chain(&row.source).map(ToString::to_string));
            }
            words.extend(review.notes.iter().chain(&review.left_out).map(ToString::to_string));
            words.extend(review.withheld.iter().map(|w| w.words.to_string()));
            words.push(format!("{:?}", review.controls));
            for word in &words {
                assert!(!word.contains(MARK), "{kind} shows {word}");
            }
            assert!(!review.rows.is_empty() || ["links", "a table nobody knows"].contains(&kind), "{kind}");
            if ["draw.io", "NetBox", "topology"].contains(&kind) {
                assert!(!review.withheld.is_empty(), "{kind} says nothing of it");
                assert_eq!(read.preview.totals().devices, if kind == "draw.io" { 3 } else { 2 }, "{kind}");
                assert!(
                    review.rows.iter().any(|r| review.sections[r.section] == "Links") || kind == "NetBox"
                );
            }
        }
    }

    #[test]
    fn rows_with_unknown_headings_are_a_table_and_prose_is_not() {
        let read = text("Box\tWhere\nquay-1\tCellar\nquay-2\tLoft\n");
        let Controls::Table { columns, .. } = &read.review.controls else { panic!("not a table") };
        assert!(columns.iter().any(|c| c.missing));
        for prose in ["Dear all, the plan is attached.\nRegards, Sam", "one line, with, commas"] {
            assert!(digest(Input::Text(prose.into()), &Document::new("Test"), None).is_err());
        }
    }

    #[test]
    fn a_project_of_ours_is_known_for_what_it_is() {
        let own = nexmap_model::to_json(&Document::new("Test")).unwrap();
        let read = digest(Input::Text(own), &Document::new("Test"), None);
        assert!(read.err().is_some_and(|t| t.project));
    }
}
