//! The diagram as a PDF: on one page, over readable sheets with an index, or with
//! a page for each zone or site.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, Document, Id, ObjectContent, Point, Rect};
use nexmap_plan::colour::{ColourBy, colour_view};

use crate::{
    Export,
    colour::{BODY, MUTED, SPARK, WHITE},
    diagram::{self, DiagramOptions, NAME_SIZE, Scope},
    draw::{Affine, Drawing, Item, Paint, Text},
    fonts::Font,
    names::{self, filled},
    pdf, progress, rules,
    sheet::{self, Flow, Page},
};

/// How a diagram is spread over pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pages {
    /// One page while its names can be read, else areas, else sheets.
    #[default]
    Auto,
    One,
    /// Overlapping sheets at a readable size, with an index of which is where.
    Sheets,
    /// A page for each zone, or for each site when no zones are drawn.
    Areas,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfOptions {
    pub page: Page,
    pub pages: Pages,
}

/// The size in points that names should print at, and the least that can be read.
const GOOD: f64 = 8.;
const LEAST: f64 = 6.;
/// Enough for a device with its name to be whole on one of two neighbours.
const OVERLAP: f64 = 130.;
const MOST_SHEETS: usize = 80;
/// A few devices should not be blown up to fill the page.
const LARGEST: f64 = 1.1;

#[derive(Clone, Debug, PartialEq)]
struct Sheet {
    /// "B2": column, then row.
    name: String,
    area: Rect,
}

fn letters(i: usize) -> String {
    let own = char::from(b'A' + (i % 26) as u8);
    if i < 26 { own.to_string() } else { format!("{}{own}", letters(i / 26 - 1)) }
}

/// Cuts a drawing into page-sized sheets, without those that hold no device.
/// Returns them with the points one unit of the drawing prints at.
fn plan_sheets(scene: Rect, page: Rect, spots: &[Point]) -> (Vec<Sheet>, f64) {
    for points in [GOOD, 7., LEAST, 5., 4., 3., 2., 1.] {
        let ratio = points / NAME_SIZE;
        let (w, h) = (page.width / ratio, page.height / ratio);
        let count = |whole: f64, size: f64| {
            if whole <= size { 1 } else { ((whole - OVERLAP) / (size - OVERLAP).max(1.)).ceil() as usize }
        };
        let (columns, rows) = (count(scene.width, w), count(scene.height, h));
        if columns.saturating_mul(rows) > 20_000 {
            continue;
        }
        // The slack is spread out instead of leaving a sliver on the last page.
        let start = |from: f64, whole: f64, size: f64, n: usize, i: usize| match n {
            1 => from - (size - whole) / 2.,
            _ => from + i as f64 * (whole - size) / (n - 1) as f64,
        };
        let sheets: Vec<Sheet> = (0..rows)
            .flat_map(|r| (0..columns).map(move |c| (r, c)))
            .map(|(r, c)| Sheet {
                name: format!("{}{}", letters(c), r + 1),
                area: Rect {
                    x: start(scene.x, scene.width, w, columns, c),
                    y: start(scene.y, scene.height, h, rows, r),
                    width: w,
                    height: h,
                },
            })
            .filter(|s| spots.iter().any(|p| s.area.contains(*p)))
            .collect();
        if sheets.len() <= MOST_SHEETS {
            return (sheets, ratio);
        }
    }
    (Vec::new(), 1.)
}

/// A link that leaves its page.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Crossing {
    from: String,
    to: String,
    /// "10G, VLAN 10, 20"
    about: String,
    /// The area the other end is in.
    area: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Area {
    name: String,
    /// Its devices, and the objects drawn with them.
    ids: HashSet<Id>,
    crossings: Vec<Crossing>,
}

