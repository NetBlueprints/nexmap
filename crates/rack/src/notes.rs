//! Notes on a rack's drawing: what they say, and where they stand.
//!
//! A file places a note in the drawing units of the first rack designer, where a
//! unit is 30 high and a cabinet 656 wide. They are turned into millimetres here,
//! so a note stays beside the unit it was put beside.

use std::collections::BTreeMap;

use nexmap_model::{
    Align, Anchor, Block, CanvasObject, Document, Id, Mark, ObjectContent, Point, Rack, Rect, Span,
};

use crate::{
    Fleet,
    cabling::COLOURS,
    gear::{home_layer, plural},
    layout::{CABINET_END_MM, UNIT_MM, cabinet_size},
};

/// Millimetres to one drawing unit of the file. Text and boxes keep their shape.
pub const SCALE: f64 = UNIT_MM / 30.;
/// A cabinet's width in the file, and the space above its first unit.
const CABINET: f64 = 656.;
const TOP: f64 = 14.;
/// Where the column of notes beside a cabinet starts, and the width of a new one.
const COLUMN: f64 = 682.;
const WIDTH: f64 = 210.;
const GAP: f64 = 12.;
/// The text size of a new note, in the file's units.
pub const TEXT: f64 = 13.;
/// The widest and tallest a note may be, in the file's units.
const MOST: f64 = 2000.;

/// A note NexMap writes from the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// The project, the rack, where it is, and when.
    TitleBlock,
    /// What each colour of cable is.
    Legend,
}

impl Written {
    pub fn word(self) -> &'static str {
        match self {
            Self::TitleBlock => "title-block",
            Self::Legend => "legend",
        }
    }

    pub fn of(note: &CanvasObject) -> Option<Self> {
        let ObjectContent::Text { role: Some(role), .. } = &note.content else { return None };
        [Self::TitleBlock, Self::Legend].into_iter().find(|w| w.word() == role)
    }
}

/// The notes on a rack, in the order they are drawn.
pub fn on_rack<'a>(document: &'a Document, rack: &'a str) -> impl Iterator<Item = &'a CanvasObject> {
    document.objects.iter().filter(
        move |o| matches!(&o.content, ObjectContent::Text { rack_scope: Some(r), .. } if r.as_str() == rack),
    )
}

/// How many notes each rack has, for racks that have any.
pub fn counts(document: &Document) -> BTreeMap<&Id, usize> {
    let mut out = BTreeMap::new();
    for object in document.objects.iter() {
        if let ObjectContent::Text { rack_scope: Some(rack), .. } = &object.content {
            *out.entry(rack).or_default() += 1;
        }
    }
    out
}

/// A figure from a file that is safe to draw with.
fn tame(value: f64, least: f64, most: f64, or: f64) -> f64 {
    if value.is_finite() { value.clamp(least, most) } else { or }
}

/// A point of the file in millimetres from the cabinet's top left corner.
fn to_mm(rack: &Rack, at: Point) -> Point {
    let (width, _) = cabinet_size(rack);
    let x = tame(at.x, -20_000., 20_000., COLUMN);
    let x = if x < 0. {
        x * SCALE
    } else if x > CABINET {
        width + (x - CABINET) * SCALE
    } else {
        x * width / CABINET
    };
    Point { x, y: CABINET_END_MM + (tame(at.y, -20_000., 20_000., TOP) - TOP) * SCALE }
}

/// The way back, for a note that has been moved.
pub fn to_file(rack: &Rack, at: Point) -> Point {
    let (width, _) = cabinet_size(rack);
    let x = if at.x < 0. {
        at.x / SCALE
    } else if at.x > width {
        CABINET + (at.x - width) / SCALE
    } else {
        at.x * CABINET / width
    };
    Point { x, y: TOP + (at.y - CABINET_END_MM) / SCALE }
}

/// Where a note stands, in millimetres from its cabinet's top left corner.
pub fn place(rack: &Rack, note: &CanvasObject) -> Rect {
    let at = to_mm(rack, Point { x: note.x, y: note.y });
    let side = |v: f64| tame(v, 20., MOST, WIDTH) * SCALE;
    Rect { x: at.x, y: at.y, width: side(note.width), height: side(note.height) }
}

/// The device a note points at, while it is in the note's rack.
pub fn target<'a>(document: &'a Document, note: &CanvasObject) -> Option<&'a Id> {
    let ObjectContent::Text { anchor: Some(Anchor::Device { id }), rack_scope, .. } = &note.content else {
        return None;
    };
    let device = document.devices.get(id.as_str())?;
    (device.ru.is_some() && device.rack_id == *rack_scope).then_some(&device.id)
}

