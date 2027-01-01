//! What runs on the machines, on paper: the plan as a picture or a PDF, and a list for a
//! spreadsheet. Without names, nothing of it says whose it is.

use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    f64::consts::PI,
    rc::Rc,
};

use nexmap_art::{Cmd, Detail, Look, Rgb, Theme, model, service::symbol};
use nexmap_images::OpenPicture;
use nexmap_model::{Document, Id, Picture, Point, Rect, Running, Service, Target, TargetKind};
use nexmap_running::net::Planned;
use nexmap_running::plan::{
    Arranged, Ask, Carries, Design, Is, Key, PAGE, Part, Sheet, Spot, Weights, heading, is_many, kind_name,
    lay, lay_some, need_list, need_words, purpose_of,
};
use nexmap_services::find;

use crate::{
    Export, ExportError, Stamp,
    colour::{EDGE, INK, MUTED, SPARK, WHITE, mix},
    csv,
    draw::{Affine, Anchor, Drawing, Item, Paint, Seg, Text},
    fonts::Font,
    logo, names,
    onesheet::unaddressed,
    pdf, raster,
    sheet::{self, Cell, Column, Flow, Head, Page, Paper},
    svg::{self, Fonts},
};

#[derive(Clone, Debug, PartialEq)]
pub struct PlanOptions {
    pub arranged: Arranged,
    /// Names, addresses, ports and places. Without them each thing says only what kind it is.
    pub names: bool,
    /// With the addresses of everything, where there are names.
    pub addresses: bool,
    /// `None` is transparent.
    pub ground: Option<Rgb>,
    pub paper: Paper,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Who made it. Empty when nobody is to be named.
    pub author: String,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self {
            arranged: Arranged::ByMachine,
            names: true,
            addresses: true,
            ground: Some(WHITE),
            paper: Paper::A4,
            date: names::today(),
            author: String::new(),
        }
    }
}

const PADDING: f64 = 28.;
/// The least size a name prints at, in points, before the plan is given more pages.
const READABLE: f64 = 5.2;
/// The size names have on the sheet.
const NAME: f64 = 12.;
/// Pages for one plan. Past that, more of them help nobody.
const MOST_PAGES: usize = 120;

struct Pen<'a> {
    design: &'a Design,
    sheet: &'a Sheet,
    arranged: Arranged,
    theme: Theme,
    page: Rgb,
    ink: Rgb,
    muted: Rgb,
    edge: Rgb,
    spark: Rgb,
    pictures: &'a BTreeMap<Id, Option<Own>>,
    items: Vec<Item>,
    models: BTreeMap<&'static str, Look>,
}

/// A picture of somebody's own, ready to be put on a page.
pub(crate) struct Own {
    href: Rc<str>,
    size: (f64, f64),
    plate: Option<Rgb>,
}

impl Own {
    /// The picture whole, on a plate of this side.
    pub(crate) fn items(&self, x: f64, y: f64, side: f64, page: Rgb, edge: Rgb) -> Vec<Item> {
        let plate = Paint::fill(self.plate.unwrap_or(page)).edge(edge, 0.8);
        let fit = side * 0.8 / self.size.0.max(self.size.1).max(1.);
        let (w, h) = (self.size.0 * fit, self.size.1 * fit);
        let at = Affine([w, 0., 0., h, x + (side - w) / 2., y + (side - h) / 2.]);
        vec![
            Item::rect(x, y, side, side, side * 0.2, plate),
            Item::Image { at, href: self.href.clone(), opacity: 1. },
        ]
    }
}

/// The symbol of a service: its lines, and the light in it.
pub(crate) fn glyph(
    slug: &str,
    group: &str,
    (x, y, side): (f64, f64, f64),
    ink: Rgb,
    page: Rgb,
    light: Rgb,
) -> Item {
    let glyph = symbol(slug, group).glyph();
    let mut items = Vec::new();
    for path in &glyph.tint {
        items.push(Item::Path { segs: segs(&path.cmds), paint: Paint::fill(mix(page, ink, 0.13)) });
    }
    for path in &glyph.line {
        items.push(Item::Path { segs: segs(&path.cmds), paint: Paint::line(ink, 1.75) });
    }
    for dot in &glyph.node {
        let [cx, cy] = dot.center.map(f64::from);
        items.push(Item::dot(pt(cx, cy), f64::from(dot.r), Paint::fill(light)));
    }
    Item::placed(Affine::place(x, y, side / 24.), None, items)
}

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// The most pixels of a service's picture on paper: it is as large as a symbol.
const PIXELS: u32 = 160;

pub(crate) fn own_pictures(document: &Document, ground: Rgb) -> BTreeMap<Id, Option<Own>> {
    let read = |picture: &Picture| {
        let open = OpenPicture::read(picture.id.as_str(), &picture.href)?;
        let (w, h) = (f64::from(open.width()), f64::from(open.height()));
        let scale = (f64::from(PIXELS) / w.max(h)).min(1.);
        Some(Own {
            href: open.png_href(PIXELS, PIXELS)?.into(),
            size: (w * scale, h * scale),
            plate: open.plate(ground),
        })
    };
    document.pictures_of_services().into_iter().map(|(id, picture)| (id, read(&picture))).collect()
}