/// An area for each labelled zone, or for each site when fewer than two zones hold
/// devices. `None` when that does not split the design either. A device in nested
/// zones belongs to the innermost, and what is in none comes last.
fn plan_areas(document: &Document, devices: &[&Device], whole: &Scope) -> Option<Vec<Area>> {
    let mut zones: Vec<(&Id, Rect, &str)> = document
        .objects
        .iter()
        .filter_map(|o| match &o.content {
            ObjectContent::Shape { label, .. } => Some((&o.id, o.bounds(), filled(label.as_deref())?)),
            _ => None,
        })
        .collect();
    zones.sort_by(|a, b| (a.1.width * a.1.height).total_cmp(&(b.1.width * b.1.height)));
    let mut key_of: HashMap<&Id, (String, String)> = devices
        .iter()
        .filter_map(|d| {
            let zone = zones.iter().find(|z| z.1.contains(d.bounds().center()))?;
            Some((&d.id, (zone.0.as_str().to_owned(), zone.2.to_owned())))
        })
        .collect();
    let distinct =
        |keys: &HashMap<&Id, (String, String)>| keys.values().map(|k| &k.0).collect::<HashSet<_>>().len();
    if distinct(&key_of) < 2 {
        let sites = colour_view(document, ColourBy::Site, None);
        key_of = devices
            .iter()
            .filter_map(|d| {
                let tag = sites.devices.get(&d.id)?;
                Some((&d.id, (tag.marks.first()?.key.clone(), tag.names.clone())))
            })
            .collect();
        if distinct(&key_of) < 2 {
            return None;
        }
    }
    let mut keys: Vec<&(String, String)> = key_of.values().collect::<HashSet<_>>().into_iter().collect();
    keys.sort_by_key(|k| (k.1.to_lowercase(), k.0.clone()));
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut areas: Vec<Area> = Vec::new();
    for (key, name) in keys {
        // Two areas may share a name, and a reference must not be in doubt.
        let same =
            areas.iter().filter(|a| a.name == *name || a.name.starts_with(&format!("{name} ("))).count();
        let name = if same > 0 { format!("{name} ({})", same + 1) } else { name.clone() };
        index.insert(key, areas.len());
        areas.push(Area { name: names::short(&name, 80), ..Area::default() });
    }
    let rest = areas.len();
    areas.push(Area { name: "Everything else".into(), ..Area::default() });
    let mut area_of: HashMap<&Id, usize> = HashMap::new();
    for d in devices {
        let area = key_of.get(&d.id).and_then(|k| index.get(k.0.as_str())).copied().unwrap_or(rest);
        areas[area].ids.insert(d.id.clone());
        area_of.insert(&d.id, area);
    }

    let port = |id: &Id, iface: Option<&Id>, typed: Option<&str>| {
        let device = document.devices.get(id.as_str());
        let named = iface.and_then(|i| device?.interface(i.as_str())).map(|i| i.name.as_str());
        let name = device.map_or("", |d| d.name.as_str());
        names::short(&format!("{name} {}", filled(named).or(filled(typed)).unwrap_or_default()), 80)
    };
    for l in document.links.iter() {
        let (Some(&a), Some(&b)) = (area_of.get(&l.source_id), area_of.get(&l.target_id)) else { continue };
        if a == b {
            continue;
        }
        let source = port(&l.source_id, l.source_iface_id.as_ref(), l.source_interface.as_deref());
        let target = port(&l.target_id, l.target_iface_id.as_ref(), l.target_interface.as_deref());
        let vlan = filled(l.vlan.as_deref()).map(|v| format!("VLAN {v}"));
        let about = [filled(l.name.as_deref()), filled(l.bandwidth.as_deref()), vlan.as_deref()];
        let about = names::short(&about.into_iter().flatten().collect::<Vec<_>>().join(", "), 80);
        let mut add = |here: usize, from: &str, to: &str, area| {
            areas[here].crossings.push(Crossing {
                from: from.into(),
                to: to.into(),
                about: about.clone(),
                area,
            });
        };
        add(a, &source, &target, b);
        add(b, &target, &source, a);
    }

    // Notes and pictures go with the area they lie on or point at.
    let boxes: Vec<Option<Rect>> = areas
        .iter()
        .map(|a| {
            let own = devices.iter().filter(|d| a.ids.contains(&d.id)).map(|d| d.bounds());
            own.reduce(|a, b| a.union(&b))
        })
        .collect();
    for o in document.objects.iter().filter(|o| matches!(whole, Scope::Whole) || in_scope(whole, &o.id)) {
        let own = index.get(o.id.as_str()).copied();
        let pointed = match &o.content {
            ObjectContent::Text { anchor: Some(nexmap_model::Anchor::Device { id }), .. } => {
                area_of.get(id).copied()
            }
            _ => None,
        };
        let near = || {
            let c = o.bounds().center();
            boxes.iter().position(|b| {
                b.is_some_and(|b| {
                    Rect { x: b.x - 80., y: b.y - 80., width: b.width + 160., height: b.height + 160. }
                        .contains(c)
                })
            })
        };
        let is_zone = matches!(o.content, ObjectContent::Shape { .. });
        if let Some(area) = own.or(pointed).or_else(|| if is_zone { None } else { near() }) {
            areas[area].ids.insert(o.id.clone());
        }
    }
    if areas[rest].ids.is_empty() {
        areas.pop();
    }
    Some(areas)
}

