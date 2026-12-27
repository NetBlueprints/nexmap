//! How long a drawing takes to draw, near enough to refuse one made to never end.

use resvg::{
    tiny_skia::{Path, PathSegment, Point, Rect},
    usvg::{Group, ImageKind, Node, Paint, Pattern, Transform, Tree, filter},
};

use crate::PictureError;

/// Times over that the whole drawing may be painted. A drawing at this limit takes a
/// few seconds at its largest.
const MOST: f64 = 64.;
/// Keeps looking through a drawing short, whatever it repeats.
const EACH: f64 = 1e-5;
/// A plain shape, against an effect over the same area.
const SHAPE: f64 = 0.02;
/// Effects are worked out some way past the edges of the drawing.
const BEYOND: f64 = 25.;

/// How far from the corner anything may be, and how much larger than it says.
const FARTHEST: f32 = 1e10;
const LARGEST: f32 = 1e6;
/// Dashes and corners take time wherever they are.
const DASH: f64 = 3e-5;
const CORNER: f64 = 2e-6;
/// The renderer keeps a layer within so many times the picture.
const LAYER: f64 = 25.;

struct Cost {
    spent: f64,
    area: f64,
    /// Pixels to one unit of the drawing, when it is drawn at its largest.
    scale: f64,
    /// The largest part of the area that one thing can cover.
    most: f64,
    /// Something is so far away that the renderer counts wrong.
    far: bool,
}

/// Whether a drawing can be drawn in reasonable time.
pub fn is_fair(tree: &Tree) -> bool {
    check(tree).is_ok()
}

/// Refuses a drawing that cannot be drawn in reasonable time.
pub(crate) fn check(tree: &Tree) -> Result<(), PictureError> {
    let (cost, _) = of(tree);
    match cost.far {
        true => Err(PictureError::TooFar),
        false if cost.spent > MOST => Err(PictureError::TooSlow),
        false => Ok(()),
    }
}

/// How many times the pixels of the drawing are in memory at once while it is drawn.
pub(crate) fn layers(tree: &Tree) -> f64 {
    1. + of(tree).1
}

fn of(tree: &Tree) -> (Cost, f64) {
    let (w, h) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    let area = (w * h).max(f64::MIN_POSITIVE);
    let scale = f64::from(super::LONGEST) / w.max(h);
    let mut cost = Cost { spent: 0., area, scale, most: 1., far: false };
    let layers = cost.group(tree.root(), Transform::identity(), 0.);
    (cost, layers)
}

impl Cost {
    fn part(&self, (width, height): (f32, f32), most: f64) -> f64 {
        let part = f64::from(width) * f64::from(height) / self.area;
        if part.is_finite() { part.clamp(0., most) } else { most }
    }

    /// The size of an area after a transform. What cannot be told is as large as can be.
    fn seen(&mut self, area: Rect, at: Transform) -> (f32, f32) {
        let near = |all: [f32; 4], most: f32| all.iter().all(|n| n.abs() <= most);
        let Some(seen) = area.transform(at) else {
            self.far = true;
            return (f32::MAX, f32::MAX);
        };
        let edges = [seen.left(), seen.top(), seen.right(), seen.bottom()];
        self.far |= !(near(edges, FARTHEST) && near([at.sx, at.kx, at.ky, at.sy], LARGEST));
        (seen.width(), seen.height())
    }

    /// Counts what a group costs, and gives the layers it needs at once. Transforms are followed
    /// as the renderer follows them. Inside a clip, each layer is as large as `least`.
    fn group(&mut self, group: &Group, at: Transform, least: f64) -> f64 {
        let at = at.pre_concat(group.transform());
        let size = self.seen(group.layer_bounding_box().to_rect(), at);
        let part = self.part(size, self.most);
        let layer = self.part(size, LAYER).max(least);
        let mut own = 0.;
        let mut inside = 0f64;
        if group.should_isolate() {
            self.spent += part;
            own += layer;
        }
        let mut clip = group.clip_path();
        while let Some(path) = clip.filter(|_| self.spent <= MOST) {
            self.spent += part;
            own += layer * 1.25;
            inside = inside.max(self.group(path.root(), at.pre_concat(path.transform()), layer));
            clip = path.clip_path();
        }
        let mut mask = group.mask();
        while let Some(one) = mask.filter(|_| self.spent <= MOST) {
            self.spent += part;
            own += layer * 1.5;
            inside = inside.max(self.group(one.root(), at, 0.));
            mask = one.mask();
        }
        for filter in group.filters() {
            // What each step makes is kept until the last.
            own += layer * (filter.primitives().len() + 3) as f64;
            for effect in filter.primitives() {
                self.spent += self.part(size, BEYOND) * self.effect(effect.kind());
            }
        }
        for node in group.children() {
            self.spent += EACH;
            if self.spent > MOST {
                break;
            }
            inside = inside.max(self.node(node, at, least));
        }
        own + inside
    }

