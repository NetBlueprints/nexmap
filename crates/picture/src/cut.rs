//! Only a part of a picture, with nothing left of the rest. A plan that shows one floor of a page
//! still has the whole page behind it, and that has names and addresses on it. What is given to
//! others is cut here first: pixels are cut, and of a drawing every line and area ends where the
//! part does. A drawing with something in it that cannot be cut becomes a picture of the part.

use std::{collections::HashMap, fmt::Write as _, sync::Arc};

use base64::Engine as _;
use image::{DynamicImage, ImageFormat, RgbaImage};
use resvg::{
    tiny_skia::{self, Path, PathSegment, Point as Dot, Transform},
    usvg::{self, Fill, Group, ImageKind, Node, Paint, PaintOrder, Stroke},
};

use crate::{LARGE, LONGEST, Lying, Made, PictureError, ROOM, STANDARD, cost, keep, lying, open_svg};

/// What is wanted of a picture: a rectangle, by its corners from the top left on, counted in
/// widths of the picture in both directions, as only that is known to all. It may lie turned, and reach over the edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub corners: [[f64; 2]; 4],
}

/// Where what was cut lies in the part, counted so that this is from zero to one. It is all of it,
/// unless the picture ends before that. It lies as the part did, so it is not turned there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

type P = [f64; 2];

impl Part {
    pub(crate) fn is_sound(&self) -> bool {
        self.corners.iter().flatten().all(|n| n.is_finite() && n.abs() < 1e9)
    }

    /// How large it is for a picture of this size.
    fn size(&self, (width, _): (f64, f64)) -> (f64, f64) {
        let [a, b, _, d] = self.corners;
        let long = |a: P, b: P| (b[0] - a[0]).hypot(b[1] - a[1]) * width;
        (long(a, b), long(a, d))
    }

    /// From a point of a picture of this size to one of the part, where its first corner is zero.
    fn onto(&self, size: (f64, f64)) -> Option<Transform> {
        let [a, b, _, d] = self.corners.map(|[x, y]| [x * size.0, y * size.0]);
        let (wide, high) = self.size(size);
        let ([p, q], [r, s]) = ([b[0] - a[0], b[1] - a[1]], [d[0] - a[0], d[1] - a[1]]);
        let area = p * s - q * r;
        if !(area.abs() > 1e-9 && wide > 0. && high > 0.) {
            return None;
        }
        let (sx, kx) = (s / area * wide, -r / area * wide);
        let (ky, sy) = (-q / area * high, p / area * high);
        let (tx, ty) = (-a[0] * sx - a[1] * kx, -a[0] * ky - a[1] * sy);
        let [sx, ky, kx, sy, tx, ty] = [sx, ky, kx, sy, tx, ty].map(|n| n as f32);
        Some(Transform::from_row(sx, ky, kx, sy, tx, ty))
    }

    /// What of the picture is in it, for a picture of this size.
    fn within(&self, (width, height): (f64, f64)) -> Vec<P> {
        let corners = self.corners.map(|[x, y]| [x * width, y * width]);
        Region::of(&corners)
            .map(|region| region.area(&[[0., 0.], [width, 0.], [width, height], [0., height]]))
            .unwrap_or_default()
    }

    /// Whether it has no size.
    fn is_empty(&self) -> bool {
        !self.is_sound() || self.onto((1., 1.)).is_none()
    }
}

/// The rectangle round some points. `None` when there is no area in it.
fn spread(points: &[P]) -> Option<[f64; 4]> {
    let round = points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, b], [x, y]| {
        [l.min(*x), t.min(*y), r.max(*x), b.max(*y)]
    });
    (round[2] - round[0] > 1e-9 && round[3] - round[1] > 1e-9).then_some(round)
}

/// One side of a straight line: the points where `x * p + y * q` is at most `far`. `p` and `q`
/// together are one long.
#[derive(Clone, Copy, Debug)]
struct Side {
    p: f64,
    q: f64,
    far: f64,
}

impl Side {
    /// How far a point is on the wrong side.
    fn over(&self, [x, y]: P) -> f64 {
        x * self.p + y * self.q - self.far
    }
}

/// An area with no dents in it: what is on the right side of all of its lines.
#[derive(Clone, Debug)]
struct Region(Vec<Side>);

impl Region {
    /// Round some corners that follow each other, whichever way.
    fn of(corners: &[P]) -> Option<Self> {
        let turn: f64 = sides_of(corners).map(|([x, y], [u, v])| x * v - u * y).sum();
        let sides = sides_of(corners).filter_map(|([x, y], [u, v])| {
            let long = (u - x).hypot(v - y);
            let (p, q) = ((v - y) / long * turn.signum(), (x - u) / long * turn.signum());
            (long > 1e-12).then_some(Side { p, q, far: x * p + y * q })
        });
        (turn.abs() > 1e-12).then(|| Self(sides.collect()))
    }