fn in_scope(scope: &Scope, id: &Id) -> bool {
    match scope {
        Scope::Whole => true,
        Scope::Only(ids) => ids.contains(id),
    }
}

/// Sets a drawing on a page. Only what falls in `crop` is written.
fn place(page: &mut Drawing, drawing: &Drawing, crop: Rect, room: Rect, largest: f64) -> (f64, Point) {
    let ratio = (room.width / crop.width).min(room.height / crop.height).min(largest);
    let at = Point {
        x: room.x + (room.width - crop.width * ratio) / 2.,
        y: room.y + (room.height - crop.height * ratio) / 2.,
    };
    let mut items: Vec<Item> = Vec::new();
    if let Some(ground) = drawing.ground.filter(|g| *g != WHITE) {
        items.push(Item::Rect { rect: crop, radius: 0., paint: Paint::fill(ground) });
    }
    let shows = |i: &&Item| i.bounds().is_none_or(|b| b.intersects(&crop));
    items.extend(drawing.items.iter().filter(shows).cloned());
    page.symbols.extend(drawing.symbols.clone());
    let shift = Affine([ratio, 0., 0., ratio, at.x - crop.x * ratio, at.y - crop.y * ratio]);
    page.push(Item::placed(shift, Some(crop), items));
    (ratio, at)
}

const ROW: f64 = 12.;

/// The links that leave a page, a line each.
fn crossings(page: &mut Drawing, rows: &[Crossing], top: f64, body: Rect, page_of: &[(String, usize)]) {
    page.text(Text::eyebrow(body.x, top, 7.5, "Connections to other pages"));
    page.push(sheet::rule(body.x, top + 4., body.width, crate::colour::EDGE));
    for (i, c) in rows.iter().enumerate() {
        let y = top + 4. + ROW * (i + 1) as f64;
        let to = page_of.get(c.area).map_or(String::new(), |(name, n)| format!("{name}, page {n}"));
        let cells = [
            (0., 0.27, c.from.clone(), Font::Mono),
            (0.28, 0.27, format!("to {}", c.to), Font::Mono),
            (0.56, 0.22, c.about.clone(), Font::Sans),
            (0.79, 0.21, to, Font::Sans),
        ];
        for (x, width, text, font) in cells {
            let text = Text::new(body.x + x * body.width, y, 8., text).font(font).colour(BODY);
            page.text(text.fit(width * body.width));
        }
    }
}

