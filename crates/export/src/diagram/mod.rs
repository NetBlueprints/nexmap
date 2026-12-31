//! The network diagram as a drawing: flat, isometric or as a blueprint sheet.

mod legend;
mod links;
pub(crate) mod notes;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
};

use nexmap_art::{Detail, Device as Kind, Line, Look as Art, Material, Rgb, Theme, VIEW, model};
use nexmap_engine::{analyze_health, health::HealthReport, topology::is_parked};
use nexmap_model::{Device, Document, Id, Link, Point, Projection, Rect, ShapeKind};
use nexmap_plan::colour::{ColourBy, ColourView, DARK_COLOURS, LIGHT_COLOURS, LinePattern, Tag, colour_view};

use crate::{
    Export, ExportError, bare,
    colour::{self, lightness, mix},
    draw::{Affine, Anchor, Drawing, Item, Paint, Seg, Text},
    fonts::{self, Font},
    logo, names, raster,
    sheet::Stamp,
    svg::{self, Fonts},
};

/// Which part of a design to draw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Whole,
    /// These devices and objects, and the links between those devices.
    Only(HashSet<Id>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiagramOptions {
    pub scope: Scope,
    /// Names, ports, speeds and VLANs. Without them nothing in the file says a name.
    pub labels: bool,
    /// The address of each device under its name. Without names there are none.
    pub addresses: bool,
    /// Mark groups in colour, with a legend.
    pub colour_by: Option<ColourBy>,
    /// Mark single points of failure, links without a backup and links that disagree.
    pub risks: bool,
    /// `None` is transparent. A blueprint is always on its own paper.
    pub ground: Option<Rgb>,
    pub projection: Projection,
    /// `YYYY-MM-DD`, for the title block.
    pub date: String,
    /// Who drew it, for the title block. Empty when nobody is to be named.
    pub author: String,
}

impl DiagramOptions {
    pub(crate) fn stamp(&self) -> Stamp {
        Stamp { date: self.date.clone(), author: self.author.clone() }
    }
}

impl Default for DiagramOptions {
    fn default() -> Self {
        Self {
            scope: Scope::Whole,
            labels: true,
            addresses: false,
            colour_by: None,
            risks: false,
            ground: Some(colour::WHITE),
            projection: Projection::Flat,
            date: names::today(),
            author: String::new(),
        }
    }
}

/// Space between the drawing and the edge of the picture.
const PADDING: f64 = 40.;
/// Size of a device's name.
pub(crate) const NAME_SIZE: f64 = 11.5;
const LONGEST_NAME: usize = 28;
/// Size of an address under a name, against it as on the screen.
const ADDRESS_SIZE: f64 = NAME_SIZE * 0.84;
/// Any IPv6 address fits.
const LONGEST_ADDRESS: usize = 40;

/// The colours of one drawing.
pub(crate) struct Look {
    /// What is behind the drawing, when that is known.
    pub paper: Option<Rgb>,
    /// Behind labels and models.
    pub card: Rgb,
    pub ink: Rgb,
    pub muted: Rgb,
    pub edge: Rgb,
    pub cable: Rgb,
    pub warning: Rgb,
    pub bad: Rgb,
    pub spark: Rgb,
    pub hues: [Rgb; 6],
    pub theme: Theme,
    pub blueprint: bool,
}

const SHEET: Rgb = [0x12, 0x3e, 0x6b];
const SHEET_INK: Rgb = [0xe6, 0xf0, 0xfb];
const SHEET_DIM: Rgb = [0x9f, 0xbb, 0xd8];

impl Look {
    fn new(options: &DiagramOptions) -> Self {
        let hues = |list: [&str; 6]| list.map(|c| colour::or(Some(c), colour::INK));
        let blueprint = options.projection == Projection::Blueprint;
        if blueprint {
            return Self {
                paper: Some(SHEET),
                card: SHEET,
                ink: SHEET_INK,
                muted: SHEET_DIM,
                edge: mix(SHEET, SHEET_DIM, 0.6),
                cable: [0xb9, 0xcf, 0xe6],
                warning: [0xfb, 0xbf, 0x24],
                bad: [0xff, 0x8f, 0xa3],
                spark: SHEET_INK,
                hues: hues(DARK_COLOURS).map(|c| mix(c, colour::WHITE, 0.25)),
                theme: Theme::Dark,
                blueprint,
            };
        }
        if options.ground.is_some_and(|g| lightness(g) < 0.5) {
            let ground = options.ground.unwrap_or_default();
            return Self {
                paper: options.ground,
                card: mix(ground, colour::WHITE, 0.04),
                ink: [0xf4, 0xf4, 0xf4],
                muted: [0xa1, 0xa1, 0xa1],
                edge: mix(ground, colour::WHITE, 0.22),
                cable: [0x9a, 0x9a, 0x9a],
                warning: [0xfb, 0xbf, 0x24],
                bad: [0xfb, 0x71, 0x85],
                spark: [0x4d, 0x8d, 0xff],
                hues: hues(DARK_COLOURS),
                theme: Theme::Dark,
                blueprint,
            };
        }
        Self {
            paper: options.ground,
            card: colour::WHITE,
            ink: colour::INK,
            muted: colour::MUTED,
            edge: colour::EDGE,
            cable: [0x6b, 0x6b, 0x6b],
            warning: colour::WARNING,
            bad: colour::BAD,
            spark: colour::SPARK,
            hues: hues(LIGHT_COLOURS),
            theme: Theme::Light,
            blueprint,
        }
    }

    pub fn hue(&self, style: nexmap_plan::colour::GroupStyle) -> Rgb {
        // One that would vanish on the page is moved away from it.
        let ground = self.paper.unwrap_or(colour::WHITE);
        style.own.map_or(self.hues[style.hue % self.hues.len()], |own| colour::seen(own, ground))
    }
}

pub(crate) fn dash(line: LinePattern) -> &'static [f64] {
    match line {
        LinePattern::Solid => &[],
        LinePattern::Dashed => &[6., 4.],
        LinePattern::Dotted => &[2., 3.],
    }
}