    /// The same area, for points that `at` puts where they are.
    fn before(&self, at: Transform) -> Option<Self> {
        let [a, b, c, d, e, f] = [at.sx, at.ky, at.kx, at.sy, at.tx, at.ty].map(f64::from);
        let sides = self.0.iter().map(|side| {
            let (p, q) = (side.p * a + side.q * b, side.p * c + side.q * d);
            let long = p.hypot(q);
            let far = side.far - side.p * e - side.q * f;
            (long > 1e-12).then_some(Side { p: p / long, q: q / long, far: far / long })
        });
        sides.collect::<Option<_>>().map(Self)
    }

    fn wider(&self, by: f64) -> Self {
        Self(self.0.iter().map(|side| Side { far: side.far + by, ..*side }).collect())
    }

    fn and(&self, other: Self) -> Self {
        Self(self.0.iter().copied().chain(other.0).collect())
    }

    /// All of these points are within, and so is whatever is between them.
    fn holds(&self, points: &[P]) -> bool {
        self.0.iter().all(|side| points.iter().all(|p| side.over(*p) <= 0.))
    }

    /// All of these points are past one of the lines.
    fn misses(&self, points: &[P]) -> bool {
        self.0.iter().any(|side| points.iter().all(|p| side.over(*p) > 0.))
    }

    /// What of an area is within. It has the same inside as before there, however often it goes
    /// round and across itself. Curves stay curves where nothing of them is cut.
    fn cut(&self, start: P, steps: Vec<Step>, off: f64) -> (P, Vec<Step>) {
        let (mut begin, mut now) = (start, steps);
        for side in &self.0 {
            let mut next = Vec::with_capacity(now.len() + 4);
            let mut first = None;
            let last = now.last().map_or(begin, |step| step.to);
            let mut a = last;
            let ends = (last != begin).then_some(Step { to: begin, bend: None });
            let mut add = |a: P, step: Step| {
                let (from, to) = (side.over(a), side.over(step.to));
                let crossing = || between(a, step.to, from / (from - to));
                match (from <= 0., to <= 0.) {
                    (true, true) => {
                        first.get_or_insert(a);
                        next.push(step);
                    }
                    (true, false) => {
                        first.get_or_insert(a);
                        next.push(Step { to: crossing(), bend: None });
                    }
                    (false, true) => {
                        let enters = crossing();
                        if first.is_none() {
                            first = Some(enters);
                        } else {
                            next.push(Step { to: enters, bend: None });
                        }
                        next.push(step);
                    }
                    (false, false) => {}
                }
            };
            for step in ends.into_iter().chain(now) {
                match step.bend {
                    Some([b, c]) => {
                        let past = [a, b, c, step.to].iter().filter(|p| side.over(**p) > 0.).count();
                        if past == 0 || past == 4 {
                            add(a, step);
                        } else {
                            let mut from = a;
                            for to in step.corners(a, off) {
                                add(from, Step { to, bend: None });
                                from = to;
                            }
                        }
                    }
                    None => add(a, step),
                }
                a = step.to;
            }
            let Some(first) = first else { return (start, Vec::new()) };
            (begin, now) = (first, next);
        }
        (begin, now)
    }

    /// The same for an area with corners alone.
    fn area(&self, corners: &[P]) -> Vec<P> {
        let steps = corners[1..].iter().map(|to| Step { to: *to, bend: None }).collect();
        let (start, steps) = self.cut(corners[0], steps, 1.);
        if steps.is_empty() {
            return Vec::new();
        }
        let mut out = vec![start];
        for step in steps {
            if out.last() != Some(&step.to) {
                out.push(step.to);
            }
        }
        if out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        out
    }

    /// Which part of the way from one point to another is within.
    fn way(&self, a: P, b: P) -> Option<(f64, f64)> {
        let (mut begin, mut end) = (0f64, 1f64);
        for side in &self.0 {
            let (from, to) = (side.over(a), side.over(b));
            match (from <= 0., to <= 0.) {
                (true, true) => {}
                (false, false) => return None,
                (true, false) => end = end.min(from / (from - to)),
                (false, true) => begin = begin.max(from / (from - to)),
            }
        }
        (begin < end).then_some((begin, end))
    }
}

fn sides_of(corners: &[P]) -> impl Iterator<Item = (P, P)> {
    corners.iter().zip(corners.iter().cycle().skip(1)).map(|(a, b)| (*a, *b))
}

fn between(a: P, b: P, part: f64) -> P {
    [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]
}

