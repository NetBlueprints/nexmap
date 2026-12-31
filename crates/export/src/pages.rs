//! The diagram as a PDF: on one page, over readable sheets with an index, or with
//! a page for each zone or site.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, Document, Id, ObjectContent, Point, Rect};
use nexmap_plan::{
    nameless::letters,
    sites::{self, Level, NO_PLACE, Split},
};

use crate::{
    Export,
    bare::Taken,
    colour::{BODY, MUTED, SPARK, WHITE},
    diagram::{self, DiagramOptions, NAME_SIZE, Scope},
    draw::{Affine, Drawing, Item, Paint, Text},
    fonts::Font,
    layers,
    names::{self, filled},
    pdf, progress, rules,
    sheet::{self, Flow, Head, Page},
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
    /// An overview of the sites, buildings, floors or rooms, and a page for each.
    Sites(Level),
    /// A page for each saved view.
    Views,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfOptions {
    pub page: Page,
    pub pages: Pages,
}

/// The size in points that names should print at, and the least that can be read.
const GOOD: f64 = 8.;
pub const LEAST: f64 = 6.;
/// Enough for a device with its name to be whole on one of two neighbours.
const OVERLAP: f64 = 130.;
const MOST_SHEETS: usize = 80;
/// A few devices should not be blown up to fill the page.
const LARGEST: f64 = 1.1;
/// How tall a logo is at the foot of a page that has only the drawing.
const FOOT: f64 = 26.;
/// And how much the name of the organisation takes there by itself.
const LINE: f64 = 10.;

#[derive(Clone, Debug, PartialEq)]
struct Sheet {
    /// "B2": column, then row.
    name: String,
    area: Rect,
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
    /// The device on this page.
    device: Id,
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

/// What to split a design by, once that is settled.
enum Cut {
    Zones,
    Sites(Split),
    Views,
}

/// The areas of a design by name, and which one each device is in.
struct Parts<'a> {
    names: Vec<String>,
    of: HashMap<&'a Id, usize>,
    /// The zone each area is, where it is one.
    zones: HashMap<&'a Id, usize>,
    /// For what is in none of them.
    rest: &'static str,
}

/// A part for each labelled zone. A device in nested zones belongs to the innermost.
fn by_zone<'a>(document: &'a Document, devices: &[&'a Device]) -> Parts<'a> {
    let mut zones: Vec<(&Id, Rect, &str)> = document
        .objects
        .iter()
        .filter_map(|o| match &o.content {
            ObjectContent::Shape { label, .. } => Some((&o.id, o.bounds(), filled(label.as_deref())?)),
            _ => None,
        })
        .collect();
    zones.sort_by(|a, b| (a.1.width * a.1.height).total_cmp(&(b.1.width * b.1.height)));
    let zone_of: Vec<(&Id, usize)> = devices
        .iter()
        .filter_map(|d| {
            let zone = zones.iter().position(|z| z.1.contains(d.bounds().center()))?;
            Some((&d.id, zone))
        })
        .collect();
    let used: HashSet<usize> = zone_of.iter().map(|(_, z)| *z).collect();
    let mut used: Vec<usize> = used.into_iter().collect();
    used.sort_by_key(|&z| (zones[z].2.to_lowercase(), zones[z].0.clone()));
    let place: HashMap<usize, usize> = used.iter().enumerate().map(|(i, &z)| (z, i)).collect();
    Parts {
        names: used.iter().map(|&z| zones[z].2.to_owned()).collect(),
        of: zone_of.iter().filter_map(|(id, z)| Some((*id, *place.get(z)?))).collect(),
        zones: used.iter().enumerate().map(|(i, &z)| (zones[z].0, i)).collect(),
        rest: "Everything else",
    }
}

fn by_site<'a>(split: &Split, devices: &[&'a Device]) -> Parts<'a> {
    let names: Vec<String> = split.groups.iter().filter(|g| g.has_place()).map(|g| g.name.clone()).collect();
    let of = |d: &&'a Device| Some((&d.id, split.of(&d.id).filter(|&g| split.groups[g].has_place())?));
    Parts { of: devices.iter().filter_map(of).collect(), names, zones: HashMap::new(), rest: NO_PLACE }
}

/// A part for each saved view. A view shows a part of the drawing and some of the
/// layers, and a device can be in several: it goes with the one that is closest up.
fn by_view<'a>(document: &Document, devices: &[&'a Device]) -> Parts<'a> {
    /// About what a window shows. A view does not say how large its window was.
    const WINDOW: (f64, f64) = (1280., 800.);
    let areas: Vec<Option<Rect>> = document
        .views
        .iter()
        .map(|v| {
            let c = v.camera?;
            let fine = [c.tx, c.ty, c.scale].iter().all(|n| n.is_finite()) && c.scale > 0.;
            fine.then_some(Rect {
                x: -c.tx / c.scale,
                y: -c.ty / c.scale,
                width: WINDOW.0 / c.scale,
                height: WINDOW.1 / c.scale,
            })
        })
        .collect();
    let iso = |v: &nexmap_model::View| v.projection == Some(nexmap_model::Projection::Iso);
    let of = |d: &&'a Device| {
        let seen = document.views.iter().zip(&areas).enumerate().filter(|(_, (v, area))| {
            // Seen from a corner, what is where is another matter, so only layers count.
            let here = area.is_none_or(|a| iso(v) || a.contains(d.bounds().center()));
            here && !v.hidden_layers.contains(&d.layer_id)
        });
        let wide = |area: &Option<Rect>| area.map_or(f64::INFINITY, |a| a.width);
        seen.min_by(|a, b| wide(a.1.1).total_cmp(&wide(b.1.1))).map(|(i, _)| (&d.id, i))
    };
    let of: HashMap<&Id, usize> = devices.iter().filter_map(of).collect();
    let name = |v: &nexmap_model::View| filled(Some(&v.name)).unwrap_or("View").to_owned();
    Parts {
        names: document.views.iter().map(name).collect(),
        of,
        zones: HashMap::new(),
        rest: "In no saved view",
    }
}