/// How flat coordinates become places on the page.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Floor {
    Flat,
    Iso,
}

impl Floor {
    fn matrix(self) -> Affine {
        match self {
            Self::Flat => Affine::NONE,
            Self::Iso => Affine([1., 0.5, -1., 0.5, 0., 0.]),
        }
    }

    pub fn at(self, p: Point) -> Point {
        self.matrix().apply(p)
    }
}

/// A device and where it is on the page.
pub(crate) struct Placed<'a> {
    pub device: &'a Device,
    pub art: Art,
    /// The top left corner and width of the square its model is drawn in.
    corner: Point,
    side: f64,
    /// The box around what is actually drawn.
    pub bounds: Rect,
    /// The box around its name and address, when names are drawn.
    pub name: Option<Rect>,
    name_text: String,
    /// Empty when it is not drawn, or there is none.
    address: String,
    pub tag: Option<Rc<Tag>>,
    pub single_point: bool,
}

/// Where a model is within its square, as shares of its side: the box around it,
/// and the middle of the ground under it.
fn extent(art: Art) -> (Rect, Point) {
    let model = model(art, Detail::Low);
    let view = f64::from(VIEW);
    let point =
        |p: &[f32; 2]| Rect { x: f64::from(p[0]) / view, y: f64::from(p[1]) / view, width: 0., height: 0. };
    let whole = Rect { x: 0.1, y: 0.1, width: 0.8, height: 0.8 };
    let bounds = model.polys.iter().flat_map(|p| &p.points).map(point).reduce(|a, b| a.union(&b));
    let foot = model.foot.iter().map(point).reduce(|a, b| a.union(&b)).unwrap_or(whole);
    (bounds.unwrap_or(whole), foot.center())
}

/// How far above a device its name stands. The web app gives every device 12, which
/// means the usual place under it.
fn raised(device: &Device) -> Option<f64> {
    device.label_height.filter(|h| *h > 12.).map(|h| h.min(160.))
}