impl Pen<'_> {
    fn text(&mut self, text: Text, room: f64) {
        if !text.text.is_empty() && room > 4. {
            self.items.push(Item::Text(text.fit(room)));
        }
    }

    fn name(&self, thing: usize) -> String {
        names::short(&self.design.things[thing].name, 80)
    }

    fn symbol(&mut self, thing: usize, x: f64, y: f64, side: f64) {
        let own = &self.design.things[thing];
        if let Some(Some(picture)) = own.picture.as_ref().and_then(|id| self.pictures.get(id)) {
            let made = picture.items(x, y, side, self.page, self.edge);
            self.items.extend(made);
            return;
        }
        self.glyph(own.slug, own.group, x, y, side);
    }

    fn glyph(&mut self, slug: &str, group: &str, x: f64, y: f64, side: f64) {
        self.items.push(glyph(slug, group, (x, y, side), self.ink, self.page, self.spark));
    }

    fn model(&mut self, look: Look, x: f64, y: f64, side: f64) {
        self.models.insert(look.name(), look);
        let scale = side / f64::from(nexmap_art::VIEW);
        self.items.push(Item::Use { symbol: look.name(), x, y, scale });
    }

    fn spot(&mut self, spot: &Spot) {
        let [x, y, w, h] = spot.at.map(f64::from);
        let own = &self.design.things[spot.thing];
        match spot.part {
            Part::Case => {
                self.items.push(Item::rect(x, y, w, h, 6., Paint::fill(self.page).edge(self.muted, 1.)));
            }
            Part::Foot | Part::Alone => self.machine(spot),
            Part::People => {
                let Is::People(count) = own.is else { return };
                let mid = y + h / 2.;
                self.items.push(Item::dot(
                    pt(x + 15., mid),
                    15.,
                    Paint::fill(mix(self.page, self.ink, 0.06)).edge(self.muted, 1.),
                ));
                // Heads and their shoulders, small.
                let heads: &[(f64, f64)] = if count == 1 { &[(0., 2.8)] } else { &[(-3.4, 2.6), (3.6, 2.2)] };
                for &(dx, r) in heads {
                    self.items.push(Item::dot(pt(x + 15. + dx, mid - 3.6), r, Paint::line(self.ink, 1.2)));
                    let shoulders = vec![
                        Seg::Move(pt(x + 15. + dx - 4.2, mid + 6.)),
                        Seg::Cubic(
                            pt(x + 15. + dx - 4., mid - 0.4),
                            pt(x + 15. + dx + 4., mid - 0.4),
                            pt(x + 15. + dx + 4.2, mid + 6.),
                        ),
                    ];
                    self.items.push(Item::Path { segs: shoulders, paint: Paint::line(self.ink, 1.2) });
                }
                let name = self.name(spot.thing);
                let (ink, muted) = (self.ink, self.muted);
                self.text(
                    Text::new(x + 39., mid - 3.5, 12.5, name).font(Font::SansSemi).colour(ink),
                    w - 39.,
                );
                let many = if count == 1 { "1 person".to_owned() } else { format!("{count} people") };
                self.text(Text::new(x + 39., mid + 11., 10.5, many).colour(muted), w - 39.);
            }
            Part::Beam => self.beam(spot),
            Part::Head => {
                let text = Text::new(x, y + 19., 11., heading(self.design, spot.thing));
                let muted = self.muted;
                self.text(text.colour(muted), w);
            }
            Part::Host(deep) => self.row(spot, deep, true),
            Part::Row(deep) => self.row(spot, deep, false),
        }
    }

    fn row(&mut self, spot: &Spot, deep: u8, host: bool) {
        let [x, y, w, h] = spot.at.map(f64::from);
        if host && deep == 0 {
            let wash = mix(self.page, self.ink, 0.05);
            self.items.push(Item::rect(x + 2., y, w - 4., h, 3., Paint::fill(wash)));
        }
        let own = &self.design.things[spot.thing];
        let left = x + 7. + f64::from(deep) * 13.;
        let side = if host { 15. } else { 16.5 };
        let mid = y + h / 2.;
        let aside = if host {
            let same = own.on.is_some_and(|on| self.design.things[on].address == own.address);
            if same { String::new() } else { names::short(&own.address, 40) }
        } else {
            own.port.to_string()
        };
        self.symbol(spot.thing, left, mid - side / 2., side);
        let (text, end) = (left + side + 7., x + w - 8.);
        let font = if host { Font::SansSemi } else { Font::Sans };
        let name = Text::new(text, mid + 4., NAME, self.name(spot.thing)).font(font).colour(self.ink);
        let aside =
            Text::new(end, mid + 3.5, 9.6, aside).font(Font::Mono).colour(self.muted).anchor(Anchor::End);
        let shown =
            !aside.text.is_empty() && text + name.width().min(end - text) + 8. + aside.width() <= end + 1.;
        self.text(name, end - text);
        if shown {
            self.items.push(Item::Text(aside));
        }
    }

    fn machine(&mut self, spot: &Spot) {
        let [x, y, w, h] = spot.at.map(f64::from);
        let own = &self.design.things[spot.thing];
        let Is::Machine(look) = own.is else { return };
        let (ink, muted) = (self.ink, self.muted);
        let address = names::short(&own.address, 60);
        let name = self.name(spot.thing);
        if spot.part == Part::Alone {
            let side = 52.;
            self.model(look, x + (w - side) / 2., y, side);
            let middle = |t: Text| t.anchor(Anchor::Middle);
            self.text(middle(Text::new(x + w / 2., y + side + 12., 11.5, name)).colour(ink), w + 10.);
            self.text(
                middle(Text::new(x + w / 2., y + side + 25., 9.6, address)).font(Font::Mono).colour(muted),
                w + 10.,
            );
            return;
        }
        let small = self.arranged == Arranged::ByNeed;
        if !small {
            self.items.push(Item::line(&[pt(x, y), pt(x + w, y)], Paint::line(self.edge, 1.)));
        }
        let side = (h - 8.).min(50.);
        let left = x + if small { 0. } else { 9. };
        self.model(look, left, y + (h - side) / 2., side);
        let text = left + side + 10.;
        let room = x + w - 8. - text;
        let kind = if own.slug.is_empty() || small { "" } else { kind_name(own.slug) };
        let kind = if *own.name == *kind { "" } else { kind };
        let lines: Vec<(String, f64, Font, Rgb)> = [
            (name, 13., Font::SansSemi, ink),
            (address, 9.8, Font::Mono, muted),
            (kind.to_owned(), 10.5, Font::Sans, muted),
        ]
        .into_iter()
        .filter(|l| !l.0.is_empty())
        .collect();
        let top = y + h / 2. - (lines.len() as f64 - 1.) * 7. + 4.;
        for (n, (words, size, font, colour)) in lines.into_iter().enumerate() {
            self.text(Text::new(text, top + n as f64 * 14., size, words).font(font).colour(colour), room);
        }
    }

    fn beam_ink(&self, thing: usize) -> Rgb {
        if self.design.things[thing].is == Is::Line { self.spark } else { mix(self.page, self.ink, 0.62) }
    }

    fn beam(&mut self, spot: &Spot) {
        let [x, y, w, h] = spot.at.map(f64::from);
        let own = &self.design.things[spot.thing];
        let mid = y + h / 2.;
        match own.is {
            Is::Power(Some(_)) => self.glyph("nut", "monitoring", x, mid - 8., 16.),
            Is::Line => self.glyph("internet-service", "other", x, mid - 8., 16.),
            _ => {
                // A socket.
                self.items.push(Item::dot(pt(x + 8., mid), 6.5, Paint::line(self.ink, 1.2)));
                for dx in [-2.4, 2.4] {
                    self.items.push(Item::dot(pt(x + 8. + dx, mid), 1., Paint::fill(self.ink)));
                }
            }
        }
        let name = Text::new(x + 22., mid + 4., 11.5, self.name(spot.thing)).colour(self.ink).fit(110.);
        let mut from = x + 22. + name.width() + 8.;
        self.items.push(Item::Text(name));
        if let Is::Power(Some(lasts)) = own.is
            && lasts.is_finite()
        {
            let lasts = Text::new(from, mid + 3.5, 9.6, nexmap_running::lasts::short(lasts))
                .font(Font::Mono)
                .colour(self.muted);
            from += lasts.width() + 8.;
            self.items.push(Item::Text(lasts));
        }
        if self.arranged == Arranged::ByMachine && x + w > from {
            let ink = self.beam_ink(spot.thing);
            self.items.push(Item::line(&[pt(from, mid), pt(x + w, mid)], Paint::line(ink, 1.6)));
        }
    }

    fn draw(&mut self) {
        for (from, to) in self.sheet.joins.clone() {
            self.join(from, to);
        }
        for leg in self.sheet.legs.clone() {
            let ink = self.beam_ink(leg.beam);
            let (x, from, to) = (f64::from(leg.x), f64::from(leg.from), f64::from(leg.to));
            self.items.push(Item::line(&[pt(x, from), pt(x, to)], Paint::line(ink, 1.4)));
            self.items.push(Item::dot(pt(x, to), 3.2, Paint::fill(ink)));
        }
        // Frames lie under what is in them.
        let spots = self.sheet.spots.clone();
        let (frames, rest): (Vec<_>, Vec<_>) = spots.into_iter().partition(|s| s.part == Part::Case);
        frames.iter().for_each(|s| self.spot(s));
        for [x0, y0, x1, y1] in self.sheet.rules.clone() {
            let ends = [pt(x0.into(), y0.into()), pt(x1.into(), y1.into())];
            self.items.push(Item::line(&ends, Paint::line(self.edge, 1.)));
        }
        for (_, x, from, to) in self.sheet.guides.clone() {
            let ends = [pt(x.into(), from.into()), pt(x.into(), f64::from(to) - 4.)];
            self.items.push(Item::line(&ends, Paint::line(mix(self.page, self.ink, 0.35), 1.)));
        }
        rest.iter().for_each(|s| self.spot(s));
        for (title, [x, y], wide) in self.sheet.titles.clone().into_iter().filter(|t| !t.0.is_empty()) {
            let (x, y, wide) = (f64::from(x), f64::from(y), f64::from(wide));
            let title = Text::eyebrow(x, y + 4., 10.5, &names::short(&title, 60)).colour(self.muted);
            self.items.push(Item::Text(title));
            if wide > 0. {
                self.items
                    .push(Item::line(&[pt(x, y + 14.), pt(x + wide, y + 14.)], Paint::line(self.edge, 1.)));
            }
        }
    }

    fn join(&mut self, from: usize, to: usize) {
        let (Some(a), Some(b)) = (self.sheet.find(from), self.sheet.find(to)) else { return };
        let (a, b) = (a.at.map(f64::from), b.at.map(f64::from));
        let (y0, y1) = (a[1] + a[3] / 2., b[1] + b[3] / 2.);
        let segs = if b[0] >= a[0] + a[2] {
            let (from, to) = (pt(a[0] + a[2] - 4., y0), pt(b[0] - 3., y1));
            let bend = ((to.x - from.x) / 2.).min(90.);
            vec![Seg::Move(from), Seg::Cubic(pt(from.x + bend, y0), pt(to.x - bend, y1), to)]
        } else {
            let (from, to) = (pt(a[0] - 3., y0), pt(b[0] - 3., y1));
            vec![Seg::Move(from), Seg::Cubic(pt(from.x - 34., y0), pt(to.x - 34., y1), to)]
        };
        let ink = mix(self.page, self.ink, 0.22);
        self.items.push(Item::Path { segs, paint: Paint::line(ink, 0.9) });
    }
}