/// Lists the declared rules, each with what breaks it.
pub(crate) fn rules_pages(document: &Document, page: Page) -> Vec<Drawing> {
    let report = rules::report(document);
    if report.is_empty() {
        return Vec::new();
    }
    let mut flow = Flow::new(page, "Declared rules", &document.project.name);
    let verdict = format!("{}, checked against the whole design.", rules::verdict(&report));
    flow.paragraph(&verdict, 9.5, Font::Sans, MUTED, 0.);
    flow.space(8.);
    let rows: Vec<Vec<sheet::Cell>> = report
        .iter()
        .flat_map(|e| {
            let mut rows = vec![vec![
                e.label.clone().into(),
                e.status.label().to_owned().into(),
                String::new().into(),
                e.detail.clone().into(),
            ]];
            let mut offenders = e.offenders.iter();
            // The first offender shares its rule's row.
            if e.detail.is_empty()
                && let Some(first) = offenders.next()
            {
                rows[0][2] = names::short(&first.name, 120).into();
                rows[0][3] = first.reason.clone().into();
            }
            rows.extend(offenders.map(|o| {
                vec![
                    String::new().into(),
                    String::new().into(),
                    names::short(&o.name, 120).into(),
                    o.reason.clone().into(),
                ]
            }));
            rows
        })
        .collect();
    let columns = [
        sheet::Column::text("Rule"),
        sheet::Column::text("Status"),
        sheet::Column::mono("Object"),
        sheet::Column::text("Reason"),
    ];
    flow.table(&columns, &rows);
    flow.pages
}

/// Every page of the diagram, and things to tell the person.
pub(crate) fn build(
    document: &Document,
    options: &DiagramOptions,
    print: &PdfOptions,
) -> (Vec<Drawing>, Vec<String>) {
    let whole = diagram::scene(document, options);
    let mut notes = whole.notes;
    let project = &document.project.name;
    let body = print.page.body();
    let view = whole.drawing.view;
    let devices: Vec<&Device> =
        whole.spots.iter().filter_map(|(id, _)| document.devices.get(id.as_str())).collect();
    let areas = matches!(print.pages, Pages::Auto | Pages::Areas)
        .then(|| plan_areas(document, &devices, &options.scope))
        .flatten();
    let (width, height) = print.page.size();
    let margin = 24.;
    let full = Rect { x: margin, y: margin, width: width - 2. * margin, height: height - 2. * margin };
    let printed = NAME_SIZE * (full.width / view.width).min(full.height / view.height).min(LARGEST);
    let way = match print.pages {
        Pages::Auto if printed >= LEAST => Pages::One,
        Pages::Auto if areas.is_some() => Pages::Areas,
        Pages::Auto => Pages::Sheets,
        Pages::Areas if areas.is_none() => {
            notes.push(
                "There are no zones or sites to split by, so the pages are sheets of one drawing.".into(),
            );
            Pages::Sheets
        }
        way => way,
    };
    let mut pages: Vec<Drawing> = Vec::new();
    let mut smallest = f64::INFINITY;
    let titled = |title: &str| {
        let mut page = sheet::blank(print.page);
        sheet::heading(&mut page, title, project);
        page
    };
    match way {
        Pages::Areas => {
            let areas = areas.unwrap_or_default();
            // A list may take a third of its page; the rest follows on pages of its own.
            let under = ((body.height / 3. - ROW * 1.5) / ROW) as usize;
            let per_page = ((body.height - ROW * 2.) / ROW) as usize;
            let mut next = 2;
            let page_of: Vec<(String, usize)> = areas
                .iter()
                .map(|a| {
                    let own = next;
                    next += 1 + a.crossings.len().saturating_sub(under).div_ceil(per_page);
                    (a.name.clone(), own)
                })
                .collect();
            let mut overview = titled("Overview");
            place(&mut overview, &whole.drawing, view, body, LARGEST);
            pages.push(overview);
            for (area, (_, own)) in areas.iter().zip(&page_of) {
                let part = DiagramOptions { scope: Scope::Only(area.ids.clone()), ..options.clone() };
                let drawing = diagram::draw(document, &part);
                let mut page = titled(&area.name);
                let here = area.crossings.len().min(under);
                let list = if here > 0 { ROW * (here as f64 + 1.5) } else { 0. };
                let room = Rect { height: body.height - list, ..body };
                let (ratio, _) = place(&mut page, &drawing, drawing.view, room, LARGEST);
                smallest = smallest.min(ratio * NAME_SIZE);
                let (first, rest) = area.crossings.split_at(here);
                if here > 0 {
                    crossings(&mut page, first, body.y + room.height + ROW, body, &page_of);
                }
                pages.push(page);
                for rows in rest.chunks(per_page.max(1)) {
                    let mut page = titled(&format!("{}, continued from page {own}", area.name));
                    crossings(&mut page, rows, body.y + ROW, body, &page_of);
                    pages.push(page);
                }
            }
        }
        Pages::Sheets => {
            let spots: Vec<Point> = whole.spots.iter().map(|s| s.1.center()).collect();
            let (sheets, ratio) = plan_sheets(view, body, &spots);
            smallest = ratio * NAME_SIZE;
            if sheets.len() < 2 {
                let mut page = titled("Diagram");
                place(&mut page, &whole.drawing, view, body, LARGEST);
                pages.push(page);
            } else {
                let mut index = titled("Which sheet is where");
                let (ratio, at) = place(&mut index, &whole.drawing, view, body, LARGEST);
                for (i, s) in sheets.iter().enumerate() {
                    let (x, y) = (at.x + (s.area.x - view.x) * ratio, at.y + (s.area.y - view.y) * ratio);
                    let (w, h) = (s.area.width * ratio, s.area.height * ratio);
                    index.push(Item::rect(x, y, w, h, 0., Paint::line(SPARK, 0.7)));
                    let label = Text::new(x + 5., y + 11., 8., format!("{}  p. {}", s.name, i + 2))
                        .font(Font::MonoSemi)
                        .colour(SPARK);
                    index.push(Item::rect(x + 1., y + 1., label.width() + 8., 14., 0., Paint::fill(WHITE)));
                    index.text(label);
                }
                pages.push(index);
                for s in &sheets {
                    let mut page = titled(&format!("Sheet {}", s.name));
                    place(&mut page, &whole.drawing, s.area, body, f64::INFINITY);
                    pages.push(page);
                }
            }
        }
        _ => {
            let mut page = sheet::blank(print.page);
            let (ratio, _) = place(&mut page, &whole.drawing, view, full, LARGEST);
            smallest = ratio * NAME_SIZE;
            pages.push(page);
        }
    }
    if smallest < LEAST {
        let size = if smallest < 1. { "under 1".to_owned() } else { format!("about {}", smallest.round()) };
        notes.push(format!(
            "The smallest names print at {size} pt, which is hard to read. Try larger paper, or split the diagram over pages."
        ));
    }
    pages.extend(rules_pages(document, print.page));
    // A drawing with the page to itself carries no number.
    sheet::number(&mut pages, &options.stamp(), usize::from(way == Pages::One));
    pages.iter_mut().for_each(|p| p.title.clone_from(project));
    (pages, notes)
}