/// The spot a note points at, in millimetres, when it is not a device.
pub fn spot(rack: &Rack, note: &CanvasObject) -> Option<Point> {
    match &note.content {
        ObjectContent::Text { anchor: Some(Anchor::Point { x, y }), .. } => {
            Some(to_mm(rack, Point { x: *x, y: *y }))
        }
        _ => None,
    }
}

fn span(text: impl Into<String>) -> Vec<Span> {
    vec![Span { text: text.into(), marks: Vec::new() }]
}

fn heading(text: impl Into<String>) -> Block {
    Block::Heading { spans: span(text), align: None }
}

fn line(text: impl Into<String>) -> Block {
    Block::Paragraph { spans: span(text), align: None }
}

/// About how tall blocks are at a width, in the file's units. Text is measured by
/// its letters, close enough to give it a box.
pub fn height_of(blocks: &[Block], size: f64, width: f64) -> f64 {
    let room = (width - 20.).max(20.);
    let rows = |text: &str, size: f64| -> f64 {
        let wide = |l: &str| (l.chars().count() as f64 * size * 0.52 / room).ceil().max(1.);
        text.split('\n').map(wide).sum::<f64>() * size * 1.45 + 3.
    };
    let join = |spans: &[Span]| spans.iter().map(|s| s.text.as_str()).collect::<String>();
    let total: f64 = blocks
        .iter()
        .map(|block| match block {
            Block::Heading { spans, .. } => rows(&join(spans), size * 1.25),
            Block::Subheading { spans, .. } | Block::Paragraph { spans, .. } => rows(&join(spans), size),
            Block::Bullets { items, .. } | Block::Numbers { items, .. } => {
                items.iter().map(|i| rows(&format!("•  {}", join(i)), size)).sum()
            }
            Block::Code { text } => rows(text, size),
        })
        .sum();
    (total + 20.).min(MOST)
}

/// What a written note says now.
pub fn write(document: &Document, rack: &str, what: Written) -> Vec<Block> {
    let Some(rack) = document.racks.get(rack) else { return Vec::new() };
    let fleet = Fleet::new(document);
    let gear = fleet.gear_in(rack.id.as_str());
    match what {
        Written::TitleBlock => {
            let project = document.project.name.trim();
            let mut blocks = vec![
                heading(if project.is_empty() { "Untitled" } else { project }),
                Block::Subheading { spans: span(rack.name.clone()), align: None },
            ];
            let place = location(document, rack);
            if !place.is_empty() {
                blocks.push(line(format!("Location: {place}")));
            }
            let date: String = document.project.updated_at.chars().take(10).collect();
            if !date.is_empty() {
                blocks.push(line(format!("Date: {date}")));
            }
            blocks.push(line(format!("Height: {}U", rack.ru_height)));
            blocks.push(line(format!("Devices: {}", gear.len())));
            blocks
        }
        Written::Legend => {
            let mounted: std::collections::HashSet<&Id> = gear.iter().map(|d| &d.id).collect();
            let mut colours: BTreeMap<String, usize> = BTreeMap::new();
            for cable in document.rack_cables.iter() {
                if mounted.contains(&cable.a_end.device_id) || mounted.contains(&cable.b_end.device_id) {
                    *colours.entry(cable.color.trim().to_lowercase()).or_default() += 1;
                }
            }
            let mut blocks = vec![heading("Cables")];
            if colours.is_empty() {
                blocks.push(line("This rack has no cables."));
                return blocks;
            }
            let mut colours: Vec<(String, usize)> = colours.into_iter().collect();
            colours.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let items = colours
                .into_iter()
                .map(|(hex, count)| {
                    // The colour leads its line, so that it can be drawn as a swatch.
                    vec![
                        Span { text: format!("{hex} "), marks: vec![Mark::Code] },
                        Span {
                            text: format!("{}, {}", colour_name(&hex), plural(count, "cable")),
                            marks: vec![],
                        },
                    ]
                })
                .collect();
            blocks.push(Block::Bullets { items, align: None });
            blocks
        }
    }
}