/// The design as it is drawn. Without names they are taken off here, once, so that nothing that
/// draws has a word of anybody's to write, neither today nor later. The safe copy that the other
/// drawings are made from has no services.
fn read(document: &Document, options: &PlanOptions) -> Design {
    let mut design = Design::new(document);
    if options.names {
        return design;
    }
    let plain: Vec<String> = (0..design.things.len()).map(|i| plain_name(&design, i)).collect();
    for (thing, plain) in design.things.iter_mut().zip(plain) {
        thing.name = plain.into();
        (thing.address, thing.port, thing.picture) = ("".into(), "".into(), None);
        thing.needs.iter_mut().for_each(|need| need.what = "".into());
    }
    design.places.iter_mut().for_each(|place| *place = "".into());
    design.document = None;
    design
}

/// What a thing is, without whose: "PostgreSQL", "Server", "Team".
fn plain_name(design: &Design, thing: usize) -> String {
    let own = &design.things[thing];
    match (&own.key, own.is) {
        (Key::Service(_), _) if own.slug.is_empty() => "Service".into(),
        (Key::Service(_), _) => kind_name(own.slug).into(),
        (Key::Person(_), Is::People(1)) => "Person".into(),
        (Key::Person(_), _) => "Team".into(),
        (Key::Device(_), Is::Power(_)) => "UPS".into(),
        (Key::Device(_), Is::Line) => "Line".into(),
        (Key::Device(id), _) => {
            let device = design.document.as_ref().and_then(|d| d.devices.get(id.as_str()));
            device.map_or("Machine", |d| d.device_type.label()).to_owned()
        }
        _ => own.name.to_string(),
    }
}

/// Path data of the art as the drawing takes it, with arcs as curves.
fn segs(cmds: &[Cmd]) -> Vec<Seg> {
    let at = |[x, y]: [f32; 2]| pt(x.into(), y.into());
    let mut out = Vec::new();
    let mut pen = pt(0., 0.);
    for cmd in cmds {
        match *cmd {
            Cmd::Move(to) => out.push(Seg::Move(at(to))),
            Cmd::Line(to) => out.push(Seg::Line(at(to))),
            Cmd::Cubic(a, b, to) => out.push(Seg::Cubic(at(a), at(b), at(to))),
            Cmd::Quad(c, to) => {
                let (c, to) = (at(c), at(to));
                let third = |a: Point, b: Point| pt(a.x + (b.x - a.x) * 2. / 3., a.y + (b.y - a.y) * 2. / 3.);
                out.push(Seg::Cubic(third(pen, c), third(to, c), to));
            }
            Cmd::Arc { radii: [rx, ry], rotation, large, sweep, to } => {
                arc(pen, (rx.into(), ry.into()), f64::from(rotation), (large, sweep), at(to), &mut out);
            }
            Cmd::Close => out.push(Seg::Close),
        }
        match *cmd {
            Cmd::Move(to) | Cmd::Line(to) | Cmd::Quad(_, to) | Cmd::Cubic(_, _, to) | Cmd::Arc { to, .. } => {
                pen = at(to);
            }
            Cmd::Close => {}
        }
    }
    out
}