/// Cuts a picture. The part begins and ends with whole pixels where it is made of them and lies
/// straight or turned by quarters.
pub(crate) fn cut(
    bytes: &[u8],
    format: Option<ImageFormat>,
    part: &Part,
) -> Result<Option<(Made, Place)>, PictureError> {
    if part.is_empty() {
        return Ok(None);
    }
    Ok(Some(match format {
        Some(format) => {
            crate::pixels_of(bytes, format)?;
            let picture = crate::unpack(bytes, format)?;
            let size = (f64::from(picture.width()), f64::from(picture.height()));
            if spread(&part.within(size)).is_none() {
                return Ok(None);
            }
            let (cut, round) = lifted(picture, part, size)?;
            let photograph = format == ImageFormat::Jpeg;
            (keep(cut, photograph, false)?, placed_in(part.size(size), round))
        }
        None => {
            let tree = open_svg(bytes)?;
            let size = (f64::from(tree.size().width()), f64::from(tree.size().height()));
            let onto = part.onto(size).ok_or(PictureError::Damaged)?;
            let within: Vec<P> = part.within(size).into_iter().map(|p| moved(onto, p)).collect();
            let Some(round) = spread(&within) else { return Ok(None) };
            let [left, top, right, bottom] = round;
            let (width, height) = whole_wide(right - left, bottom - top);
            let made = match drawing(&tree, onto, &within, round) {
                Some(text)
                    if text.len() <= LARGE.max(bytes.len() * 2) && open_svg(text.as_bytes()).is_ok() =>
                {
                    Made { kind: "image/svg+xml", bytes: text.into_bytes(), width, height, notes: Vec::new() }
                }
                _ => seen(&tree, onto, round)?,
            };
            (made, placed_in(part.size(size), round))
        }
    }))
}

fn placed_in((width, height): (f64, f64), [left, top, right, bottom]: [f64; 4]) -> Place {
    Place { x: left / width, y: top / height, width: (right - left) / width, height: (bottom - top) / height }
}

/// The pixels of a part, turned as it lies, and the rectangle of it that they fill.
fn lifted(
    picture: DynamicImage,
    part: &Part,
    size: (f64, f64),
) -> Result<(DynamicImage, [f64; 4]), PictureError> {
    let damaged = PictureError::Damaged;
    let (within, onto) = (part.within(size), part.onto(size).ok_or(damaged.clone())?);
    let [a, b, ..] = part.corners;
    let turn = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees().rem_euclid(360.);
    let quarters = (turn / 90.).round();
    if (turn - quarters * 90.).abs() < 1e-4 {
        let (cut, [x, y]) = pixels(picture, &within)?;
        let (x, y) = (f64::from(x), f64::from(y));
        let (right, bottom) = (x + f64::from(cut.width()), y + f64::from(cut.height()));
        let round = [[x, y], [right, bottom]].map(|p| moved(onto, p));
        let round = spread(&round).ok_or(damaged)?;
        let cut = match quarters as u32 % 4 {
            1 => cut.rotate270(),
            2 => cut.rotate180(),
            3 => cut.rotate90(),
            _ => cut,
        };
        return Ok((cut, round));
    }
    let within: Vec<P> = within.into_iter().map(|p| moved(onto, p)).collect();
    let [left, top, right, bottom] = spread(&within).ok_or(damaged)?;
    let corner = moved(onto, [0., 0.]);
    let lying = Lying {
        turn: -turn,
        wide: size.0,
        x: corner[0] - left,
        y: corner[1] - top,
        width: (right - left).round().max(1.) as u32,
        height: (bottom - top).round().max(1.) as u32,
    };
    let round = [left, top, left + f64::from(lying.width), top + f64::from(lying.height)];
    let drawn = lying::pixels(&picture.into_rgba8(), &lying)?;
    let drawn = RgbaImage::from_raw(drawn.width, drawn.height, drawn.rgba).ok_or(PictureError::Damaged)?;
    Ok((DynamicImage::ImageRgba8(drawn), round))
}

/// The pixels that an area touches, and the first of them.
fn pixels(picture: DynamicImage, within: &[P]) -> Result<(DynamicImage, [u32; 2]), PictureError> {
    let [left, top, right, bottom] = spread(within).ok_or(PictureError::Damaged)?;
    // What is over by less than this is rounding.
    let first = |n: f64| (n + 1e-3).floor().max(0.) as u32;
    let last = |n: f64, most: u32| ((n - 1e-3).ceil().max(1.) as u32).min(most);
    let (x, y) = (first(left).min(picture.width() - 1), first(top).min(picture.height() - 1));
    let (w, h) = (last(right, picture.width()).max(x + 1) - x, last(bottom, picture.height()).max(y + 1) - y);
    let cut = picture.crop_imm(x, y, w, h);
    let region = Region::of(within).ok_or(PictureError::Damaged)?;
    // Where the part lies turned, there is something in the corners that is not in it.
    let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
    let straight = region.wider((right - left).max(bottom - top) * 1e-6).holds(&corners);
    if straight {
        return Ok((cut, [x, y]));
    }
    let mut cut: RgbaImage = cut.into_rgba8();
    for (i, j, pixel) in cut.enumerate_pixels_mut() {
        let (x, y) = (f64::from(x + i), f64::from(y + j));
        if region.misses(&[[x, y], [x + 1., y], [x + 1., y + 1.], [x, y + 1.]]) {
            *pixel = image::Rgba([0; 4]);
        }
    }
    Ok((DynamicImage::ImageRgba8(cut), [x, y]))
}