impl<'a> Placed<'a> {
    fn new(device: &'a Device, floor: Floor, options: &DiagramOptions, gap: f64) -> Self {
        let kind = Kind::from_slug(device.device_type.as_str()).unwrap_or(Kind::Generic);
        let art = Art::named(kind, device.look.as_deref());
        let body = device.bounds();
        let grow = if floor == Floor::Iso { 1.45 } else { 1.2 };
        let side = body.width.max(body.height).clamp(8., 2000.)
            * grow
            * device.icon_scale.filter(|s| s.is_finite()).unwrap_or(1.).clamp(0.25, 4.);
        let centre = floor.at(body.center());
        let (inner, foot) = extent(art);
        // On a floor a model stands on its spot; on a plan it is centred on it.
        let pivot = if floor == Floor::Iso { foot } else { inner.center() };
        let corner = Point { x: centre.x - pivot.x * side, y: centre.y - pivot.y * side };
        let bounds = Rect {
            x: corner.x + inner.x * side,
            y: corner.y + inner.y * side,
            width: inner.width * side,
            height: inner.height * side,
        };
        let name_text = names::short(&device.name, LONGEST_NAME);
        let address = device.management_ip.as_deref().filter(|_| options.labels && options.addresses);
        let address = names::short(address.unwrap_or_default(), LONGEST_ADDRESS);
        let width = fonts::width(Font::SansSemi, &name_text, NAME_SIZE).max(fonts::width(
            Font::Mono,
            &address,
            ADDRESS_SIZE,
        ));
        let under = if address.is_empty() { 0. } else { ADDRESS_SIZE * 1.35 };
        let height = NAME_SIZE * 1.35 + under;
        let name = (options.labels && !(name_text.is_empty() && address.is_empty())).then(|| Rect {
            x: bounds.center().x - width / 2. - 3.,
            // Above the device when it is raised, as on the canvas.
            y: match raised(device) {
                Some(up) => bounds.y - up - height,
                None => bounds.y + bounds.height + gap,
            },
            width: width + 6.,
            height,
        });
        Self { device, art, corner, side, bounds, name, name_text, address, tag: None, single_point: false }
    }

    fn draw(&self, look: &Look) -> Item {
        let mut items = Vec::new();
        let b = self.bounds;
        let plate = Rect { x: b.x - 7., y: b.y - 7., width: b.width + 14., height: b.height + 14. };
        let ring = |paint| Item::Rect { rect: plate, radius: 5., paint };
        if let Some(tag) = &self.tag {
            let paint = match tag.marks.as_slice() {
                [one] => {
                    let hue = look.hue(one.style);
                    Paint::tint(hue, 0.12).edge(hue, 1.4).dashed(dash(one.style.line))
                }
                _ => Paint::tint(look.muted, 0.06).edge(look.edge, 1.),
            };
            items.push(ring(paint));
        }
        if self.single_point {
            let mut paint = Paint::default().edge(look.warning, 1.8);
            if self.tag.is_none() {
                paint.fill = Some((look.warning, 0.08));
            }
            items.push(ring(paint));
        }
        items.push(Item::Use {
            symbol: self.art.name(),
            x: self.corner.x,
            y: self.corner.y,
            scale: self.side / f64::from(VIEW),
        });
        if self.single_point {
            // Said in words as well: colour alone is lost in print.
            let text = Text::new(0., 0., 8.5, "Single point").font(Font::MonoMedium).colour(look.warning);
            items.extend(chip(text, plate.center().x, plate.y, look.card, look.warning, None));
        }
        if let Some(tag) = &self.tag {
            items.extend(self.chips(tag, look, plate));
        }
        if let Some(r) = self.name {
            if raised(self.device).is_some() {
                let foot = r.y + r.height;
                let stem = Rect { x: r.center().x - 0.4, y: foot, width: 0.8, height: b.y + 4. - foot };
                items.push(Item::Rect { rect: stem, radius: 0., paint: Paint::tint(look.muted, 0.6) });
            }
            let mut line = |y: f64, size: f64, words: &str, font: Font, colour: Rgb| {
                if words.is_empty() {
                    return;
                }
                let mut text =
                    Text::new(r.center().x, y, size, words).font(font).colour(colour).anchor(Anchor::Middle);
                if let Some(paper) = look.paper {
                    text = text.halo(paper, 3.5);
                }
                items.push(Item::Text(text));
            };
            line(r.y + NAME_SIZE, NAME_SIZE, &self.name_text, Font::SansSemi, look.ink);
            let under = r.y + NAME_SIZE * 1.35 + ADDRESS_SIZE;
            line(under, ADDRESS_SIZE, &self.address, Font::Mono, look.muted);
        }
        Item::group(Some(self.device.id.as_str().to_owned()), items)
    }