/// "Blue": the name on offer for a colour, or the nearest plain word for it.
pub fn colour_name(hex: &str) -> &'static str {
    let hex = hex.trim();
    if let Some((_, name)) = COLOURS.iter().find(|(value, _)| value.eq_ignore_ascii_case(hex)) {
        return name;
    }
    let digits = hex.strip_prefix('#').filter(|d| d.len() == 6);
    let Some(value) = digits.and_then(|d| u32::from_str_radix(d, 16).ok()) else { return "Other" };
    let [r, g, b] = [16, 8, 0].map(|shift| f64::from(value >> shift & 255) / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let spread = max - min;
    if spread < 0.12 {
        return match max {
            m if m < 0.2 => "Black",
            m if m > 0.88 => "White",
            _ => "Grey",
        };
    }
    let turn = if max == r {
        ((g - b) / spread).rem_euclid(6.)
    } else if max == g {
        (b - r) / spread + 2.
    } else {
        (r - g) / spread + 4.
    };
    match turn * 60. {
        h if !(15. ..345.).contains(&h) => "Red",
        h if h < 42. => "Orange",
        h if h < 70. => "Yellow",
        h if h < 165. => "Green",
        h if h < 200. => "Cyan",
        h if h < 250. => "Blue",
        h if h < 310. => "Purple",
        _ => "Pink",
    }
}

/// A legend's lines as a colour and its words, when a note is a legend whose
/// lines still start with their colour.
pub fn swatches(note: &CanvasObject) -> Option<(String, Vec<(String, String)>)> {
    let ObjectContent::Text { blocks, .. } = &note.content else { return None };
    if Written::of(note) != Some(Written::Legend) {
        return None;
    }
    let join = |spans: &[Span]| spans.iter().map(|s| s.text.as_str()).collect::<String>();
    let [Block::Heading { spans, .. }, Block::Bullets { items, .. }] = blocks.as_slice() else { return None };
    let lines = items.iter().map(|item| {
        let (colour, words) = item.split_first()?;
        let colour = colour.text.trim();
        colour.starts_with('#').then(|| (colour.to_owned(), join(words)))
    });
    Some((join(spans), lines.collect::<Option<Vec<_>>>()?))
}

fn location(document: &Document, rack: &Rack) -> String {
    let mut names = Vec::new();
    let mut next = rack.location_id.as_ref();
    // A damaged file may go round in a circle.
    while let Some(place) =
        next.and_then(|id| document.locations.get(id.as_str())).filter(|_| names.len() < 12)
    {
        names.push(place.name.as_str());
        next = place.parent_id.as_ref();
    }
    if names.is_empty() {
        return rack.site.clone().unwrap_or_default();
    }
    names.reverse();
    names.join(" / ")
}

fn insert(
    document: &mut Document,
    rack: &str,
    anchor: Option<Anchor>,
    role: Option<Written>,
    blocks: Vec<Block>,
) -> Option<Id> {
    let own = document.racks.get(rack)?;
    let height = height_of(&blocks, TEXT, WIDTH);
    let (tallest, taken): (f64, Vec<Rect>) = (
        TOP + f64::from(crate::placement::height_of(own)) * 30.,
        on_rack(document, rack).map(CanvasObject::bounds).collect(),
    );
    // Beside what it points at, or at the top, then down past the notes already there.
    let wanted = match &anchor {
        Some(Anchor::Device { id }) => document.devices.get(id.as_str()).map_or(TOP, |d| {
            let slot = crate::placement::Slot::of(d);
            TOP + crate::layout::unit_top(own, slot.top()).max(0.) / SCALE - CABINET_END_MM / SCALE
        }),
        _ => TOP,
    };
    let clear = |y: f64| {
        let new = Rect { x: COLUMN, y: y - GAP / 2., width: WIDTH, height: height + GAP };
        !taken.iter().any(|r| r.intersects(&new))
    };
    let below = taken.iter().map(|r| r.y + r.height + GAP).filter(|y| y.is_finite());
    let above = taken.iter().map(|r| r.y - height - GAP).filter(|y| y.is_finite() && *y >= TOP);
    let mut y = std::iter::once(wanted)
        .chain(below)
        .chain(above)
        .filter(|y| clear(*y))
        .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
        .unwrap_or(wanted);
    // Level with the foot of the rack rather than hanging below it.
    if anchor.is_some() && y + height > tallest && clear(tallest - height) && tallest - height >= TOP {
        y = tallest - height;
    }
    let layer = home_layer(document);
    let mut note = CanvasObject::text(COLUMN, y, "", layer);
    (note.width, note.height) = (WIDTH, height);
    note.content = ObjectContent::Text {
        blocks,
        font_size: Some(TEXT),
        color: None,
        anchor,
        leader: None,
        rack_scope: Some(Id::from(rack)),
        role: role.map(|r| r.word().to_owned()),
    };
    let id = note.id.clone();
    document.objects.insert(note);
    Some(id)
}