/// A drawing as pixels, only the part of it.
fn seen(
    tree: &usvg::Tree,
    onto: Transform,
    [left, top, right, bottom]: [f64; 4],
) -> Result<Made, PictureError> {
    let (width, height) = (right - left, bottom - top);
    let room = (ROOM / cost::layers(tree) / width / height).sqrt();
    let scale = (f64::from(LONGEST) / width.max(height)).min(room);
    let side = |n: f64| (n * scale).round().clamp(1., f64::from(LONGEST)) as u32;
    let (w, h) = (side(width), side(height));
    let (fx, fy) = (f64::from(w) / width, f64::from(h) / height);
    let mut drawn = tiny_skia::Pixmap::new(w, h).ok_or(PictureError::Damaged)?;
    let at = Transform::from_row(fx as f32, 0., 0., fy as f32, (-left * fx) as f32, (-top * fy) as f32);
    resvg::render(tree, at.pre_concat(onto), &mut drawn.as_mut());
    let drawn = RgbaImage::from_raw(w, h, drawn.take_demultiplied()).ok_or(PictureError::Damaged)?;
    keep(DynamicImage::ImageRgba8(drawn), false, false)
}

/// A drawing written anew with only what is within, which is counted as it lies `onto` the part.
/// `None` when there is something in it that is not for cutting: a mask, an effect, a drawing within
/// the drawing.
fn drawing(
    tree: &usvg::Tree,
    onto: Transform,
    within: &[P],
    [left, top, right, bottom]: [f64; 4],
) -> Option<String> {
    let (width, height) = (right - left, bottom - top);
    let mut cutter = Cutter {
        fine: width.max(height) / 200_000.,
        defs: String::new(),
        known: HashMap::new(),
        count: 0,
        painted: HashMap::new(),
    };
    let at = onto.post_translate(-left as f32, -top as f32);
    let moved: Vec<P> = within.iter().map(|[x, y]| [x - left, y - top]).collect();
    let mut out = String::new();
    cutter.group(tree.root(), at, &Region::of(&moved)?, &mut out)?;
    let defs = if cutter.defs.is_empty() { String::new() } else { format!("<defs>{}</defs>", cutter.defs) };
    let (wide, high) = whole_wide(width, height);
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="{high}" viewBox="0 0 {width} {height}">{defs}{out}</svg>"#
    ))
}

/// About the same size, and so many whole pixels wide: a design notes no parts of one, and it goes by
/// the width.
fn whole_wide(width: f64, height: f64) -> (f64, f64) {
    let wide = width.round().max(1.);
    (wide, height * wide / width)
}

struct Cutter {
    /// Steps smaller than this are not told apart, in units of the new drawing.
    fine: f64,
    defs: String,
    /// The names of clips, by what they say.
    known: HashMap<String, usize>,
    count: usize,
    /// The names of colours that run and of hatches, by where they are kept.
    painted: HashMap<*const u8, usize>,
}

impl Cutter {
    /// `at` is where the drawing lies that this group is in.
    fn group(&mut self, group: &Group, at: Transform, region: &Region, out: &mut String) -> Option<()> {
        for node in group.children() {
            match node {
                Node::Group(inner) => self.layer(inner, at, region, out)?,
                Node::Path(path) => self.path(path, at, region, out)?,
                Node::Text(text) => self.group(text.flattened(), at, region, out)?,
                Node::Image(image) => self.image(image, at, region, out)?,
            }
        }
        Some(())
    }

    fn layer(&mut self, group: &Group, at: Transform, region: &Region, out: &mut String) -> Option<()> {
        if group.mask().is_some()
            || !group.filters().is_empty()
            || group.blend_mode() != usvg::BlendMode::Normal
        {
            return None;
        }
        let mut inside = region.clone();
        let mut look = String::new();
        if let Some(clip) = group.clip_path() {
            let own = at.pre_concat(group.abs_transform());
            let Some((id, area)) = self.clip(clip, own, region)? else {
                // Nothing is seen through it.
                return Some(());
            };
            inside = region.and(area);
            let _ = write!(look, " clip-path=\"url(#c{id})\"");
        }
        let clear = group.opacity().get();
        if clear < 1. {
            let _ = write!(look, " opacity=\"{clear}\"");
        }
        let mut within = String::new();
        self.group(group, at, &inside, &mut within)?;
        if look.is_empty() {
            out.push_str(&within);
        } else if !within.is_empty() {
            let _ = write!(out, "<g{look}>{within}</g>");
        }
        Some(())
    }