    /// The groups a device is in, in words on the foot of its plate.
    fn chips(&self, tag: &Tag, look: &Look, plate: Rect) -> Vec<Item> {
        const MOST: usize = 3;
        let mut texts: Vec<(String, Option<Rgb>)> =
            tag.marks.iter().take(MOST).map(|m| (m.text.clone(), Some(look.hue(m.style)))).collect();
        if tag.marks.len() > MOST {
            texts.push((format!("+{}", tag.marks.len() - MOST), None));
        }
        let text = |t: &str| Text::new(0., 0., 8.5, t).font(Font::MonoMedium).colour(look.ink);
        let width =
            |(t, hue): &(String, Option<Rgb>)| text(t).width() + if hue.is_some() { 19. } else { 10. };
        let total: f64 = texts.iter().map(width).sum::<f64>() + 3. * (texts.len() as f64 - 1.);
        let mut x = plate.center().x - total / 2.;
        let mut items = Vec::new();
        for one in &texts {
            let wide = width(one);
            let (t, hue) = one;
            items.extend(chip(
                text(t),
                x + wide / 2.,
                plate.y + plate.height,
                look.card,
                hue.unwrap_or(look.edge),
                *hue,
            ));
            x += wide + 3.;
        }
        items
    }
}

/// A small label centred on a point, with a dot of colour if it has one.
fn chip(text: Text, x: f64, y: f64, card: Rgb, edge: Rgb, spot: Option<Rgb>) -> Vec<Item> {
    const HEIGHT: f64 = 13.;
    let lead = if spot.is_some() { 9. } else { 0. };
    let width = text.width() + lead + 10.;
    let left = x - width / 2.;
    let mut items =
        vec![Item::rect(left, y - HEIGHT / 2., width, HEIGHT, 2.5, Paint::fill(card).edge(edge, 1.))];
    if let Some(spot) = spot {
        items.push(Item::dot(Point { x: left + 8., y }, 2.6, Paint::fill(spot)));
    }
    let at = Point { x: left + 5. + lead, y: y + text.size * 0.35 };
    items.push(Item::Text(Text { at, ..text }));
    items
}

/// What a diagram holds, and what was left out of it.
pub(crate) struct Scene<'a> {
    pub drawing: Drawing,
    /// Where each device is, for splitting the drawing into pages.
    pub spots: Vec<(&'a Id, Rect)>,
    pub notes: Vec<String>,
    /// What things are called in the file without names, for what stands beside the drawing.
    pub ids: Option<bare::Ids>,
}

/// The devices a diagram shows: on a visible layer, in scope, and not waiting in
/// the rack view to be placed.
fn shown<'a>(document: &'a Document, scope: &Scope) -> Vec<&'a Device> {
    document
        .devices
        .iter()
        .filter(|d| !is_parked(d) && on_view(document, &d.layer_id) && in_scope(scope, &d.id))
        .collect()
}

fn on_view(document: &Document, layer: &Id) -> bool {
    document.layers.get(layer.as_str()).is_none_or(|l| l.visible)
}

fn in_scope(scope: &Scope, id: &Id) -> bool {
    match scope {
        Scope::Whole => true,
        Scope::Only(ids) => ids.contains(id),
    }
}

/// Draws the diagram, with the project's logo under it or in its title block.
pub fn draw(document: &Document, options: &DiagramOptions) -> Drawing {
    signed(document, options).0
}