/// An area for each part that holds devices, and one for what is in none. `None` when
/// that does not split the design.
/// `vlans` is what the VLANs of each link are called where their numbers are not said.
fn plan_areas(
    document: &Document,
    devices: &[&Device],
    whole: &Scope,
    cut: &Cut,
    vlans: Option<&HashMap<Id, String>>,
) -> Option<Vec<Area>> {
    let parts = match cut {
        Cut::Zones => by_zone(document, devices),
        Cut::Sites(split) => by_site(split, devices),
        Cut::Views => by_view(document, devices),
    };
    let used: HashSet<usize> = parts.of.values().copied().collect();
    if used.is_empty() || (used.len() < 2 && matches!(cut, Cut::Zones)) {
        return None;
    }
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut areas: Vec<Area> = Vec::new();
    for (part, name) in parts.names.iter().enumerate().filter(|(i, _)| used.contains(i)) {
        // Two areas may share a name, and a reference must not be in doubt.
        let same =
            areas.iter().filter(|a| a.name == *name || a.name.starts_with(&format!("{name} ("))).count();
        let name = if same > 0 { format!("{name} ({})", same + 1) } else { name.clone() };
        index.insert(part, areas.len());
        areas.push(Area { name: names::short(&name, 80), ..Area::default() });
    }
    let rest = areas.len();
    areas.push(Area { name: parts.rest.into(), ..Area::default() });
    let mut area_of: HashMap<&Id, usize> = HashMap::new();
    for d in devices {
        let area = parts.of.get(&d.id).and_then(|part| index.get(part)).copied().unwrap_or(rest);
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
        let vlan = filled(l.vlan.as_deref()).and_then(|v| match vlans {
            Some(called) => called.get(&l.id).cloned(),
            None => Some(format!("VLAN {v}")),
        });
        let about = [filled(l.name.as_deref()), filled(l.bandwidth.as_deref()), vlan.as_deref()];
        let about = names::short(&about.into_iter().flatten().collect::<Vec<_>>().join(", "), 80);
        let mut add = |here: usize, device: &Id, from: &str, to: &str, area| {
            areas[here].crossings.push(Crossing {
                device: device.clone(),
                from: from.into(),
                to: to.into(),
                about: about.clone(),
                area,
            });
        };
        add(a, &l.source_id, &source, &target, b);
        add(b, &l.target_id, &target, &source, a);
    }
    // From the top of the drawing down, with those of one device together.
    let place: HashMap<&Id, usize> = {
        let mut order: Vec<&&Device> = devices.iter().collect();
        order.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        order.into_iter().enumerate().map(|(i, d)| (&d.id, i)).collect()
    };
    for area in &mut areas {
        area.crossings.sort_by_key(|c| (place.get(&c.device).copied(), c.area));
    }

    if !matches!(cut, Cut::Zones) {
        for area in &mut areas {
            let own = sites::belongings(document, &area.ids).into_iter().filter(|id| in_scope(whole, id));
            // The page is the site already, so a zone round all of it says nothing more.
            let own: Vec<Id> = own.filter(|id| !sites::is_site_zone(id)).collect();
            area.ids.extend(own);
        }
        if areas[rest].ids.is_empty() {
            areas.pop();
        }
        return Some(areas);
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
        let own = parts.zones.get(&o.id).and_then(|part| index.get(part)).copied();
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

/// The links that leave a page, a line each. The numbers are those beside the devices.
fn crossings(
    page: &mut Drawing,
    rows: &[Crossing],
    first: usize,
    top: f64,
    body: Rect,
    page_of: &[(String, usize)],
) {
    page.text(Text::eyebrow(body.x, top, 7.5, "Links to other pages"));
    page.push(sheet::rule(body.x, top + 4., body.width, crate::colour::EDGE));
    for (i, c) in rows.iter().enumerate() {
        let y = top + 4. + ROW * (i + 1) as f64;
        let to = page_of.get(c.area).map_or(String::new(), |(name, n)| format!("page {n}, {name}"));
        let number = Text::new(body.x, y, 8., (first + i).to_string()).font(Font::MonoSemi).colour(SPARK);
        page.text(number);
        let cells = [
            (0.04, 0.24, c.from.clone(), Font::Mono),
            (0.29, 0.25, format!("to {}", c.to), Font::Mono),
            (0.55, 0.19, c.about.clone(), Font::Sans),
            (0.75, 0.25, to, Font::SansSemi),
        ];
        for (x, width, text, font) in cells {
            let text = Text::new(body.x + x * body.width, y, 8., text).font(font).colour(BODY);
            page.text(text.fit(width * body.width - 6.));
        }
    }
}

/// Marks beside the devices whose links go on elsewhere: their numbers in the list.
fn marks(page: &mut Drawing, rows: &[Crossing], spots: &[(&Id, Rect)], place: impl Fn(Point) -> Point) {
    let spot: HashMap<&Id, Rect> = spots.iter().copied().collect();
    let mut at = 0;
    for own in rows.chunk_by(|a, b| a.device == b.device) {
        let (first, last) = (at + 1, at + own.len());
        at = last;
        let Some(r) = spot.get(&own[0].device) else { continue };
        let corner = place(Point { x: r.center().x + 22., y: r.y });
        let text = if first == last { first.to_string() } else { format!("{first}–{last}") };
        let text = Text::new(corner.x + 3., corner.y + 3., 7., text).font(Font::MonoSemi).colour(WHITE);
        page.push(Item::rect(corner.x, corner.y - 4.5, text.width() + 6., 10., 2., Paint::fill(SPARK)));
        page.text(text);
    }
}

/// What the marks and lines of a page mean, on one line.
fn key_line(page: &mut Drawing, y: f64, body: Rect, list: Option<&str>, dashed: bool, count: &str) {
    let mut x = body.x;
    let say = |page: &mut Drawing, x: f64, text: &str| {
        let text = Text::new(x, y, 7.5, text).colour(MUTED);
        let end = x + text.width() + 18.;
        page.text(text);
        end
    };
    let line = |x: f64, dash: &[f64]| {
        Item::line(
            &[Point { x, y: y - 2.5 }, Point { x: x + 20., y: y - 2.5 }],
            Paint::line(BODY, 1.).dashed(dash),
        )
    };
    page.push(line(x, &[]));
    x = say(page, x + 25., "Link");
    if dashed {
        page.push(line(x, &[4., 3.]));
        x = say(page, x + 25., "Link drawn dashed, or not seen on a cable");
    }
    if let Some(list) = list {
        page.push(Item::rect(x, y - 7., 10., 9., 2., Paint::fill(SPARK)));
        page.text(Text::new(x + 3., y, 7., "1").font(Font::MonoSemi).colour(WHITE));
        x = say(page, x + 15., &format!("Leads to another page: see the list {list}"));
    }
    say(page, x, count);
}

/// The overview of a design by site: a card for each, with its page, and the links
/// between them. Returns the size its smallest text prints at.
fn site_map(
    document: &Document,
    page: &mut Drawing,
    split: &Split,
    overview: &sites::Overview,
    page_of: &dyn Fn(usize) -> Option<usize>,
    body: Rect,
) -> f64 {
    let room = Rect { height: body.height - 20., ..body };
    let mut items: Vec<Item> = Vec::new();
    for line in &overview.lines {
        items.push(Item::line(line, Paint::line([0x6b, 0x6b, 0x6b], 1.3)));
    }
    for (tie, at) in split.ties.iter().zip(&overview.counts) {
        let text = Text::new(at.x, at.y + 4., 12., tie.links.len().to_string())
            .font(Font::MonoMedium)
            .colour(BODY)
            .anchor(crate::draw::Anchor::Middle);
        let wide = text.width() + 8.;
        items.push(Item::rect(at.x - wide / 2., at.y - 7., wide, 14., 2., Paint::fill(WHITE)));
        items.push(Item::Text(text));
    }
    for (i, (group, card)) in split.groups.iter().zip(&overview.cards).enumerate() {
        let (x, y) = (card.x, card.y);
        let edge = Paint::fill(WHITE).edge(crate::colour::EDGE, 1.2);
        items.push(Item::rect(x, y, card.width, card.height, 5., edge));
        items.push(Item::rect(x, y + 14., 3., 20., 0., Paint::fill(SPARK)));
        // Rooms of one floor have the same way to them, and are told apart by their own name.
        let (name, way) = sites::name_and_way(document, group);
        let (name_at, more_at) = if way.is_empty() { (32., 55.) } else { (27., 63.) };
        let name = Text::new(x + 16., y + name_at, 17., name).font(Font::SansSemi);
        items.push(Item::Text(name.fit(card.width - 30.)));
        if !way.is_empty() {
            let way = Text::new(x + 16., y + 43., 10.5, way).colour(MUTED);
            items.push(Item::Text(way.fit(card.width - 30.)));
        }
        let devices = names::plural(group.devices.len(), "device");
        let far = split.neighbours(i).len();
        let far = if far == 0 { "no links to others".to_owned() } else { format!("links to {far}") };
        items.push(Item::Text(
            Text::new(x + 16., y + more_at, 13., format!("{devices}, {far}")).colour(MUTED),
        ));
        if let Some(number) = page_of(i) {
            let text = Text::new(x + 16., y + 86., 13.5, format!("Page {number}")).font(Font::MonoSemi);
            items.push(Item::Text(text.colour(SPARK)));
        }
    }
    let view = Rect {
        x: overview.bounds.x - 8.,
        y: overview.bounds.y - 8.,
        width: overview.bounds.width + 16.,
        height: overview.bounds.height + 16.,
    };
    let drawing = Drawing { view, items, ..Drawing::default() };
    let (ratio, _) = place(page, &drawing, view, room, LARGEST);
    let y = body.y + body.height - 4.;
    page.push(Item::rect(body.x, y - 7., 14., 9., 2., Paint::fill(WHITE).edge(crate::colour::EDGE, 1.)));
    page.text(
        Text::new(body.x + 19., y, 7.5, "Everything at one place, with the page that has its drawing")
            .colour(MUTED),
    );
    let line = [Point { x: body.x + 250., y: y - 2.5 }, Point { x: body.x + 270., y: y - 2.5 }];
    page.push(Item::line(&line, Paint::line([0x6b, 0x6b, 0x6b], 1.3)));
    page.text(Text::new(body.x + 275., y, 7.5, "Links between two places, and how many").colour(MUTED));
    ratio * 12.
}

/// Lists the declared rules, each with what breaks it.
fn rules_pages(report: &[rules::Entry], page: Page, head: &Head) -> Vec<Drawing> {
    if report.is_empty() {
        return Vec::new();
    }
    let mut flow = Flow::new(page, "Declared rules", head);
    let verdict = format!("{}, checked against the whole design.", rules::verdict(report));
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

/// One page of a printed diagram, before it is printed.
#[derive(Clone, Debug, PartialEq)]
pub struct PageInfo {
    pub title: String,
    /// The size that names print at, in points. `None` for pages that are only a list,
    /// which is always large enough.
    pub points: Option<f64>,
}

impl PageInfo {
    /// Whether the names on it are too small to read on paper.
    pub fn is_too_small(&self) -> bool {
        self.points.is_some_and(|p| p < LEAST)
    }
}

/// Every page of the diagram, what is on each, and things to tell the person.
pub(crate) struct Built {
    pub pages: Vec<Drawing>,
    pub infos: Vec<PageInfo>,
    pub notes: Vec<String>,
}

/// With every layer that a saved view shows, as each view has a page of its own.
fn as_viewed(document: &Document) -> Document {
    let mut document = document.clone();
    let hidden = |id: &Id| document.views.iter().all(|v| v.hidden_layers.contains(id));
    let show: Vec<Id> = document.layers.ids().filter(|id| !hidden(id)).cloned().collect();
    for id in show {
        document.layers.update(id.as_str(), |l| l.visible = true);
    }
    document
}

pub(crate) fn build(design: &Document, options: &DiagramOptions, print: &PdfOptions) -> Built {
    let by_view = print.pages == Pages::Views && !design.views.is_empty();
    let shown = by_view.then(|| as_viewed(design));
    let taken = Taken::new(shown.as_ref().unwrap_or(design), options);
    // Areas, and links from one to another, are told of only as far as they are drawn.
    let seen = layers::without(&taken.document);
    let (document, options) = (seen.as_ref(), taken.options.as_ref());
    let whole = taken.scene();
    let mut notes = whole.notes;
    let head = Head::of(document);
    let body = print.page.body();
    let view = whole.drawing.view;
    let devices: Vec<&Device> =
        whole.spots.iter().filter_map(|(id, _)| document.devices.get(id.as_str())).collect();
    let sites = |level: Level| {
        let drawn: HashSet<&Id> = devices.iter().map(|d| &d.id).collect();
        sites::split_where(document, level, |d| drawn.contains(&d.id))
    };
    let areas = |cut: Cut| {
        let vlans = taken.vlans();
        plan_areas(document, &devices, &options.scope, &cut, vlans.as_ref()).map(|areas| (cut, areas))
    };
    let split = match print.pages {
        // Places say more than zones, once most devices have one.
        Pages::Auto => {
            let split = sites(Level::Site);
            let placed: usize = split.groups.iter().filter(|g| g.has_place()).map(|g| g.devices.len()).sum();
            let by_site = split.places() > 1 && placed * 2 > devices.len();
            if by_site { areas(Cut::Sites(split)) } else { areas(Cut::Zones) }
        }
        Pages::Areas => areas(Cut::Zones).or_else(|| {
            let split = sites(Level::Site);
            (split.places() > 1).then(|| areas(Cut::Sites(split))).flatten()
        }),
        Pages::Sites(level) => areas(Cut::Sites(sites(level))),
        Pages::Views if by_view => areas(Cut::Views),
        _ => None,
    };
    let (width, height) = print.page.size();
    let margin = 24.;
    // A page with nothing but the drawing has the logo under it. A blueprint has a place
    // for it in its own title block.
    let blueprint = options.projection == nexmap_model::Projection::Blueprint;
    let mark = head.mark.as_ref().filter(|_| !blueprint);
    let name = Some(head.organisation.as_str()).filter(|name| !name.is_empty() && !blueprint);
    let strip = match (mark, name) {
        (Some(_), _) => FOOT + 8.,
        (None, Some(_)) => LINE + 8.,
        (None, None) => 0.,
    };
    let full =
        Rect { x: margin, y: margin, width: width - 2. * margin, height: height - 2. * margin - strip };
    let printed = NAME_SIZE * (full.width / view.width).min(full.height / view.height).min(LARGEST);
    let way = match print.pages {
        Pages::Auto if printed >= LEAST => Pages::One,
        Pages::Auto if split.is_some() => Pages::Areas,
        Pages::Auto => Pages::Sheets,
        Pages::Areas | Pages::Sites(_) | Pages::Views if split.is_none() => {
            let what = match print.pages {
                Pages::Sites(level) => format!(
                    "No device says which {} it is in, so the pages are sheets of one drawing. Say so under Places, or for each device in the inspector.",
                    level.one()
                ),
                Pages::Views => {
                    "There is no saved view, so the pages are sheets of one drawing. Keep one under Views first.".into()
                }
                _ => "A page for each zone needs two zones with a name, or devices in two sites, so the pages are sheets of one drawing.".into(),
            };
            notes.push(what);
            Pages::Sheets
        }
        Pages::Sites(_) | Pages::Views => Pages::Areas,
        way => way,
    };
    let mut pages: Vec<Drawing> = Vec::new();
    let mut infos: Vec<PageInfo> = Vec::new();
    let titled = |title: &str| {
        let mut page = sheet::blank(print.page);
        sheet::heading(&mut page, title, &head);
        page
    };
    let info = |title: &str, points: Option<f64>| PageInfo { title: title.to_owned(), points };
    match (way, split) {
        (Pages::Areas, Some((cut, areas))) => {
            // A list may take a third of its page; the rest follows on pages of its own.
            let under = ((body.height / 3. - ROW * 1.5) / ROW) as usize;
            let per_page = (((body.height - ROW * 2.) / ROW) as usize).max(1);
            // Without the margin a drawing has by itself, as the page has one.
            let crop = |view: Rect| Rect {
                x: view.x + 24.,
                y: view.y + 24.,
                width: (view.width - 48.).max(1.),
                height: (view.height - 48.).max(1.),
            };
            let mut parts = progress::stage(areas.len() + 1);
            let scenes: Vec<(diagram::Scene, usize)> = areas
                .iter()
                .map(|area| {
                    parts.next();
                    let part = DiagramOptions { scope: Scope::Only(area.ids.clone()), ..options.clone() };
                    let scene = diagram::scene(document, &part, &taken.found);
                    let view = crop(scene.drawing.view);
                    let size = |rows: usize| {
                        let list = if rows > 0 { ROW * (rows as f64 + 1.5) } else { 0. };
                        let high = body.height - list - ROW - 4.;
                        NAME_SIZE * (body.width / view.width).min(high / view.height).min(LARGEST)
                    };
                    // Where the list would leave too little for names to be read, it
                    // gets a page of its own.
                    let here = area.crossings.len().min(under);
                    let here = if size(here) < LEAST && size(0) > size(here) * 1.1 { 0 } else { here };
                    (scene, here)
                })
                .collect();
            let mut next = 2;
            let page_of: Vec<(String, usize)> = areas
                .iter()
                .zip(&scenes)
                .map(|(a, (_, here))| {
                    let own = next;
                    next += 1 + (a.crossings.len() - here).div_ceil(per_page);
                    (a.name.clone(), own)
                })
                .collect();
            parts.next();
            let mut overview = titled("Overview");
            let points = match &cut {
                Cut::Sites(split) => {
                    // The areas are those of the split, in its order.
                    let number = |group: usize| page_of.get(group).map(|(_, n)| *n);
                    site_map(document, &mut overview, split, &sites::overview(document, split), &number, body)
                }
                _ => {
                    place(&mut overview, &whole.drawing, view, body, LARGEST);
                    // It shows what is where. What it says is on the pages after it.
                    LEAST
                }
            };
            pages.push(overview);
            infos.push(info("Overview", Some(points)));
            for ((area, (_, own)), (scene, here)) in areas.iter().zip(&page_of).zip(&scenes) {
                progress::check();
                let here = *here;
                let mut page = titled(&area.name);
                let list = if here > 0 { ROW * (here as f64 + 1.5) } else { 0. };
                let room = Rect { height: body.height - list - ROW - 4., ..body };
                let crop = crop(scene.drawing.view);
                let (ratio, at) = place(&mut page, &scene.drawing, crop, room, LARGEST);
                marks(&mut page, &area.crossings, &scene.spots, |p| Point {
                    x: at.x + (p.x - crop.x) * ratio,
                    y: at.y + (p.y - crop.y) * ratio,
                });
                let inside = |id: &Id| area.ids.contains(id);
                let dashed = document.links.iter().any(|l| {
                    (l.inferred == Some(true) || l.style == Some(nexmap_model::LineStyle::Dashed))
                        && inside(&l.source_id)
                        && inside(&l.target_id)
                });
                let count = names::plural(scene.spots.len(), "device");
                let list = match (here, area.crossings.len()) {
                    (_, 0) => None,
                    (0, _) => Some("on the next page"),
                    _ => Some("below"),
                };
                key_line(&mut page, body.y + room.height + ROW, body, list, dashed, &count);
                let (first, rest) = area.crossings.split_at(here);
                if here > 0 {
                    crossings(&mut page, first, 1, body.y + room.height + ROW * 2. + 4., body, &page_of);
                }
                pages.push(page);
                infos.push(info(&area.name, Some(ratio * NAME_SIZE)));
                for (k, rows) in rest.chunks(per_page).enumerate() {
                    let title = format!("{}, continued from page {own}", area.name);
                    let mut page = titled(&title);
                    crossings(&mut page, rows, here + k * per_page + 1, body.y + ROW, body, &page_of);
                    pages.push(page);
                    infos.push(info(&title, None));
                }
            }
        }
        (Pages::Sheets, _) => {
            let spots: Vec<Point> = whole.spots.iter().map(|s| s.1.center()).collect();
            let (sheets, ratio) = plan_sheets(view, body, &spots);
            let points = ratio * NAME_SIZE;
            if sheets.len() < 2 {
                let mut page = titled("Diagram");
                place(&mut page, &whole.drawing, view, body, LARGEST);
                pages.push(page);
                infos.push(info("Diagram", Some(points)));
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
                infos.push(info("Which sheet is where", None));
                for s in &sheets {
                    let title = format!("Sheet {}", s.name);
                    let mut page = titled(&title);
                    place(&mut page, &whole.drawing, s.area, body, f64::INFINITY);
                    pages.push(page);
                    infos.push(info(&title, Some(points)));
                }
            }
        }
        _ => {
            let mut page = sheet::blank(print.page);
            let ratio = if blueprint && document.has_logo() {
                let sheet = diagram::draw(document, options);
                place(&mut page, &sheet, sheet.view, full, LARGEST).0
            } else {
                place(&mut page, &whole.drawing, view, full, LARGEST).0
            };
            if let Some(mark) = mark {
                let foot = full.y + full.height + 8.;
                let room =
                    Rect { x: full.x + full.width - 5. * FOOT, y: foot, width: 5. * FOOT, height: FOOT };
                page.items.extend(mark.draw(room, crate::draw::Anchor::End));
            }
            if let Some(name) = name {
                let left = mark.map_or(0., |mark| mark.fit(5. * FOOT, FOOT).0 + 20.);
                let text = Text::new(full.x, height - margin - 3., 7.5, name).font(Font::Mono).colour(MUTED);
                page.text(text.fit(full.width - left));
            }
            pages.push(page);
            infos.push(info("Diagram", Some(ratio * NAME_SIZE)));
        }
    }
    notes.extend(small_print(&infos));
    let told = rules::told(&taken.document, options);
    notes.extend(rules::left_out(design, told.len(), options.labels));
    let rules = rules_pages(&told, print.page, &head);
    infos.extend(rules.iter().map(|_| info("Declared rules", None)));
    pages.extend(rules);
    // A drawing with the page to itself carries no number.
    sheet::number(&mut pages, &options.stamp(), &head, usize::from(way == Pages::One));
    pages.iter_mut().for_each(|p| p.title.clone_from(&head.project));
    Built { pages, infos, notes }
}

/// Which pages cannot be read on paper, and what to do about it.
fn small_print(infos: &[PageInfo]) -> Option<String> {
    let small: Vec<&PageInfo> = infos.iter().filter(|p| p.is_too_small()).collect();
    let least = small.iter().filter_map(|p| p.points).reduce(f64::min)?;
    let size = if least < 1. { "under 1".to_owned() } else { format!("about {}", least.floor()) };
    let advice = "which is hard to read. Try larger paper, or split the diagram over pages.";
    if infos.len() == 1 {
        return Some(format!("The smallest names print at {size} pt, {advice}"));
    }
    let named = small.iter().take(3).map(|p| p.title.as_str()).collect::<Vec<_>>().join(", ");
    let more = match small.len() {
        0..=3 => String::new(),
        n => format!(" and {} more", n - 3),
    };
    Some(format!(
        "Names on {} print at {size} pt, which is hard to read: {named}{more}. Try larger paper, or split more finely.",
        names::plural(small.len(), "page")
    ))
}

/// The pages a PDF would have, and one of them as a picture.
pub struct Preview {
    pub pages: Vec<PageInfo>,
    /// Which one is pictured. The last, when there are fewer than was asked for.
    pub at: usize,
    pub png: Vec<u8>,
    pub notes: Vec<String>,
}

/// Works out the pages of a PDF without making it. `scale` is pixels to a point.
pub fn preview(
    document: &Document,
    options: &DiagramOptions,
    print: &PdfOptions,
    at: usize,
    scale: f64,
) -> Result<Preview, crate::ExportError> {
    let built = build(document, options, print);
    let at = at.min(built.pages.len().saturating_sub(1));
    let page = built.pages.get(at).cloned().unwrap_or_else(|| sheet::blank(print.page));
    let (png, _) = crate::raster::png(&page, scale)?;
    Ok(Preview { pages: built.infos, at, png, notes: built.notes })
}

/// The diagram as a PDF, with the declared rules after it.
pub fn pdf(document: &Document, options: &DiagramOptions, print: &PdfOptions) -> Export {
    let mut halves = progress::stage(2);
    halves.next();
    let Built { pages, notes, .. } = build(document, options, print);
    halves.next();
    let title = if options.labels { &document.project.name } else { "Network diagram" };
    Export {
        file_name: names::file_name(if options.labels { &document.project.name } else { "Diagram" }, "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title, true_size: false }),
        notes,
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{CanvasObject, DeviceType, Link, ShapeKind};
    use nexmap_plan::colour::ColourBy;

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
        let areas = plan_areas(&d, &devices, &Scope::Whole, &Cut::Zones, None).unwrap();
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
    fn without_names_a_link_says_its_vlans_by_the_letters_of_the_legend() {
        let mut d = zoned();
        for (i, id) in d.links.ids().cloned().collect::<Vec<Id>>().iter().enumerate() {
            let vlan = ["99,71-72", "71", "somebody typed this"][i % 3];
            d.links.update(id.as_str(), |l| l.vlan = Some(vlan.into()));
        }
        for colour_by in [None, Some(ColourBy::Vlan)] {
            let options = DiagramOptions { labels: false, colour_by, ..Default::default() };
            let taken = Taken::new(&d, &options);
            let vlans = taken.vlans().unwrap();
            let called = |i: usize| vlans.get(&taken.document.links.at(i).unwrap().id).map(String::as_str);
            assert_eq!([called(0), called(1), called(2)], [Some("VLAN A, B, C"), Some("VLAN A"), None]);
            let mut said = Vec::new();
            for page in build(&d, &options, &PdfOptions { pages: Pages::Areas, ..Default::default() }).pages {
                page.each_text(&mut |t| said.push(t.text.clone()));
            }
            assert!(said.iter().any(|t| t.contains("VLAN A")), "{said:?}");
            assert!(!said.iter().any(|t| t.contains("71") || t.contains("typed")), "{said:?}");
        }
        assert!(Taken::new(&d, &DiagramOptions::default()).vlans().is_none());
    }

    #[test]
    fn without_zones_or_sites_the_pages_are_sheets_and_say_so() {
        let mut d = zoned();
        d.objects.retain(|_| false);
        let print = PdfOptions { pages: Pages::Areas, ..Default::default() };
        let notes = build(&d, &DiagramOptions::default(), &print).notes;
        assert!(notes[0].contains("needs two zones"), "{notes:?}");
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
            .pages
            .len()
        };
        assert_eq!(auto(&d), 1);
        d.devices.update("c1", |x| x.x = 6000.);
        assert_eq!(auto(&d), 4);
        d.objects.retain(|_| false);
        assert!(auto(&d) >= 3);
    }

    /// The tidied example of ten sites.
    fn ten_sites() -> Document {
        let plan = sites::Plan { level: Level::Site, zones: true };
        let covers = |d: &Device| Rect { x: d.x - 40., y: d.y - 14., width: d.width + 80., height: 102. };
        sites::arrange(&sites::example::enterprise(), plan, covers, || true).unwrap().document
    }

    fn landscape(pages: Pages) -> PdfOptions {
        PdfOptions { page: Page { landscape: true, ..Default::default() }, pages }
    }

    #[test]
    fn a_page_for_each_site_has_every_device_once_and_says_where_links_go_on() {
        let d = ten_sites();
        let options = DiagramOptions::default();
        let taken = Taken::new(&d, &options);
        let whole = taken.scene();
        let devices: Vec<&Device> =
            whole.spots.iter().filter_map(|(id, _)| d.devices.get(id.as_str())).collect();
        let split = sites::split(&d, Level::Site);
        let areas = plan_areas(&d, &devices, &Scope::Whole, &Cut::Sites(split.clone()), None).unwrap();
        assert_eq!(areas.len(), 11);
        for d in &devices {
            assert_eq!(areas.iter().filter(|a| a.ids.contains(&d.id)).count(), 1, "{}", d.name);
        }
        assert_eq!(areas.last().map(|a| a.name.as_str()), Some(NO_PLACE));
        // Every link between two sites is on both pages, and each says where it goes.
        let between: usize = split.ties.iter().map(|t| t.links.len()).sum();
        assert_eq!(areas.iter().map(|a| a.crossings.len()).sum::<usize>(), between * 2);
        for (i, a) in areas.iter().enumerate() {
            assert!(a.crossings.iter().all(|c| c.area != i && areas[c.area].name != a.name));
        }

        let built = build(&d, &DiagramOptions::default(), &landscape(Pages::Sites(Level::Site)));
        let drawn = built.infos.iter().filter(|p| p.points.is_some());
        let titles: Vec<&str> = drawn.map(|p| p.title.as_str()).collect();
        assert_eq!(titles[..3], ["Overview", "Head office", "Recovery site"]);
        let detail: Vec<_> = built.infos.iter().filter(|p| p.points.is_some()).collect();
        assert_eq!((detail.len(), built.infos.len()), (12, built.pages.len()), "the rest are lists");
        assert!(built.infos.iter().all(|p| !p.is_too_small()), "{:?}", built.infos);
        assert!(built.notes.iter().all(|n| !n.contains("hard to read")));
        // One page for all of it is another matter, and says so.
        let one = build(&d, &DiagramOptions::default(), &landscape(Pages::One));
        assert!(one.infos[0].is_too_small() && one.notes.iter().any(|n| n.contains("hard to read")));
        // Left to itself, it takes the sites too.
        assert_eq!(build(&d, &DiagramOptions::default(), &landscape(Pages::Auto)).infos, built.infos);
    }

    #[test]
    fn a_page_for_each_saved_view_has_every_device_once() {
        let mut d = ten_sites();
        let empty = build(&d, &DiagramOptions::default(), &landscape(Pages::Views));
        assert!(empty.notes[0].contains("no saved view"), "{:?}", empty.notes);
        // One view of everything, and a closer one of the recovery site.
        let layer = nexmap_model::Layer::new("Extra", 1.);
        let extra = layer.id.clone();
        d.layers.insert(nexmap_model::Layer { visible: false, ..layer });
        d.devices.update("b1-cam", |x| x.layer_id = extra.clone());
        let mut view = |name: &str, hidden: Vec<Id>, around: Option<&str>| {
            let mut v = nexmap_model::View::new(name);
            v.hidden_layers = hidden;
            v.camera = around.map(|id| {
                let c = d.devices.get(id).unwrap().bounds().center();
                nexmap_model::Camera { tx: 640. - c.x, ty: 400. - c.y, scale: 1. }
            });
            d.views.insert(v);
        };
        view("All", vec![extra], None);
        view("Close", Vec::new(), Some("rs-core1"));
        view("Extra", Vec::new(), None);
        let built = build(&d, &DiagramOptions::default(), &landscape(Pages::Views));
        let drawn = built.infos.iter().filter(|p| p.points.is_some());
        let titles: Vec<&str> = drawn.map(|p| p.title.as_str()).collect();
        assert_eq!(titles[..4], ["Overview", "All", "Close", "Extra"], "{titles:?}");
        let shown = as_viewed(&d);
        let devices: Vec<&Device> = shown.devices.iter().filter(|d| !d.is_parked()).collect();
        let areas = plan_areas(&shown, &devices, &Scope::Whole, &Cut::Views, None).unwrap();
        assert!(devices.iter().all(|d| areas.iter().filter(|a| a.ids.contains(&d.id)).count() == 1));
        assert!(areas[1].ids.contains("rs-core1") && areas[2].ids.contains("b1-cam"));
    }

    #[test]
    fn without_places_it_says_what_to_do() {
        let d = zoned();
        let built = build(&d, &DiagramOptions::default(), &landscape(Pages::Sites(Level::Building)));
        assert!(built.notes[0].contains("which building it is in"), "{:?}", built.notes);
    }

    #[test]
    fn fifty_pages_can_be_followed_and_stopped() {
        let d = sites::example::many(50, 100);
        let print = landscape(Pages::Sites(Level::Site));
        let start = std::time::Instant::now();
        let shown = preview(&d, &DiagramOptions::default(), &print, 7, 1.5).unwrap();
        println!("preview of {} pages in {:?}", shown.pages.len(), start.elapsed());
        assert_eq!((shown.at, shown.pages.len() >= 51), (7, true));
        let progress = std::sync::Arc::new(progress::Progress::default());
        let watched = progress.clone();
        let watcher = std::thread::spawn(move || {
            let mut seen = Vec::new();
            while watched.share() < 0.2 {
                seen.push((watched.share() * 1000.) as u32);
                std::thread::yield_now();
            }
            watched.stop();
            seen.dedup();
            seen.len()
        });
        let start = std::time::Instant::now();
        assert!(progress::run(&progress, || pdf(&d, &DiagramOptions::default(), &print)).is_none());
        assert!(watcher.join().unwrap() > 5, "it says how far it is");
        println!("stopped after {:?}", start.elapsed());
        let start = std::time::Instant::now();
        let file = pdf(&d, &DiagramOptions::default(), &print);
        println!("{} KB in {:?}", file.bytes.len() / 1024, start.elapsed());
    }

    #[test]
    #[ignore = "writes pictures to the folder in PAGES_TO"]
    fn draw_the_pages() {
        let Some(folder) = std::env::var_os("PAGES_TO") else { return };
        let d = ten_sites();
        for (name, at) in [("overview", 0), ("head-office", 1), ("branch", 4), ("list", 2), ("no-place", 12)]
        {
            let shown =
                preview(&d, &DiagramOptions::default(), &landscape(Pages::Sites(Level::Site)), at, 1.6)
                    .unwrap();
            println!("{name}: {:?}", shown.pages[at]);
            std::fs::write(std::path::Path::new(&folder).join(format!("{name}.png")), shown.png).unwrap();
        }
    }

    /// Every text on the pages, and what the export window says of them.
    fn said(built: &Built) -> String {
        let mut out = String::new();
        for page in &built.pages {
            out.push_str(&page.title);
            page.each_text(&mut |t| out.push_str(&format!("\n{}", t.text)));
        }
        built.infos.iter().for_each(|i| out.push_str(&format!("\n{}", i.title)));
        built.notes.iter().for_each(|n| out.push_str(&format!("\n{n}")));
        out
    }

    #[test]
    fn without_names_no_page_for_a_place_says_one() {
        let mut d = ten_sites();
        d.project.name = "Wren Quarry".into();
        // A zone says what somebody wrote on the drawing, which stays.
        d.objects.retain(|_| false);
        for id in d.devices.ids().cloned().collect::<Vec<Id>>() {
            d.devices.update(id.as_str(), |x| x.name = format!("wren-{}", x.name));
        }
        for id in d.locations.ids().cloned().collect::<Vec<Id>>() {
            d.locations.update(id.as_str(), |l| l.name = format!("Wren {}", l.name));
        }
        for id in d.links.ids().cloned().collect::<Vec<Id>>() {
            d.links.update(id.as_str(), |l| {
                (l.name, l.bandwidth) = (Some("Wren line".into()), Some("wren fast".into()));
                l.vlan = Some("wren 7".into());
            });
        }
        d.views.insert(nexmap_model::View::new("Wren view"));
        d.invariants.push("wren-rule".into());
        let wren = |text: &str| text.to_lowercase().contains("wren");
        let bare = DiagramOptions { labels: false, ..Default::default() };
        for pages in [Pages::Sites(Level::Site), Pages::Sites(Level::Room), Pages::Views, Pages::Areas] {
            assert!(wren(&said(&build(&d, &DiagramOptions::default(), &landscape(pages)))));
            let built = build(&d, &bare, &landscape(pages));
            let said = said(&built);
            let found: Vec<&str> = said.lines().filter(|line| wren(line)).take(5).collect();
            assert!(found.is_empty(), "{pages:?} {found:?}");
            assert!(built.notes.iter().any(|n| n.contains("rules name things")), "{:?}", built.notes);
            if pages == Pages::Sites(Level::Site) {
                assert_eq!(built.infos[1].title, "Site A");
                assert!(said.contains("LINKS TO OTHER PAGES") && said.contains("\nto Firewall 1"), "{said}");
            }
        }
        assert!(!wren(&pdf(&d, &bare, &landscape(Pages::One)).file_name));
    }
}