/// An arc of an ellipse as cubic curves, by the rules of SVG.
fn arc(
    from: Point,
    (rx, ry): (f64, f64),
    turn: f64,
    (large, sweep): (bool, bool),
    to: Point,
    out: &mut Vec<Seg>,
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-6 || ry < 1e-6 || (from.x - to.x).hypot(from.y - to.y) < 1e-9 {
        return out.push(Seg::Line(to));
    }
    let (sin, cos) = (turn * PI / 180.).sin_cos();
    let (dx, dy) = ((from.x - to.x) / 2., (from.y - to.y) / 2.);
    let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let reach = (x / rx).powi(2) + (y / ry).powi(2);
    if reach > 1. {
        (rx, ry) = (rx * reach.sqrt(), ry * reach.sqrt());
    }
    let under = (rx * y).powi(2) + (ry * x).powi(2);
    let k = (((rx * ry).powi(2) - under) / under).max(0.).sqrt() * if large == sweep { -1. } else { 1. };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let mid = pt(cos * cx - sin * cy + (from.x + to.x) / 2., sin * cx + cos * cy + (from.y + to.y) / 2.);
    let angle = |px: f64, py: f64| ((py - cy) / ry).atan2((px - cx) / rx);
    let (start, end) = (angle(x, y), angle(-x, -y));
    let mut sweep_by = end - start;
    if sweep && sweep_by < 0. {
        sweep_by += 2. * PI;
    } else if !sweep && sweep_by > 0. {
        sweep_by -= 2. * PI;
    }
    let steps = (sweep_by.abs() / (PI / 2.) - 1e-9).ceil().max(1.) as usize;
    let step = sweep_by / steps as f64;
    let handle = 4. / 3. * (step / 4.).tan();
    let place = |ux: f64, uy: f64| {
        let (ex, ey) = (ux * rx, uy * ry);
        pt(cos * ex - sin * ey + mid.x, sin * ex + cos * ey + mid.y)
    };
    for n in 0..steps {
        let (a, b) = (start + step * n as f64, start + step * (n + 1) as f64);
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        let last = n + 1 == steps;
        out.push(Seg::Cubic(
            place(ca - handle * sa, sa + handle * ca),
            place(cb + handle * sb, sb - handle * cb),
            if last { to } else { place(cb, sb) },
        ));
    }
}

/// A device's model as shapes, in the light or the dark.
pub(crate) fn model_items(look: Look, theme: Theme) -> Vec<Item> {
    poly_items(&model(look, Detail::High).polys, theme)
}

pub(crate) fn poly_items(polys: &[nexmap_art::Poly], theme: Theme) -> Vec<Item> {
    let one = |poly: &nexmap_art::Poly| {
        let points: Vec<Point> = poly.points.iter().map(|p| pt(p[0].into(), p[1].into())).collect();
        let mut paint = Paint::default();
        if poly.fill {
            paint.fill = Some((theme.fill(poly.material, poly.shade), f64::from(poly.opacity)));
        }
        if let Some(ink) = theme.line(poly.line) {
            paint = paint.edge(ink, 1.2);
        }
        (paint != Paint::default()).then(|| Item::polygon(&points, paint))
    };
    polys.iter().filter_map(one).collect()
}

fn on_sheet(
    design: &Design,
    sheet: &Sheet,
    options: &PlanOptions,
    pictures: &BTreeMap<Id, Option<Own>>,
) -> Drawing {
    let dark = options.ground.is_some_and(|g| crate::colour::lightness(g) < 0.5);
    let page = options.ground.unwrap_or(WHITE);
    let ink = if dark { [0xec; 3] } else { INK };
    let mut pen = Pen {
        design,
        sheet,
        arranged: options.arranged,
        theme: if dark { Theme::Dark } else { Theme::Light },
        page,
        ink,
        muted: if dark { [0x9a; 3] } else { MUTED },
        edge: if dark { [0x33; 3] } else { EDGE },
        spark: if dark { [0x4f, 0x8c, 0xff] } else { SPARK },
        pictures,
        items: Vec::new(),
        models: BTreeMap::new(),
    };
    pen.draw();
    let theme = pen.theme;
    let symbols = pen.models.iter().map(|(name, look)| (*name, Rc::new(model_items(*look, theme)))).collect();
    let (w, h) = (f64::from(sheet.size.0), f64::from(sheet.size.1));
    // Names under the last machines may reach a little past the edge.
    let view = Rect { x: -PADDING, y: -PADDING, width: w + 2. * PADDING + 12., height: h + 2. * PADDING };
    let title = design.document.as_ref().map(|d| d.project.name.clone());
    let mut out = Drawing {
        title: title.unwrap_or_default(),
        view,
        ground: options.ground,
        symbols,
        items: pen.items,
        ..Drawing::default()
    };
    if !options.addresses {
        out.hide_addresses();
    }
    out
}

/// The plan as one drawing.
pub fn draw(document: &Document, options: &PlanOptions) -> Drawing {
    let document = &*addressed(document, options);
    let design = read(document, options);
    let sheet = lay(&design, options.arranged, PAGE);
    let pictures = own_pictures(document, options.ground.unwrap_or(WHITE));
    on_sheet(&design, &sheet, options, &pictures)
}

/// The design without its addresses, where they are left out.
fn addressed<'a>(document: &'a Document, options: &PlanOptions) -> Cow<'a, Document> {
    if options.addresses { Cow::Borrowed(document) } else { Cow::Owned(unaddressed(document)) }
}

/// Without names nothing says whose it is, the name of the file neither.
fn stem(document: &Document, options: &PlanOptions) -> String {
    if options.names { format!("{} services", document.project.name) } else { "Services".into() }
}

fn signed(document: &Document, options: &PlanOptions) -> Drawing {
    let mut drawing = draw(document, options);
    if options.names {
        logo::sign(&mut drawing, document);
    }
    drawing
}

pub fn svg(document: &Document, options: &PlanOptions) -> Export {
    Export {
        file_name: names::file_name(&stem(document, options), "svg"),
        media_type: "image/svg+xml",
        bytes: svg::write(&signed(document, options), Fonts::Embedded).into_bytes(),
        notes: Vec::new(),
    }
}

/// The plan as a PNG, `scale` pixels to a unit of the drawing.
pub fn png(document: &Document, options: &PlanOptions, scale: f64) -> Result<Export, ExportError> {
    let (bytes, plan) = raster::png(&signed(document, options), scale)?;
    Ok(Export {
        file_name: names::file_name(&stem(document, options), "png"),
        media_type: "image/png",
        bytes,
        notes: plan.note(scale).into_iter().collect(),
    })
}