/// The diagram as a picture by itself, and what to say about it.
fn signed(document: &Document, options: &DiagramOptions) -> (Drawing, Vec<String>) {
    let (document, options) = &bare::drawn(document, options);
    let mut scene = compose(document, options, true);
    if options.projection != Projection::Blueprint {
        logo::sign(&mut scene.drawing, document);
    }
    (scene.drawing, scene.notes)
}

/// The diagram for a page that has the logo already, of what [`bare::drawn`] gives.
pub(crate) fn scene<'a>(document: &'a Document, options: &DiagramOptions) -> Scene<'a> {
    compose(document, options, false)
}

fn compose<'a>(document: &'a Document, options: &DiagramOptions, with_logo: bool) -> Scene<'a> {
    let look = Look::new(options);
    let floor = if options.projection == Projection::Iso { Floor::Iso } else { Floor::Flat };
    let devices = shown(document, &options.scope);
    let health = options.risks.then(|| analyze_health(document));
    let mut view = options.colour_by.map(|by| colour_view(document, by, None));
    if let Some(view) = view.as_mut().filter(|_| !options.labels) {
        bare::legend(view, document);
    }

    let gap = match (view.is_some(), options.risks) {
        (true, _) => 16.,
        (_, true) => 9.,
        _ => 3.,
    };
    let mut placed: Vec<Placed> = devices.iter().map(|d| Placed::new(d, floor, options, gap)).collect();
    if let Some(view) = &view {
        // One shared tag per group stays shared here.
        let mut tags: HashMap<*const Tag, Rc<Tag>> = HashMap::new();
        for p in &mut placed {
            p.tag = view.devices.get(&p.device.id).map(|tag| {
                tags.entry(std::sync::Arc::as_ptr(tag)).or_insert_with(|| Rc::new((**tag).clone())).clone()
            });
        }
    }
    if let Some(health) = &health {
        let points: HashSet<&Id> = health.single_points.iter().collect();
        placed.iter_mut().for_each(|p| p.single_point = points.contains(&p.device.id));
    }

    let by_id: HashMap<&str, usize> =
        placed.iter().enumerate().map(|(i, p)| (p.device.id.as_str(), i)).collect();
    let shown_links: Vec<(&Link, usize, usize)> = document
        .links
        .iter()
        .filter(|l| on_view(document, &l.layer_id))
        .filter_map(|l| {
            let (a, b) = (by_id.get(l.source_id.as_str())?, by_id.get(l.target_id.as_str())?);
            (a != b).then_some((l, *a, *b))
        })
        .collect();

    let mut notes = Vec::new();
    let objects = self::notes::draw(document, options, &look, floor, &placed, &by_id);
    if objects.left_out > 0 {
        notes.push(format!(
            "{} in this design cannot be shown and {} left out. The project file still has {}.",
            names::plural(objects.left_out, "picture"),
            if objects.left_out == 1 { "is" } else { "are" },
            if objects.left_out == 1 { "it" } else { "them" },
        ));
    }
    let cables = links::draw(&links::Input {
        document,
        links: &shown_links,
        placed: &placed,
        look: &look,
        floor,
        labels: options.labels,
        view: view.as_ref(),
        health: health.as_ref(),
        busy: [&objects.names, &objects.over],
    });
    if cables.left_out > 0 {
        notes.push(format!(
            "{} left out for lack of room. The documentation and the link list have them all.",
            names::plural_as(cables.left_out, "link label was", "link labels were")
        ));
    }

    let mut items = objects.under;
    items.extend(cables.lines);
    items.extend(objects.names);
    let mut order: Vec<&Placed> = placed.iter().collect();
    let depth = |d: &Device| d.x + d.y;
    order.sort_by(|a, b| {
        let layer = |p: &Placed| p.device.z.unwrap_or(0.);
        let near = if floor == Floor::Iso {
            depth(a.device).total_cmp(&depth(b.device))
        } else {
            std::cmp::Ordering::Equal
        };
        near.then(layer(a).total_cmp(&layer(b)))
    });
    items.extend(order.iter().map(|p| p.draw(&look)));
    items.extend(cables.labels);
    items.extend(objects.over);

    let bounds = items.iter().filter_map(Item::bounds).filter(sane).reduce(|a, b| a.union(&b));
    let mut area = match bounds {
        Some(b) => b,
        None => {
            let empty = Rect { x: 0., y: 0., width: 400., height: 220. };
            let text =
                Text::new(200., 114., 13., "Nothing to draw yet").colour(look.muted).anchor(Anchor::Middle);
            items.push(Item::Text(text));
            empty
        }
    };
    let panels = legend::panels(view.as_ref(), health.as_ref(), &placed, &shown_links, &look, area.height);
    let mut foot = area.y + area.height;
    if !panels.is_empty() {
        let x = area.x + area.width + 32.;
        let mut y = area.y;
        for panel in panels {
            let (right, bottom) = (x + panel.width, y + panel.height);
            items.push(Item::placed(Affine::shift(x, y), None, panel.items));
            area.width = area.width.max(right - area.x);
            foot = foot.max(bottom);
            y = bottom + 12.;
        }
    }
    area.height = foot - area.y;

    let mut frame = Rect {
        x: area.x - PADDING,
        y: area.y - PADDING,
        width: area.width + 2. * PADDING,
        height: area.height + 2. * PADDING,
    };
    let mut ground = options.ground;
    if look.blueprint {
        ground = look.paper;
        // The title block has its own strip, so it never covers the drawing.
        frame.height += legend::TITLE_HEIGHT;
        let owner = legend::Owner::of(document, &look).filter(|_| with_logo);
        let least = legend::TITLE_WIDTH + owner.as_ref().map_or(0., |_| legend::OWNER_WIDTH) + 2. * PADDING;
        if frame.width < least {
            frame.x -= (least - frame.width) / 2.;
            frame.width = least;
        }
        let mut sheet = legend::sheet(frame, &look);
        sheet.append(&mut items);
        items = sheet;
        let counts = (placed.len(), shown_links.len());
        items.extend(legend::title_block(document, options, frame, counts, owner.as_ref(), &look));
    }

    let detail = match placed.len() {
        0..=150 => Detail::High,
        151..=1500 => Detail::Medium,
        _ => Detail::Low,
    };
    let kinds: std::collections::BTreeSet<Art> = placed.iter().map(|p| p.art).collect();
    let symbols: BTreeMap<_, _> =
        kinds.into_iter().map(|art| (art.name(), Rc::new(symbol(art, detail, &look)))).collect();
    let spots =
        placed.iter().map(|p| (&p.device.id, p.name.map_or(p.bounds, |n| n.union(&p.bounds)))).collect();
    let mut ids = (!options.labels).then(bare::Ids::default);
    if let Some(ids) = &mut ids {
        ids.renew(&mut items);
    }
    let drawing = Drawing {
        title: if options.labels { document.project.name.clone() } else { bare::TITLE.into() },
        view: frame,
        ground,
        symbols,
        items,
        ..Drawing::default()
    };
    Scene { drawing, spots, notes, ids }
}