    /// The name of a clip and the rectangle round what is seen through it, or that this is nothing.
    #[allow(clippy::option_option)]
    fn clip(
        &mut self,
        clip: &usvg::ClipPath,
        at: Transform,
        region: &Region,
    ) -> Option<Option<(usize, Region)>> {
        let (mut outer, mut region) = (String::new(), region.clone());
        if let Some(further) = clip.clip_path() {
            let Some((id, area)) = self.clip(further, at, &region)? else { return Some(None) };
            outer = format!(" clip-path=\"url(#c{id})\"");
            region = region.and(area);
        }
        let own = at.pre_concat(clip.transform());
        let mut text = String::new();
        let mut round: Vec<P> = Vec::new();
        self.clip_shapes(clip.root(), own, &region, &mut text, &mut round)?;
        if text.is_empty() {
            return Some(None);
        }
        let round = round.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, b], [x, y]| {
            [l.min(*x), t.min(*y), r.max(*x), b.max(*y)]
        });
        // Wide enough that what ends there ends out of sight.
        let more = self.fine * 100.;
        let [l, t, r, b] = [round[0] - more, round[1] - more, round[2] + more, round[3] + more];
        let area = Region::of(&[[l, t], [r, t], [r, b], [l, b]])?;
        let text = format!("{outer}>{text}</clipPath>");
        let next = self.count + 1;
        let id = *self.known.entry(text.clone()).or_insert(next);
        if id == next {
            self.count = next;
            let _ = write!(self.defs, "<clipPath id=\"c{id}\"{text}");
        }
        Some(Some((id, area)))
    }

    fn clip_shapes(
        &mut self,
        group: &Group,
        at: Transform,
        region: &Region,
        text: &mut String,
        round: &mut Vec<P>,
    ) -> Option<()> {
        for node in group.children() {
            match node {
                Node::Group(inner) if inner.clip_path().is_none() => {
                    self.clip_shapes(inner, at, region, text, round)?;
                }
                Node::Text(words) => self.clip_shapes(words.flattened(), at, region, text, round)?,
                Node::Path(path) if path.is_visible() => {
                    let own = at.pre_concat(path.abs_transform());
                    let Some(near) = region.before(own) else { continue };
                    let steps = Steps::of(self.fine, own);
                    let mut data = String::new();
                    areas(path.data(), &near, &steps, &mut data, &mut |p| {
                        round.push(moved(own, p));
                    });
                    if !data.is_empty() {
                        let rule = path.fill().map(|f| rule("clip-rule", f)).unwrap_or_default();
                        let _ = write!(text, "<path{rule}{} d=\"{data}\"/>", placed(own));
                    }
                }
                Node::Path(_) => {}
                _ => return None,
            }
        }
        Some(())
    }

    fn path(&mut self, path: &usvg::Path, at: Transform, region: &Region, out: &mut String) -> Option<()> {
        let own = at.pre_concat(path.abs_transform());
        // Something without any width is not seen.
        let Some(near) = region.before(own).filter(|_| path.is_visible()) else { return Some(()) };
        let steps = Steps::of(self.fine, own);
        let mut filled = String::new();
        if let Some(fill) = path.fill() {
            let mut data = String::new();
            areas(path.data(), &near, &steps, &mut data, &mut |_| {});
            if !data.is_empty() {
                let paint = self.paint("fill", fill.paint(), fill.opacity().get())?;
                let _ =
                    write!(filled, "<path{paint}{}{} d=\"{data}\"/>", rule("fill-rule", fill), placed(own));
            }
        }
        let mut lined = String::new();
        if let Some(stroke) = path.stroke() {
            // A line is seen as far as half its width to both sides.
            let near = near.wider(f64::from(stroke.width().get()) / 2.);
            let mut look = String::new();
            let mut whole = String::new();
            let mut pieces = Vec::new();
            lines(path.data(), &near, &steps, stroke.dasharray().is_some(), &mut whole, &mut pieces);
            if !whole.is_empty() || !pieces.is_empty() {
                let paint = self.paint("stroke", stroke.paint(), stroke.opacity().get())?;
                let _ = write!(look, " fill=\"none\"{paint}{}{}", line_look(stroke), placed(own));
            }
            let offset = f64::from(stroke.dashoffset());
            if !whole.is_empty() {
                let dash =
                    if offset == 0. { String::new() } else { format!(" stroke-dashoffset=\"{offset}\"") };
                let _ = write!(lined, "<path{look}{dash} d=\"{whole}\"/>");
            }
            for (data, before) in pieces {
                let offset = offset + before;
                let _ = write!(lined, "<path{look} stroke-dashoffset=\"{offset:.4}\" d=\"{data}\"/>");
            }
        }
        match path.paint_order() {
            PaintOrder::FillAndStroke => [filled, lined],
            PaintOrder::StrokeAndFill => [lined, filled],
        }
        .iter()
        .for_each(|text| out.push_str(text));
        Some(())
    }

    fn paint(&mut self, name: &str, paint: &Paint, clear: f32) -> Option<String> {
        let mut look = match paint {
            Paint::Color(c) => format!(" {name}=\"#{:02x}{:02x}{:02x}\"", c.red, c.green, c.blue),
            Paint::LinearGradient(g) => {
                let id = self.once(Arc::as_ptr(g).cast(), |_, id| {
                    let line =
                        format!("x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"", g.x1(), g.y1(), g.x2(), g.y2());
                    Some(format!("<linearGradient id=\"p{id}\" {line}{}</linearGradient>", colours(g)))
                })?;
                format!(" {name}=\"url(#p{id})\"")
            }
            Paint::RadialGradient(g) => {
                if g.fr().get() > 0. {
                    return None;
                }
                let id = self.once(Arc::as_ptr(g).cast(), |_, id| {
                    let (cx, cy, r) = (g.cx(), g.cy(), g.r().get());
                    let circle =
                        format!("cx=\"{cx}\" cy=\"{cy}\" r=\"{r}\" fx=\"{}\" fy=\"{}\"", g.fx(), g.fy());
                    Some(format!("<radialGradient id=\"p{id}\" {circle}{}</radialGradient>", colours(g)))
                })?;
                format!(" {name}=\"url(#p{id})\"")
            }
            Paint::Pattern(hatch) => {
                let tile = hatch.rect();
                // Programs do not agree on where the inside of such a one begins.
                if tile.x() != 0. || tile.y() != 0. {
                    return None;
                }
                let (w, h) = (f64::from(tile.width()), f64::from(tile.height()));
                let id = self.once(Arc::as_ptr(hatch).cast(), |own, id| {
                    let region = Region::of(&[[0., 0.], [w, 0.], [w, h], [0., h]])?;
                    let mut inner = String::new();
                    // It is as fine as the drawing it is in.
                    let (fine, scale) = (own.fine, hatch.transform().get_scale());
                    let scale = f64::from(scale.0.max(scale.1));
                    if scale > 0. {
                        own.fine = (fine / scale).min(w.max(h) / 1000.);
                    }
                    let done = own.group(hatch.root(), Transform::identity(), &region, &mut inner);
                    own.fine = fine;
                    done?;
                    let at = matrix("patternTransform", hatch.transform());
                    Some(format!(
                        "<pattern id=\"p{id}\" patternUnits=\"userSpaceOnUse\" width=\"{w}\" height=\"{h}\"{at}>{inner}</pattern>"
                    ))
                })?;
                format!(" {name}=\"url(#p{id})\"")
            }
        };
        if clear < 1. {
            let _ = write!(look, " {name}-opacity=\"{clear}\"");
        }
        Some(look)
    }

    /// Writes down what many shapes are painted with, once.
    fn once(
        &mut self,
        key: *const u8,
        text: impl FnOnce(&mut Self, usize) -> Option<String>,
    ) -> Option<usize> {
        if let Some(id) = self.painted.get(&key) {
            return Some(*id);
        }
        self.count += 1;
        let id = self.count;
        let text = text(self, id)?;
        self.defs.push_str(&text);
        self.painted.insert(key, id);
        Some(id)
    }

    fn image(&mut self, image: &usvg::Image, at: Transform, region: &Region, out: &mut String) -> Option<()> {
        let own = at.pre_concat(image.abs_transform());
        let Some(near) = region.before(own).filter(|_| image.is_visible()) else { return Some(()) };
        let (kind, data, format) = match image.kind() {
            ImageKind::JPEG(data) => ("jpeg", data, ImageFormat::Jpeg),
            ImageKind::PNG(data) => ("png", data, ImageFormat::Png),
            _ => return None,
        };
        let (w, h) = (f64::from(image.size().width()), f64::from(image.size().height()));
        let all = [[0., 0.], [w, 0.], [w, h], [0., h]];
        let looks = match image.rendering_mode() {
            usvg::ImageRendering::OptimizeQuality => "",
            _ => " image-rendering=\"optimizeSpeed\"",
        };
        let mut lay = |kind: &str, data: &[u8], (w, h): (f64, f64), at: Transform| {
            let _ = write!(
                out,
                "<image{looks} width=\"{w}\" height=\"{h}\"{} href=\"data:image/{kind};base64,{}\"/>",
                placed(at),
                STANDARD.encode(data)
            );
        };
        if near.holds(&all) {
            lay(kind, data, (w, h), own);
            return Some(());
        }
        let within = near.area(&all);
        if spread(&within).is_none() {
            return Some(());
        }
        let picture = crate::unpack(data, format).ok()?;
        let (cut, [x, y]) = pixels(picture, &within).ok()?;
        let size = (f64::from(cut.width()), f64::from(cut.height()));
        let made = keep(cut.clone(), kind == "jpeg" && !cut.color().has_alpha(), false).ok()?;
        // It was made smaller, which only a picture this large ever is.
        if (made.width, made.height) != size {
            return None;
        }
        let kind = made.kind.trim_start_matches("image/");
        lay(kind, &made.bytes, size, own.pre_translate(x as f32, y as f32));
        Some(())
    }
}