/// Adds a note beside a rack, pointing at a device if one is given. `None` when
/// the rack is gone.
pub fn add(document: &mut Document, rack: &str, device: Option<&Id>, title: &str, body: &str) -> Option<Id> {
    let mut blocks = Vec::new();
    if !title.is_empty() {
        blocks.push(heading(title));
    }
    for text in body.lines() {
        // A line that starts with a dash is a bullet, here and where it is typed.
        match (text.strip_prefix("- "), blocks.last_mut()) {
            (Some(item), Some(Block::Bullets { items, .. })) => items.push(span(item)),
            (Some(item), _) => blocks.push(Block::Bullets { items: vec![span(item)], align: None }),
            (None, _) => blocks.push(line(text)),
        }
    }
    if blocks.is_empty() {
        blocks.push(line(""));
    }
    insert(document, rack, device.map(|id| Anchor::Device { id: id.clone() }), None, blocks)
}

/// Adds a title block or legend, or brings the one that is there up to date.
pub fn add_written(document: &mut Document, rack: &str, what: Written) -> Option<Id> {
    let there = on_rack(document, rack).find(|n| Written::of(n) == Some(what)).map(|n| n.id.clone());
    let blocks = write(document, rack, what);
    match there {
        Some(id) => {
            set_blocks(document, &id, blocks);
            Some(id)
        }
        None => insert(document, rack, None, Some(what), blocks),
    }
}

/// Changes what a note says, and makes its box fit.
pub fn set_blocks(document: &mut Document, note: &Id, blocks: Vec<Block>) {
    document.objects.update(note.as_str(), |o| {
        if let ObjectContent::Text { blocks: old, font_size, .. } = &mut o.content {
            o.height = height_of(&blocks, tame(font_size.unwrap_or(14.), 4., 96., 14.), o.width);
            *old = blocks;
        }
    });
}

/// Brings every written note on a rack up to date. Returns how many changed.
pub fn refresh(document: &mut Document, rack: &str) -> usize {
    let stale: Vec<(Id, Written)> = on_rack(document, rack)
        .filter_map(|n| Some((n, Written::of(n)?)))
        .filter(|(n, what)| !is_current(document, rack, n, *what))
        .map(|(n, what)| (n.id.clone(), what))
        .collect();
    for (id, what) in &stale {
        let blocks = write(document, rack, *what);
        set_blocks(document, id, blocks);
    }
    stale.len()
}

/// Whether a written note says what it would say now. Its date does not count:
/// that changes with every save.
pub fn is_current(document: &Document, rack: &str, note: &CanvasObject, what: Written) -> bool {
    let ObjectContent::Text { blocks, .. } = &note.content else { return true };
    let undated = |blocks: &[Block]| -> Vec<Block> {
        let dated = |b: &Block| {
            matches!(b, Block::Paragraph { spans, .. }
                if spans.first().is_some_and(|s| s.text.starts_with("Date: ")))
        };
        blocks.iter().filter(|b| !dated(b)).cloned().collect()
    };
    undated(blocks) == undated(&write(document, rack, what))
}