/// Damaged coordinates must not make the page endless.
fn sane(r: &Rect) -> bool {
    [r.x, r.y, r.width, r.height].iter().all(|n| n.is_finite() && n.abs() <= 4. * nexmap_model::MAX_COORD)
}

/// A device model as shapes. On a blueprint it is traced in ink.
fn symbol(art: Art, detail: Detail, look: &Look) -> Vec<Item> {
    model(art, detail)
        .polys
        .iter()
        .filter_map(|poly| {
            let points: Vec<Point> =
                poly.points.iter().map(|p| Point { x: f64::from(p[0]), y: f64::from(p[1]) }).collect();
            let mut paint = Paint::default();
            if look.blueprint {
                // A glow on blue paper would be a smudge.
                if poly.line == Line::None && poly.opacity < 1. {
                    return None;
                }
                let solid = matches!(poly.material, Material::Led | Material::Accent);
                let dark = matches!(poly.material, Material::Port | Material::Glass | Material::Print);
                let fill =
                    if solid { look.ink } else { mix(look.card, look.ink, if dark { 0.35 } else { 0. }) };
                if poly.fill {
                    paint.fill = Some((fill, 1.));
                }
                match poly.line {
                    Line::None => {}
                    Line::Fine => paint = paint.edge(look.muted, 0.7),
                    Line::Hair => paint = paint.edge(look.ink, 1.3),
                }
            } else {
                if poly.fill {
                    let fill = look.theme.fill(poly.material, poly.shade);
                    paint.fill = Some((fill, f64::from(poly.opacity)));
                }
                if let Some(ink) = look.theme.line(poly.line) {
                    paint = paint.edge(ink, 1.2);
                }
            }
            (paint != Paint::default()).then(|| Item::polygon(&points, paint))
        })
        .collect()
}