fn colours(run: &usvg::BaseGradient) -> String {
    let mut text = String::from(" gradientUnits=\"userSpaceOnUse\"");
    text.push_str(&matrix("gradientTransform", run.transform()));
    text.push_str(match run.spread_method() {
        usvg::SpreadMethod::Pad => ">",
        usvg::SpreadMethod::Reflect => " spreadMethod=\"reflect\">",
        usvg::SpreadMethod::Repeat => " spreadMethod=\"repeat\">",
    });
    for stop in run.stops() {
        let (c, at, clear) = (stop.color(), stop.offset().get(), stop.opacity().get());
        let _ =
            write!(text, "<stop offset=\"{at}\" stop-color=\"#{:02x}{:02x}{:02x}\"", c.red, c.green, c.blue);
        if clear < 1. {
            let _ = write!(text, " stop-opacity=\"{clear}\"");
        }
        text.push_str("/>");
    }
    text
}

fn rule(name: &str, fill: &Fill) -> String {
    match fill.rule() {
        usvg::FillRule::NonZero => String::new(),
        usvg::FillRule::EvenOdd => format!(" {name}=\"evenodd\""),
    }
}

fn matrix(name: &str, at: Transform) -> String {
    if at.is_identity() {
        return String::new();
    }
    format!(" {name}=\"matrix({} {} {} {} {} {})\"", at.sx, at.ky, at.kx, at.sy, at.tx, at.ty)
}