/// Puts a drawing on a page, as large as it goes. Returns how large that is.
fn place(drawing: &Drawing, page: &mut Drawing, body: Rect) -> f64 {
    let k = fits(drawing, body);
    let at = Affine::place(
        body.x + (body.width - drawing.view.width * k) / 2. - drawing.view.x * k,
        body.y - drawing.view.y * k,
        k,
    );
    page.symbols.extend(drawing.symbols.clone());
    page.push(Item::placed(at, None, drawing.items.clone()));
    k
}

fn fits(drawing: &Drawing, body: Rect) -> f64 {
    (body.width / drawing.view.width).min(body.height / drawing.view.height).min(0.75)
}

fn pages(document: &Document, options: &PlanOptions) -> Vec<Drawing> {
    let options = &PlanOptions { ground: Some(WHITE), ..options.clone() };
    let document = &*addressed(document, options);
    let design = read(document, options);
    let pictures = own_pictures(document, WHITE);
    let head = if options.names { Head::of(document) } else { Head::default() };
    let sides = [true, false].map(|landscape| Page { paper: options.paper, landscape });
    let room = |page: Page| {
        let body = page.body();
        (body, (body.width as f32, body.height as f32))
    };
    // Whichever way round reads better.
    let best = |make: &dyn Fn((f32, f32)) -> Sheet| {
        let made = sides.map(|page| {
            let (body, size) = room(page);
            let drawing = on_sheet(&design, &make(size), options, &pictures);
            (fits(&drawing, body), page, drawing)
        });
        let [wide, high] = made;
        if high.0 > wide.0 * 1.02 { high } else { wide }
    };
    let mut out = Vec::new();
    let add = |out: &mut Vec<Drawing>, title: &str, page: Page, drawing: &Drawing| {
        let mut sheet = sheet::blank(page);
        sheet::heading(&mut sheet, title, &head);
        place(drawing, &mut sheet, page.body());
        out.push(sheet);
    };
    let whole = best(&|size| lay(&design, options.arranged, size));
    add(&mut out, "What runs where", whole.1, &whole.2);
    if whole.0 * NAME < READABLE {
        // Machines by place, as many to a page as can be read there.
        let mut places: Vec<(usize, Vec<usize>)> = Vec::new();
        for (i, thing) in design.things.iter().enumerate() {
            if matches!(thing.is, Is::Machine(_)) && !design.children(i).is_empty() {
                match places.iter_mut().find(|(place, _)| *place == thing.place) {
                    Some((_, all)) => all.push(i),
                    None => places.push((thing.place, vec![i])),
                }
            }
        }
        for (place, machines) in places {
            let name = design.places.get(place).filter(|p| !p.is_empty());
            let title = name.map_or("What runs where".to_owned(), |p| names::short(p, 80));
            let mut next = vec![machines];
            while let Some(some) = next.pop() {
                if out.len() >= MOST_PAGES {
                    break;
                }
                let made = best(&|size| lay_some(&design, size, &some, false));
                if made.0 * NAME < READABLE && some.len() > 1 {
                    let (a, b) = some.split_at(some.len().div_ceil(2));
                    next.extend([b.to_vec(), a.to_vec()]);
                    continue;
                }
                add(&mut out, &title, made.1, &made.2);
            }
        }
    }
    if options.names && !document.services.is_empty() {
        let mut flow =
            Flow::new(Page { paper: options.paper, landscape: true }, "What is written down", &head);
        flow.section("Services", "Where each runs, what it answers on, and who looks after it.");
        let columns: Vec<Column> = COLUMNS
            .iter()
            .map(|(title, mono)| if *mono { Column::mono(title) } else { Column::text(title) })
            .collect();
        let rows: Vec<Vec<Cell>> =
            list(document).into_iter().map(|r| r.into_iter().map(Cell::from).collect()).collect();
        flow.table(&columns, &rows);
        let (back, about) = after_a_power_cut(document);
        if back.len() > 1 {
            let words = "What others wait for comes first, and nothing before what it needs.";
            let about = about.map_or(words.to_owned(), |about| format!("{words} {about}"));
            flow.section("What to start first after a power cut", &about);
            let rows: Vec<Vec<Cell>> =
                back.into_iter().map(|r| r.into_iter().map(Cell::from).collect()).collect();
            flow.table(&[Column::mono("Order"), Column::text("Start"), Column::text("On")], &rows);
        }
        out.extend(flow.pages);
    }
    let stamp = Stamp {
        date: options.date.clone(),
        author: if options.names { options.author.clone() } else { String::new() },
    };
    sheet::number(&mut out, &stamp, &head, 0);
    if !options.addresses {
        out.iter_mut().for_each(Drawing::hide_addresses);
    }
    out
}

/// The plan as a PDF: all of it on the first page, then what could not be read there, and a
/// list of what is written down.
pub fn pdf(document: &Document, options: &PlanOptions) -> Export {
    let title = stem(document, options);
    Export {
        file_name: names::file_name(&title, "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages(document, options), &pdf::Meta { title: &title, true_size: false }),
        notes: Vec::new(),
    }
}

/// The first page of the PDF as a picture of `pixels` along its longer side, its share of
/// width to height, and how many pages there are.
pub fn preview(
    document: &Document,
    options: &PlanOptions,
    pixels: f64,
) -> Result<(Vec<u8>, f64, usize), ExportError> {
    let pages = pages(document, options);
    let Some(page) = pages.first() else { return Err(ExportError::Drawing) };
    let (width, height) = (page.view.width, page.view.height);
    let (picture, _) = raster::png(page, pixels / width.max(height).max(1.))?;
    Ok((picture, width / height, pages.len()))
}

// ---- lists --------------------------------------------------------------------------

/// The columns of the list on paper, and whether each is set in mono.
pub(crate) const COLUMNS: [(&str, bool); 8] = [
    ("Service", false),
    ("What it is", false),
    ("Runs on", false),
    ("Address", true),
    ("Ports", true),
    ("Needs", false),
    ("Looked after by", false),
    ("Backed up", false),
];

fn port(port: &nexmap_model::ServicePort) -> Option<String> {
    let mut out = port.port?.to_string();
    if let Some(last) = port.to {
        out += &format!("-{last}");
    }
    if port.protocol.as_ref().is_some_and(|p| *p != nexmap_model::Protocol::Tcp) {
        out += &format!("/{}", port.protocol.as_ref().map_or("", |p| p.as_str()));
    }
    Some(out)
}

struct Names<'a> {
    document: &'a Document,
    running: Running<'a>,
    /// How many services have each name.
    shared: HashMap<&'a str, usize>,
    /// Names that nobody has explained yet are given as they are, for a list that is read back.
    bare: bool,
}