    fn node(&mut self, node: &Node, at: Transform, least: f64) -> f64 {
        match node {
            Node::Group(group) => self.group(group, at, least),
            Node::Path(path) => {
                let size = self.seen(path.stroke_bounding_box(), at);
                self.spent += self.part(size, self.most) * SHAPE;
                self.spent += path.data().len() as f64 * CORNER;
                if let Some(dashes) = path.stroke().and_then(|s| s.dasharray()) {
                    let round = f64::from(dashes.iter().sum::<f32>()).max(f64::MIN_POSITIVE);
                    // More than this in one line are left out by the renderer.
                    let count = length(path.data()) / round * dashes.len() as f64;
                    self.spent += if count.is_finite() { count.min(1e7) } else { 1e7 } * DASH;
                }
                let paints = [path.fill().map(|f| f.paint()), path.stroke().map(|s| s.paint())];
                let mut layers = 0f64;
                for paint in paints.into_iter().flatten() {
                    if let Paint::Pattern(pattern) = paint {
                        layers = layers.max(self.pattern(pattern, at));
                    }
                }
                layers
            }
            Node::Image(image) => {
                let size = self.seen(image.bounding_box(), at);
                self.spent += self.part(size, self.most);
                let ImageKind::SVG(tree) = image.kind() else { return 0. };
                let (inside, layers) = of(tree);
                self.spent += inside.spent;
                self.far |= inside.far;
                1. + layers * self.part(size, LAYER)
            }
            Node::Text(text) => self.group(text.flattened(), at, least),
        }
    }

    /// One tile of it is drawn first, as large as it will be seen.
    fn pattern(&mut self, pattern: &Pattern, at: Transform) -> f64 {
        let (x, y) = at.pre_concat(pattern.transform()).get_scale();
        let scale = f64::from(x) * f64::from(y);
        let rect = pattern.rect();
        let tile = f64::from(rect.width()) * f64::from(rect.height()) * scale / self.area;
        if !(tile.is_finite() && scale > 0.) {
            self.far = true;
            return 0.;
        }
        let mut inside = Cost {
            spent: self.spent + tile * SHAPE,
            area: self.area / scale,
            scale: self.scale * scale.sqrt(),
            most: self.most.max(tile),
            far: self.far,
        };
        let layers = inside.group(pattern.root(), Transform::identity(), 0.);
        (self.spent, self.far) = (inside.spent, inside.far);
        tile + layers
    }

    /// An effect against painting the same area once.
    fn effect(&self, kind: &filter::Kind) -> f64 {
        match kind {
            filter::Kind::Turbulence(t) => 2. * f64::from(t.num_octaves().max(1)),
            filter::Kind::ConvolveMatrix(c) => {
                let cells = f64::from(c.matrix().columns()) * f64::from(c.matrix().rows());
                (cells / 4.).max(1.)
            }
            filter::Kind::Morphology(m) => {
                let side = |r: f32| f64::from(r) * self.scale * 2. + 1.;
                (side(m.radius_x().get()) * side(m.radius_y().get()) / 8.).max(1.)
            }
            filter::Kind::DropShadow(_) => 3.,
            filter::Kind::GaussianBlur(_)
            | filter::Kind::DiffuseLighting(_)
            | filter::Kind::SpecularLighting(_) => 2.,
            _ => 1.,
        }
    }
}

/// How long a line is, near enough.
fn length(path: &Path) -> f64 {
    let (mut at, mut start) = (Point::zero(), Point::zero());
    let mut length = 0.;
    for segment in path.segments() {
        let points = match segment {
            PathSegment::MoveTo(to) => {
                (at, start) = (to, to);
                continue;
            }
            PathSegment::LineTo(to) => [to; 3],
            PathSegment::QuadTo(a, to) => [a, a, to],
            PathSegment::CubicTo(a, b, to) => [a, b, to],
            PathSegment::Close => [start; 3],
        };
        for to in points {
            length += f64::from((to - at).length());
            at = to;
        }
    }
    length
}