fn placed(at: Transform) -> String {
    matrix("transform", at)
}

fn line_look(stroke: &Stroke) -> String {
    let mut look = format!(" stroke-width=\"{}\"", stroke.width().get());
    match stroke.linecap() {
        usvg::LineCap::Butt => {}
        usvg::LineCap::Round => look.push_str(" stroke-linecap=\"round\""),
        usvg::LineCap::Square => look.push_str(" stroke-linecap=\"square\""),
    }
    match stroke.linejoin() {
        usvg::LineJoin::Miter => {}
        usvg::LineJoin::MiterClip => look.push_str(" stroke-linejoin=\"miter-clip\""),
        usvg::LineJoin::Round => look.push_str(" stroke-linejoin=\"round\""),
        usvg::LineJoin::Bevel => look.push_str(" stroke-linejoin=\"bevel\""),
    }
    let _ = write!(look, " stroke-miterlimit=\"{}\"", stroke.miterlimit().get());
    if let Some(dashes) = stroke.dasharray() {
        let dashes: Vec<String> = dashes.iter().map(f32::to_string).collect();
        let _ = write!(look, " stroke-dasharray=\"{}\"", dashes.join(" "));
    }
    look
}

fn moved(at: Transform, [x, y]: P) -> P {
    let mut p = Dot::from_xy(x as f32, y as f32);
    at.map_point(&mut p);
    [p.x.into(), p.y.into()]
}

/// How numbers are written: with as many places as are seen.
struct Steps {
    places: usize,
    ten: f64,
    /// How far a corner may be off a curve, in the units of the path.
    off: f64,
}

/// Where the pen is, in steps.
type Now = [i64; 2];

impl Steps {
    fn of(fine: f64, at: Transform) -> Self {
        let (x, y) = at.get_scale();
        let one = fine / f64::from(x.max(y)).max(1e-12);
        let places = (-one.log10()).ceil().clamp(0., 9.) as usize;
        Self { places, ten: 10f64.powi(places as i32), off: one * 10. }
    }

    fn at(&self, [x, y]: P) -> Now {
        [x, y].map(|n| (n * self.ten).round() as i64)
    }

    fn write(&self, out: &mut String, letter: char, from: Now, points: &[Now]) {
        out.push(letter);
        for (n, value) in points.iter().flat_map(|[x, y]| [x - from[0], y - from[1]]).enumerate() {
            if n > 0 && value >= 0 {
                out.push(' ');
            }
            let sign = if value < 0 { "-" } else { "" };
            let (whole, rest) =
                (value.unsigned_abs() / self.ten as u64, value.unsigned_abs() % self.ten as u64);
            let _ = write!(out, "{sign}{whole}");
            if rest > 0 {
                let rest = format!("{rest:0places$}", places = self.places);
                let _ = write!(out, ".{}", rest.trim_end_matches('0'));
            }
        }
    }
}

/// Goes on to a point, straight or bent by two others.
#[derive(Clone, Copy, Debug)]
struct Step {
    to: P,
    bend: Option<[P; 2]>,
}

impl Step {
    fn points(&self) -> impl Iterator<Item = P> {
        self.bend.into_iter().flatten().chain([self.to])
    }

    /// Straight steps in place of a curve, so that it can end anywhere.
    fn corners(&self, from: P, off: f64) -> Vec<P> {
        let Some([a, b]) = self.bend else { return vec![self.to] };
        let bend = |a: P, b: P, c: P| (a[0] - 2. * b[0] + c[0]).hypot(a[1] - 2. * b[1] + c[1]);
        let most = bend(from, a, b).max(bend(a, b, self.to));
        let count = (0.75 * most / off.max(1e-12)).sqrt().ceil().clamp(1., 200.) as u32;
        let at = |n: u32| {
            let t = f64::from(n) / f64::from(count);
            let (ab, bc, cd) = (between(from, a, t), between(a, b, t), between(b, self.to, t));
            between(between(ab, bc, t), between(bc, cd, t), t)
        };
        (1..count).map(at).chain([self.to]).collect()
    }
}

/// One line of a path, from where the pen goes down to where it is lifted.
struct Line {
    start: P,
    steps: Vec<Step>,
    closed: bool,
}