impl<'a> Names<'a> {
    fn new(document: &'a Document) -> Self {
        let mut shared = HashMap::new();
        document.services.iter().for_each(|s| *shared.entry(s.name.as_str()).or_default() += 1);
        Self { document, running: Running::new(document), shared, bare: false }
    }

    /// Its name, and where it runs when another has the same name.
    fn name(&self, service: &Service) -> String {
        let on = self.running.way_down(&service.id).into_iter().next().map(|t| self.plain(t));
        match on.filter(|on| !on.is_empty() && self.shared.get(service.name.as_str()) > Some(&1)) {
            Some(on) => format!("{} on {on}", service.name),
            None => service.name.clone(),
        }
    }

    fn of(&self, target: &Target) -> String {
        let service = target.service_id().and_then(|id| self.document.services.get(id.as_str()));
        service.map_or_else(|| self.plain(target), |s| self.name(s))
    }

    fn plain(&self, target: &Target) -> String {
        let d = self.document;
        match &target.kind {
            TargetKind::Internet => "The internet".into(),
            TargetKind::Service => target
                .service_id()
                .and_then(|id| d.services.get(id.as_str()))
                .map_or_else(String::new, |s| s.name.clone()),
            TargetKind::Device => target
                .device_id()
                .and_then(|id| d.devices.get(id.as_str()))
                .map_or_else(String::new, |v| nexmap_engine::topology::display_name(v).to_owned()),
            TargetKind::Other(_) => String::new(),
        }
    }

    fn all(&self, targets: &[Target]) -> String {
        let named: Vec<String> = targets.iter().map(|t| self.of(t)).filter(|n| !n.is_empty()).collect();
        named.join(", ")
    }

    /// "Host 2 › apps-1 › Docker"
    fn place(&self, service: &Service) -> String {
        let way = self.running.way_down(&service.id);
        let names: Vec<String> =
            way.into_iter().rev().map(|t| self.plain(t)).filter(|n| !n.is_empty()).collect();
        match service.open_place() {
            Some(name) if names.is_empty() => self.open(name),
            _ => names.join(" › "),
        }
    }

    /// A name that nobody has explained yet. A list that is read back has it as it was.
    fn open(&self, name: &str) -> String {
        if self.bare { name.to_owned() } else { format!("“{name}”, not known yet") }
    }

    fn address(&self, service: &Service) -> String {
        let own = |s: &Service| s.address.clone().filter(|a| !a.trim().is_empty());
        own(service)
            .or_else(|| {
                let way = self.running.way_down(&service.id);
                way.into_iter().find_map(|t| match t.kind {
                    TargetKind::Service => own(self.document.services.get(t.service_id()?.as_str())?),
                    TargetKind::Device => {
                        self.document.devices.get(t.device_id()?.as_str())?.management_ip.clone()
                    }
                    _ => None,
                })
            })
            .unwrap_or_default()
    }

    fn needs(&self, service: &Service) -> String {
        self.wanted(&service.needs, false)
    }

    /// What it does better with, and goes on without.
    fn better(&self, service: &Service) -> String {
        self.wanted(&service.needs, true)
    }

    /// What is needed, without what is only a suggestion of ours. What is not in the design any
    /// more is named as missing.
    fn wanted(&self, needs: &[nexmap_model::Need], optional: bool) -> String {
        let one = |need: &nexmap_model::Need| {
            let names: Vec<String> =
                need.any_of.iter().map(|t| self.of(t)).filter(|n| !n.is_empty()).collect();
            match (names.is_empty(), need.open_name()) {
                (true, Some(name)) => self.open(name),
                (true, None) => format!("{} (missing)", purpose_of(need, self.document)),
                (false, _) => need_words(&names, need.at_least.unwrap_or(1)),
            }
        };
        let own = needs.iter().filter(|n| n.is_optional() == optional && n.suggested != Some(true));
        need_list(&own.map(one).collect::<Vec<_>>())
    }

    /// Where else it can run, when the first machine is gone.
    fn moves_to(&self, service: &Service) -> String {
        self.all(service.runs_on.get(1..).unwrap_or_default())
    }

    fn keepers(&self, service: &Service) -> String {
        let people = service.keepers.iter().filter_map(|k| self.document.people.get(k.as_str()));
        people.map(|p| p.name.clone()).collect::<Vec<_>>().join(", ")
    }

    fn users(&self, service: &Service) -> String {
        let uses = |needs: &[nexmap_model::Need]| {
            needs.iter().flat_map(|n| &n.any_of).any(|t| t.service_id() == Some(&service.id))
        };
        let people = self.document.people.iter().filter(|p| uses(&p.needs)).map(|p| p.name.clone());
        people.collect::<Vec<_>>().join(", ")
    }

    fn backup(&self, service: &Service) -> String {
        let said = service.backup.clone().unwrap_or_default();
        let by = self.all(&service.backup_to);
        match (by.is_empty(), said.trim().is_empty()) {
            (false, false) => format!("{by}: {said}"),
            (false, true) => by,
            _ => said,
        }
    }
}

fn what(service: &Service) -> String {
    match service.kind.as_deref() {
        Some(kind) => find(kind).map_or(kind, |k| k.name).to_owned(),
        None => String::new(),
    }
}

/// Every service with what is most worth knowing of it, for a page.
pub(crate) fn list(document: &Document) -> Vec<Vec<String>> {
    let names = Names::new(document);
    let ports = |s: &Service| s.ports.iter().filter_map(port).collect::<Vec<_>>().join(", ");
    document
        .services
        .iter()
        .map(|s| {
            vec![
                s.name.clone(),
                what(s),
                names.place(s),
                names.address(s),
                ports(s),
                match (names.needs(s), names.better(s)) {
                    (needs, better) if better.is_empty() => needs,
                    (needs, better) if needs.is_empty() => format!("Goes on without {better}"),
                    (needs, better) => format!("{needs}. Goes on without {better}"),
                },
                names.keepers(s),
                names.backup(s),
            ]
        })
        .collect()
}

/// From where each service is reached, where anybody has said so.
pub(crate) fn reached(document: &Document) -> Vec<Vec<String>> {
    let names = Names::new(document);
    let rows = document.services.iter().filter(|s| s.reach.is_some() || s.public_name.is_some()).map(|s| {
        let from = match &s.reach {
            Some(nexmap_model::Reach::Open) => "The internet",
            Some(nexmap_model::Reach::Inside) => "Only inside",
            _ => "Not written down",
        };
        let through = s.through_id.as_ref().and_then(|id| document.services.get(id.as_str()));
        let through = through.map(|t| names.name(t)).unwrap_or_default();
        vec![names.name(s), s.public_name.clone().unwrap_or_default(), from.to_owned(), through]
    });
    rows.collect()
}