/// Whether a block is set out in a way that plain lines of text cannot hold.
pub fn is_formatted(note: &CanvasObject) -> bool {
    let ObjectContent::Text { blocks, .. } = &note.content else { return false };
    let marked = |spans: &[Span]| spans.iter().any(|s| !s.marks.is_empty());
    let placed = |align: &Option<Align>| align.as_ref().is_some_and(|a| *a != Align::Left);
    blocks.iter().any(|b| match b {
        Block::Heading { spans, align } | Block::Paragraph { spans, align } => marked(spans) || placed(align),
        Block::Subheading { .. } | Block::Numbers { .. } | Block::Code { .. } => true,
        Block::Bullets { items, align } => items.iter().any(|i| marked(i)) || placed(align),
    })
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType::*;

    use super::*;
    use crate::testing::*;

    fn site() -> Document {
        let gear = [with_ports(racked("sw", Switch, 10, 1), 3), with_ports(racked("srv", Server, 2, 1), 2)];
        let mut doc = document([rack("r1", 12)], gear, [cable("1", ("sw", "sw-0"), ("srv", "srv-0"))]);
        doc.rack_cables.update("1", |c| c.color = "#2563EB".into());
        doc.project.updated_at = "2026-03-14T09:00:00Z".into();
        doc
    }
    fn text(doc: &Document, id: &Id) -> Vec<String> {
        let ObjectContent::Text { blocks, .. } = &doc.objects.get(id.as_str()).unwrap().content else {
            panic!()
        };
        let join = |s: &[Span]| s.iter().map(|s| s.text.as_str()).collect::<String>();
        blocks
            .iter()
            .flat_map(|b| match b {
                Block::Heading { spans, .. }
                | Block::Subheading { spans, .. }
                | Block::Paragraph { spans, .. } => {
                    vec![join(spans)]
                }
                Block::Bullets { items, .. } => items.iter().map(|i| join(i)).collect(),
                _ => vec![],
            })
            .collect()
    }

    #[test]
    fn a_place_in_a_file_survives_the_trip_to_millimetres_and_back() {
        let r = rack("r", 42);
        for (x, y) in [(-200., 0.), (0., 14.), (300., 700.), (656., 20.), (682., 14.), (1400., 2000.)] {
            let back = to_file(&r, to_mm(&r, Point { x, y }));
            assert!((back.x - x).abs() < 1e-6 && (back.y - y).abs() < 1e-6, "{x} {y}");
        }
        // The top of the first unit in the file is the top of the first unit here.
        assert_eq!(to_mm(&r, Point { x: 0., y: TOP }).y, crate::layout::unit_top(&r, 42));
        let mut odd = CanvasObject::text(f64::NAN, f64::INFINITY, "", "l".into());
        (odd.width, odd.height) = (f64::NAN, -5.);
        let at = place(&r, &odd);
        assert!(at.x.is_finite() && at.y.is_finite() && at.width > 0. && at.height > 0.);
    }

    #[test]
    fn a_new_note_stands_beside_its_device_and_clear_of_the_others() {
        let mut doc = site();
        let first = add(&mut doc, "r1", Some(&"sw".into()), "Core switch", "Moves on Friday").unwrap();
        let second = add(&mut doc, "r1", Some(&"sw".into()), "And another", "").unwrap();
        let at = |doc: &Document, id: &Id| doc.objects.get(id.as_str()).unwrap().bounds();
        assert!(!at(&doc, &first).intersects(&at(&doc, &second)));
        let r = doc.racks.get("r1").unwrap();
        let drawn = place(r, doc.objects.get(first.as_str()).unwrap());
        assert!((drawn.y - crate::layout::unit_top(r, 10)).abs() < 0.1);
        assert_eq!(target(&doc, doc.objects.get(first.as_str()).unwrap()), Some(&"sw".into()));
        doc.devices.update("sw", |d| d.rack_id = None);
        assert_eq!(target(&doc, doc.objects.get(first.as_str()).unwrap()), None);
        assert_eq!(add(&mut doc, "gone", None, "x", ""), None);
        assert_eq!(counts(&doc).get(&Id::from("r1")), Some(&2));
    }

    #[test]
    fn any_colour_has_a_plain_name() {
        let names =
            ["#2563EB", "#06b6d4", "#6b7280", "#111111", "#ffffff", "#f59e0b", "#ff69b4", "red", "#é"];
        let named = names.map(colour_name);
        assert_eq!(named, ["Blue", "Cyan", "Grey", "Black", "White", "Orange", "Pink", "Other", "Other"]);
    }

    #[test]
    fn a_title_block_and_legend_are_written_once_and_kept_up_to_date() {
        let mut doc = site();
        let title = add_written(&mut doc, "r1", Written::TitleBlock).unwrap();
        let legend = add_written(&mut doc, "r1", Written::Legend).unwrap();
        assert_eq!(text(&doc, &title), ["test", "r1", "Date: 2026-03-14", "Height: 12U", "Devices: 2"]);
        assert_eq!(text(&doc, &legend), ["Cables", "#2563eb Blue, 1 cable"]);
        let (name, lines) = swatches(doc.objects.get(legend.as_str()).unwrap()).unwrap();
        assert_eq!((name.as_str(), lines), ("Cables", vec![("#2563eb".into(), "Blue, 1 cable".into())]));

        doc.project.updated_at = "2027-01-01".into();
        assert_eq!(refresh(&mut doc, "r1"), 0, "a new date alone is no reason to change it");
        doc.rack_cables.remove("1");
        assert_eq!(refresh(&mut doc, "r1"), 1);
        assert_eq!(text(&doc, &legend), ["Cables", "This rack has no cables."]);
        assert_eq!(add_written(&mut doc, "r1", Written::Legend), Some(legend));
        assert_eq!(on_rack(&doc, "r1").count(), 2);
    }
}