/// A shape on the floor: a rectangle or an ellipse inside a box.
fn floor_shape(kind: &ShapeKind, r: Rect, floor: Floor, paint: Paint) -> Item {
    if floor == Floor::Flat {
        return match kind {
            ShapeKind::Ellipse => Item::Ellipse {
                centre: r.center(),
                radii: Point { x: r.width / 2., y: r.height / 2. },
                paint,
            },
            _ => Item::Rect { rect: r, radius: 5., paint },
        };
    }
    if *kind != ShapeKind::Ellipse {
        return Item::polygon(&crate::draw::corners(r).map(|p| floor.at(p)), paint);
    }
    const K: f64 = 0.552_284_8;
    let (c, rx, ry) = (r.center(), r.width / 2., r.height / 2.);
    let at = |x: f64, y: f64| floor.at(Point { x: c.x + x * rx, y: c.y + y * ry });
    let segs = vec![
        Seg::Move(at(1., 0.)),
        Seg::Cubic(at(1., K), at(K, 1.), at(0., 1.)),
        Seg::Cubic(at(-K, 1.), at(-1., K), at(-1., 0.)),
        Seg::Cubic(at(-1., -K), at(-K, -1.), at(0., -1.)),
        Seg::Cubic(at(K, -1.), at(1., -K), at(1., 0.)),
        Seg::Close,
    ];
    Item::Path { segs, paint }
}

/// What the file is called. Without names it does not say whose it is.
fn called(document: &Document, options: &DiagramOptions, ext: &str) -> String {
    names::file_name(if options.labels { &document.project.name } else { "Diagram" }, ext)
}

/// The diagram as an SVG file that carries its own fonts.
pub fn svg(document: &Document, options: &DiagramOptions) -> Export {
    let (drawing, notes) = signed(document, options);
    Export {
        file_name: called(document, options, "svg"),
        media_type: "image/svg+xml",
        bytes: svg::write(&drawing, Fonts::Embedded).into_bytes(),
        notes,
    }
}

/// The diagram as a PNG, `scale` pixels to a unit of the drawing. A very large one
/// is made smaller, and the notes say so.
pub fn png(document: &Document, options: &DiagramOptions, scale: f64) -> Result<Export, ExportError> {
    let (drawing, notes) = signed(document, options);
    let (bytes, plan) = raster::png(&drawing, scale)?;
    Ok(Export {
        file_name: called(document, options, "png"),
        media_type: "image/png",
        bytes,
        notes: plan.note(scale).into_iter().chain(notes).collect(),
    })
}

/// The diagram as a JPG. `quality` is from 1 to 100. It always has a ground.
pub fn jpg(
    document: &Document,
    options: &DiagramOptions,
    scale: f64,
    quality: u8,
) -> Result<Export, ExportError> {
    let (drawing, notes) = signed(document, options);
    let (bytes, plan) = raster::jpg(&drawing, scale, quality)?;
    Ok(Export {
        file_name: called(document, options, "jpg"),
        media_type: "image/jpeg",
        bytes,
        notes: plan.note(scale).into_iter().chain(notes).collect(),
    })
}

pub(crate) type View<'a> = Option<&'a ColourView>;
pub(crate) type Health<'a> = Option<&'a HealthReport>;

#[cfg(test)]
mod tests;