/// What somebody has to know to look after each service, where any of it is written down.
pub(crate) fn care(document: &Document) -> Vec<Vec<String>> {
    let names = Names::new(document);
    let own = |text: &Option<String>| text.clone().unwrap_or_default();
    let rows = document.services.iter().map(|s| {
        let data = match (names.all(&s.data_on), own(&s.data)) {
            (on, data) if on.is_empty() => data,
            (on, data) if data.trim().is_empty() => on,
            (on, data) => format!("{on}: {data}"),
        };
        vec![names.name(s), data, names.backup(s), own(&s.start), own(&s.notes)]
    });
    rows.filter(|r| r[1..].iter().any(|t| !t.trim().is_empty())).collect()
}

/// Who uses what.
pub(crate) fn people(document: &Document) -> Vec<Vec<String>> {
    let names = Names::new(document);
    let rows = document.people.iter().map(|p| {
        let uses: Vec<Target> = {
            let own = p.needs.iter().filter(|n| n.suggested != Some(true));
            own.flat_map(|n| n.any_of.iter().cloned()).collect()
        };
        let many = p.size.map_or_else(String::new, |n| n.to_string());
        let gone = p.needs.iter().filter(|n| n.any_of.is_empty() && n.suggested != Some(true));
        let gone: Vec<String> = gone.map(|n| purpose_of(n, document)).collect();
        vec![p.name.clone(), many, names.all(&uses), gone.join(", ")]
    });
    rows.filter(|r| !r[2].is_empty() || !r[3].is_empty()).collect()
}

/// What can run in another place too, and where.
pub(crate) fn moves(document: &Document) -> Vec<Vec<String>> {
    let names = Names::new(document);
    let all = document.services.iter().map(|s| vec![names.name(s), names.place(s), names.moves_to(s)]);
    all.filter(|r| !r[2].is_empty()).collect()
}

/// Everything to start again once the power is back, in its order, and what each is on.
/// With what has to be started together, because one needs the other.
pub(crate) fn after_a_power_cut(document: &Document) -> (Vec<Vec<String>>, Option<String>) {
    let design = Design::new(document);
    let Some(ask) = Ask::new(&design, &[Key::Mains]) else { return Default::default() };
    let row = |(n, at): (usize, usize)| {
        let on = design.runs_on(at);
        let on = if on == at { String::new() } else { design.things[on].name.to_string() };
        vec![(n + 1).to_string(), design.things[at].name.to_string(), on]
    };
    let about: Vec<String> = [ask.wish_words(&design), ask.circle_words(&design), ask.left_words(&design)]
        .into_iter()
        .flatten()
        .collect();
    let rows = ask.back(&design).into_iter().enumerate().map(row).collect();
    (rows, (!about.is_empty()).then(|| about.join(" ")))
}

/// What takes the most with it, the worst first, with the parts that the network falls into, how many more take something
/// with them, what to say of what is only planned, and what all of it takes for granted.
pub(crate) fn heaviest(
    document: &Document,
    (design, weights): (&Design, &Weights),
    most: usize,
) -> (Vec<Vec<String>>, usize, Planned, Option<String>) {
    let names = Names::new(document);
    let named = |thing: usize| match design.things[thing].key.target() {
        Some(target) => names.of(&target),
        None => design.things[thing].name.to_string(),
    };
    let rows = weights.all.iter().filter(|own| is_many(own));
    let parts = |own: &Carries| {
        let ask = Ask::new(design, &[design.things[own.thing].key.clone()]);
        ask.and_then(|ask| ask.falls.detail(named)).unwrap_or_default()
    };
    // Where nobody's use is written down, or nobody is in the design, nobody knows who notices.
    let is_said = design.users_said().0 > 0;
    let row = |own: &Carries| {
        vec![
            named(own.thing),
            own.services.to_string(),
            if is_said || own.people > 0 { own.people.to_string() } else { "Not said".into() },
            own.dark.to_string(),
            own.lost.to_string(),
            parts(own),
        ]
    };
    let more = rows.clone().count().saturating_sub(most);
    (rows.take(most).map(row).collect(), more, design.net.planned, design.granted_words())
}

/// Every service with everything that is written down about it, for a spreadsheet.
pub fn table(document: &Document) -> Export {
    let titles = [
        "name",
        "kind",
        "runs_on",
        "address",
        "ports",
        "network",
        "subnet",
        "needs",
        "used_by",
        "looked_after_by",
        "data",
        "data_on",
        "backup",
        "backup_to",
        "how_to_start",
        "start_again",
        "priority",
        "version",
        "image",
        "compose_project",
        "container",
        "status",
        "notes",
        "better_with",
        "can_move_to",
    ];
    let names = Names { bare: true, ..Names::new(document) };
    let own = |text: &Option<String>| text.clone().unwrap_or_default();
    let ports = |s: &Service| {
        let one = |p: &nexmap_model::ServicePort| {
            let what = p.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
            Some(what.map_or(port(p)?, |what| format!("{} {what}", port(p).unwrap_or_default())))
        };
        s.ports.iter().filter_map(one).collect::<Vec<_>>().join("; ")
    };
    let subnet = |s: &Service| {
        let subnet = s.subnet_id.as_ref().and_then(|id| document.subnets.get(id.as_str()));
        subnet.map(|n| n.cidr.clone()).unwrap_or_default()
    };
    let rows: Vec<Vec<String>> = document
        .services
        .iter()
        .map(|s| {
            vec![
                s.name.clone(),
                what(s),
                names.place(s),
                names.address(s),
                ports(s),
                own(&s.network),
                subnet(s),
                names.needs(s),
                names.users(s),
                names.keepers(s),
                own(&s.data),
                names.all(&s.data_on),
                own(&s.backup),
                names.all(&s.backup_to),
                own(&s.start),
                s.start_order.as_ref().map_or(String::new(), |o| o.as_str().to_owned()),
                own(&s.priority),
                own(&s.version),
                own(&s.image),
                own(&s.project),
                own(&s.container),
                s.status.as_ref().map_or("", |s| s.as_str()).to_owned(),
                own(&s.notes),
                names.better(s),
                names.moves_to(s),
            ]
        })
        .collect();
    csv::list(document, "services", &titles, &rows)
}

#[cfg(test)]
mod tests {
    use nexmap_running::examples;

    use super::*;

    fn words(drawing: &Drawing) -> Vec<String> {
        let mut out = Vec::new();
        drawing.each_text(&mut |t| out.push(t.text.clone()));
        out
    }