/// The diagram as a PDF, with the declared rules after it.
pub fn pdf(document: &Document, options: &DiagramOptions, print: &PdfOptions) -> Export {
    let mut halves = progress::stage(2);
    halves.next();
    let (pages, notes) = build(document, options, print);
    halves.next();
    Export {
        file_name: names::file_name(&document.project.name, "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title: &document.project.name, true_size: false }),
        notes,
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{CanvasObject, DeviceType, Link, ShapeKind};

    use super::*;

    const PAGE: Rect = Rect { x: 0., y: 0., width: 760., height: 480. };

    fn view(width: f64, height: f64) -> Rect {
        Rect { x: 0., y: 0., width, height }
    }

    #[test]
    fn names_print_at_a_readable_size_with_every_device_whole_on_some_sheet() {
        let spots: Vec<Point> = (0..40)
            .flat_map(|x| {
                (0..20).map(move |y| Point { x: 60. + 130. * f64::from(x), y: 60. + 130. * f64::from(y) })
            })
            .collect();
        let (sheets, ratio) = plan_sheets(view(5300., 2700.), PAGE, &spots);
        assert!(ratio * NAME_SIZE >= GOOD - 1e-9 && sheets.len() > 4);
        for p in spots {
            let whole = |s: &Sheet| {
                p.x - 34. >= s.area.x
                    && p.x + 34. <= s.area.x + s.area.width
                    && p.y - 34. >= s.area.y
                    && p.y + 48. <= s.area.y + s.area.height
            };
            assert!(sheets.iter().any(whole), "{p:?}");
        }
    }

    #[test]
    fn empty_sheets_are_left_out_and_there_are_never_hundreds() {
        let corners = [Point { x: 10., y: 10. }, Point { x: 8990., y: 8990. }];
        assert_eq!(plan_sheets(view(9000., 9000.), PAGE, &corners).0.len(), 2);
        assert_eq!(plan_sheets(view(100., 100.), PAGE, &corners[..1]).0.len(), 1);
        let spots: Vec<Point> =
            (0..5000).map(|i| Point { x: f64::from(i) * 2000., y: f64::from(i % 71) * 9e4 }).collect();
        assert!(plan_sheets(view(1e7, 1e7), PAGE, &spots).0.len() <= MOST_SHEETS);
        assert_eq!((letters(0), letters(27)), ("A".into(), "AB".into()));
    }

    fn zoned() -> Document {
        let mut d = Document::new("z");
        for (i, id) in ["a1", "a2", "b1", "c1"].into_iter().enumerate() {
            let x = i as f64 * 400.;
            d.devices.insert(crate::testing::device(&d, id, DeviceType::Switch, x, 100.));
        }
        for (id, x, width) in [("za", -50., 600.), ("zb", 750., 200.)] {
            let mut zone =
                CanvasObject::shape(Rect { x, y: 0., width, height: 300. }, ShapeKind::Rect, "l".into());
            zone.id = id.into();
            if let ObjectContent::Shape { label, .. } = &mut zone.content {
                *label = Some("Floor".into());
            }
            d.objects.insert(zone);
        }
        for (id, a, b) in [("1", "a1", "a2"), ("2", "a2", "b1"), ("3", "b1", "c1")] {
            let l = Link { bandwidth: Some("10G".into()), ..crate::testing::link(&d, id, a, b) };
            d.links.insert(l);
        }
        d
    }

    #[test]
    fn a_page_for_each_zone_lists_what_leaves_it_at_both_ends() {
        let d = zoned();
        let devices: Vec<&Device> = d.devices.iter().collect();
        let areas = plan_areas(&d, &devices, &Scope::Whole).unwrap();
        let names: Vec<&str> = areas.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Floor", "Floor (2)", "Everything else"]);
        assert_eq!(areas.iter().map(|a| a.crossings.len()).collect::<Vec<_>>(), [1, 2, 1]);
        let first = &areas[0].crossings[0];
        assert_eq!(
            (first.from.as_str(), first.to.as_str(), first.about.as_str(), first.area),
            ("a2", "b1", "10G", 1)
        );
        let own = |id: &str| areas.iter().filter(|a| a.ids.contains(id)).count();
        assert!(["a1", "a2", "b1", "c1", "za", "zb"].iter().all(|id| own(id) == 1));
    }

    #[test]
    fn without_zones_or_sites_the_pages_are_sheets_and_say_so() {
        let mut d = zoned();
        d.objects.retain(|_| false);
        let print = PdfOptions { pages: Pages::Areas, ..Default::default() };
        let (_, notes) = build(&d, &DiagramOptions::default(), &print);
        assert!(notes[0].contains("no zones or sites"), "{notes:?}");
    }

    #[test]
    fn one_page_while_it_can_be_read_and_then_more() {
        let mut d = zoned();
        let auto = |d: &Document| {
            build(
                d,
                &DiagramOptions::default(),
                &PdfOptions { page: Page { landscape: true, ..Default::default() }, ..Default::default() },
            )
            .0
            .len()
        };
        assert_eq!(auto(&d), 1);
        d.devices.update("c1", |x| x.x = 6000.);
        assert_eq!(auto(&d), 4);
        d.objects.retain(|_| false);
        assert!(auto(&d) >= 3);
    }
}