fn each_line(path: &Path) -> Vec<Line> {
    let mut all: Vec<Line> = Vec::new();
    let point = |p: Dot| [f64::from(p.x), f64::from(p.y)];
    let mut open = false;
    let mut now = [0., 0.];
    for piece in path.segments() {
        let step = match piece {
            PathSegment::MoveTo(p) => {
                now = point(p);
                all.push(Line { start: now, steps: Vec::new(), closed: false });
                open = true;
                continue;
            }
            PathSegment::Close => {
                if let Some(line) = all.last_mut().filter(|_| open) {
                    line.closed = true;
                    now = line.start;
                }
                open = false;
                continue;
            }
            PathSegment::LineTo(to) => Step { to: point(to), bend: None },
            PathSegment::QuadTo(a, to) => {
                let (a, to) = (point(a), point(to));
                Step { to, bend: Some([between(now, a, 2. / 3.), between(to, a, 2. / 3.)]) }
            }
            PathSegment::CubicTo(a, b, to) => Step { to: point(to), bend: Some([point(a), point(b)]) },
        };
        if !open {
            all.push(Line { start: now, steps: Vec::new(), closed: false });
            open = true;
        }
        if let Some(line) = all.last_mut() {
            line.steps.push(step);
        }
        now = step.to;
    }
    all
}

impl Line {
    /// Every point it is made with. Curves stay between theirs.
    fn points(&self) -> Vec<P> {
        [self.start].into_iter().chain(self.steps.iter().flat_map(Step::points)).collect()
    }

    /// Whether there was anything to write.
    fn write(&self, steps: &Steps, out: &mut String) -> bool {
        let begin = out.len();
        let mut now = steps.at(self.start);
        steps.write(out, 'M', [0, 0], &[now]);
        let mut any = false;
        for step in &self.steps {
            let to = steps.at(step.to);
            match step.bend {
                Some([a, b]) => steps.write(out, 'c', now, &[steps.at(a), steps.at(b), to]),
                None if to == now => continue,
                None => steps.write(out, 'l', now, &[to]),
            }
            any = true;
            now = to;
        }
        // A round dot may be a line without any length.
        any |= !self.steps.is_empty();
        if !any {
            out.truncate(begin);
            return false;
        }
        if self.steps.iter().all(|step| step.bend.is_none() && steps.at(step.to) == steps.at(self.start)) {
            out.push_str("l0 0");
        }
        if self.closed {
            out.push('z');
        }
        true
    }
}

/// Writes down what of the areas of a path is within. Whatever is left out has no part in what is
/// inside and what is not, so holes stay holes.
fn areas(path: &Path, region: &Region, steps: &Steps, out: &mut String, told: &mut impl FnMut(P)) {
    for line in each_line(path) {
        let points = line.points();
        if line.steps.is_empty() || region.misses(&points) {
            continue;
        }
        let line = if region.holds(&points) {
            line
        } else {
            let (start, steps) = region.cut(line.start, line.steps, steps.off);
            if steps.len() < 2 {
                continue;
            }
            Line { start, steps, closed: true }
        };
        line.write(steps, out);
        line.points().into_iter().for_each(&mut *told);
    }
}

/// The same for the lines of a path. Those with dashes come one by one when they are cut, each with
/// how far along it begins, so that the dashes stay where they were.
fn lines(
    path: &Path,
    region: &Region,
    steps: &Steps,
    dashed: bool,
    out: &mut String,
    pieces: &mut Vec<(String, f64)>,
) {
    for mut line in each_line(path) {
        let points = line.points();
        if region.misses(&points) {
            continue;
        }
        if region.holds(&points) {
            line.write(steps, out);
            continue;
        }
        if line.closed {
            line.steps.push(Step { to: line.start, bend: None });
        }
        let mut cut: Vec<(Line, f64)> = Vec::new();
        let (mut along, mut goes_on, mut a) = (0., false, line.start);
        let mut add = |step: Step, from: P, to: P, before: f64, begins: bool, ends: bool| {
            let step = Step { to, ..step };
            match cut.last_mut().filter(|_| goes_on && begins) {
                Some((piece, _)) => piece.steps.push(step),
                None => cut.push((Line { start: from, steps: vec![step], closed: false }, before)),
            }
            goes_on = ends;
        };
        for step in &line.steps {
            let whole =
                step.bend.is_some() && region.holds(&[a]) && region.holds(&step.points().collect::<Vec<_>>());
            if whole && !dashed {
                add(*step, a, step.to, along, true, true);
                a = step.to;
                continue;
            }
            for b in step.corners(a, steps.off) {
                let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                let straight = Step { to: b, bend: None };
                if let Some((from, to)) = region.way(a, b) {
                    let before = along + long * from;
                    add(straight, between(a, b, from), between(a, b, to), before, from == 0., to == 1.);
                }
                along += long;
                a = b;
            }
        }
        // Round the corner it began with it is one line, as before.
        if line.closed && goes_on && !dashed && cut.len() > 1 && cut[0].0.start == line.start {
            let (first, _) = cut.remove(0);
            if let Some((last, _)) = cut.last_mut() {
                last.steps.extend(first.steps);
            }
        }
        for (piece, before) in cut {
            if dashed {
                let mut text = String::new();
                if piece.write(steps, &mut text) {
                    pieces.push((text, before));
                }
            } else {
                piece.write(steps, out);
            }
        }
    }
}

#[cfg(test)]
mod tests;