    #[test]
    fn everything_on_the_plan_is_in_the_picture() {
        let document = examples::office();
        for arranged in [Arranged::ByMachine, Arranged::ByNeed] {
            let said = words(&draw(&document, &PlanOptions { arranged, ..Default::default() }));
            for service in
                document.services.iter().filter(|s| !["docker", "proxmox-ve"].contains(&what_slug(s)))
            {
                let hosts = ["linux-server", "windows-server", "opnsense", "truenas"];
                if hosts.contains(&what_slug(service)) {
                    continue;
                }
                assert!(said.contains(&service.name), "{} {arranged:?}", service.name);
            }
        }
        let made = svg(&document, &PlanOptions::default());
        assert!(String::from_utf8(made.bytes).unwrap().contains("PostgreSQL"));
        assert_eq!(made.file_name, "Quay Street 9 services.svg");
    }

    fn what_slug(service: &Service) -> &str {
        service.kind.as_deref().unwrap_or_default()
    }

    #[test]
    fn without_names_nothing_says_whose_it_is() {
        let mut document = examples::office();
        document.project.description = "Secret plans".into();
        for arranged in [Arranged::ByMachine, Arranged::ByNeed] {
            let options =
                PlanOptions { arranged, names: false, author: "Robin".into(), ..Default::default() };
            let mut all = vec![draw(&document, &options)];
            all.extend(pages(&document, &options));
            let said: Vec<String> =
                all.iter().flat_map(|d| words(d).into_iter().chain([d.title.clone()])).collect();
            let kinds: Vec<&str> = nexmap_services::all().iter().map(|k| k.name).collect();
            let secret = |t: &String| {
                let names =
                    document.services.iter().map(|s| &s.name).chain(document.people.iter().map(|p| &p.name));
                let names = names.chain(document.devices.iter().map(|d| &d.name));
                let names = names.chain(document.locations.iter().map(|l| &l.name));
                names.filter(|n| !kinds.contains(&n.as_str())).any(|n| t.contains(n.as_str()))
                    || t.contains("10.20.")
                    || t.contains("Quay")
                    || t.contains("Robin")
            };
            // Words for what a device is may be a device's name too.
            let plain = [
                "Printer",
                "Switch",
                "Firewall",
                "Laptop",
                "Camera",
                "IP Phone",
                "Person",
                "Team",
                "Mail and",
                "Websites and",
                "Accounts and",
                "WHERE IT",
            ];
            let told: Vec<&String> = said
                .iter()
                .filter(|t| {
                    secret(t) && !kinds.contains(&t.as_str()) && !plain.iter().any(|p| t.starts_with(p))
                })
                .collect();
            assert!(told.is_empty(), "{told:?}");
            let text = pdf(&document, &options);
            assert_eq!(text.file_name, "Services.pdf");
        }
    }

    /// Whoever stands in front of dark machines has the order on paper, and not only in the program.
    #[test]
    fn the_plan_on_paper_says_what_to_start_first() {
        let document = examples::home();
        let (back, _) = after_a_power_cut(&document);
        assert!(back.len() > 2);
        let all: Vec<String> = pages(&document, &PlanOptions::default()).iter().flat_map(words).collect();
        let title =
            all.iter().position(|w| w == "What to start first after a power cut").expect("it is there");
        let mut after = all[title..].iter();
        for row in back.iter().take(3) {
            assert!(after.any(|w| *w == row[1]), "{row:?}");
        }
        let bare = PlanOptions { names: false, ..PlanOptions::default() };
        let all: Vec<String> = pages(&document, &bare).iter().flat_map(words).collect();
        assert!(!all.iter().any(|w| w.contains("start first")));
    }

    #[test]
    fn a_large_design_gets_pages_that_can_be_read() {
        let document = examples::large(60, 540);
        let made = pages(&document, &PlanOptions::default());
        assert!(made.len() > 4, "{}", made.len());
        assert!(pdf(&document, &PlanOptions::default()).bytes.starts_with(b"%PDF"));
        let small = pages(&examples::home(), &PlanOptions::default());
        assert!(small.len() <= 3);
        assert_eq!(pages(&Document::new("Empty"), &PlanOptions::default()).len(), 1);
    }

    #[test]
    fn the_list_has_every_service_and_runs_nothing() {
        let mut document = examples::office();
        let id = document.services.at(20).unwrap().id.clone();
        document.services.update(id.as_str(), |s| s.name = "=cmd()".into());
        let text = String::from_utf8(table(&document).bytes).unwrap();
        assert!(text.lines().count() > document.services.len());
        assert!(text.contains("'=cmd()"));
        assert!(
            text.contains("Host 2 › Proxmox VE › apps-1 › Docker")
                && text.contains("DNS on dc-1 or DNS on dc-2")
                && text.contains("PostgreSQL, Redis"),
            "{text}"
        );
    }

    #[test]
    fn an_arc_ends_where_it_should_and_stays_round() {
        let circle = [
            Cmd::Move([14., 12.]),
            Cmd::Arc { radii: [2., 2.], rotation: 0., large: true, sweep: false, to: [10., 12.] },
        ];
        let made = segs(&circle);
        for seg in &made[1..] {
            let Seg::Cubic(_, _, to) = seg else { panic!("{seg:?}") };
            assert!(((to.x - 12.).hypot(to.y - 12.) - 2.).abs() < 1e-6);
        }
        assert_eq!(
            made.last(),
            Some(&match made.last() {
                Some(Seg::Cubic(a, b, _)) => Seg::Cubic(*a, *b, pt(10., 12.)),
                _ => panic!(),
            })
        );
    }

    #[test]
    #[ignore = "writes pictures to the folder in PAGES_TO"]
    fn draw_the_plan() {
        let Ok(folder) = std::env::var("PAGES_TO") else { return };
        let write = |name: &str, drawing: &Drawing, scale: f64| {
            let (bytes, _) = raster::png(drawing, scale).unwrap();
            std::fs::write(format!("{folder}/{name}.png"), bytes).unwrap();
        };
        for (name, document) in [("office", examples::office()), ("home", examples::home())] {
            let machine = PlanOptions::default();
            write(&format!("{name}-machine"), &draw(&document, &machine), 1.4);
            let need = PlanOptions { arranged: Arranged::ByNeed, ground: Some([15; 3]), ..machine.clone() };
            write(&format!("{name}-need-dark"), &draw(&document, &need), 1.4);
            let bare = PlanOptions { names: false, ..machine.clone() };
            write(&format!("{name}-bare"), &draw(&document, &bare), 1.4);
            for (n, page) in pages(&document, &machine).iter().enumerate() {
                write(&format!("{name}-page-{n}"), page, 1.6);
            }
        }
        for (n, page) in pages(&examples::large(60, 540), &PlanOptions::default()).iter().enumerate().take(4)
        {
            write(&format!("large-page-{n}"), page, 1.6);
        }
    }
}
