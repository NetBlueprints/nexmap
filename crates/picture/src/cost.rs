//! How long a drawing takes to draw, near enough to refuse one made to never end.

use resvg::usvg::{Group, ImageKind, Node, Paint, Tree, filter};

/// Times over that the whole drawing may be painted. A drawing at this limit takes a
/// few seconds at its largest.
const MOST: f64 = 64.;
/// Keeps looking through a drawing short, whatever it repeats.
const EACH: f64 = 1e-5;
/// A plain shape, against an effect over the same area.
const SHAPE: f64 = 0.02;
/// Effects are worked out some way past the edges of the drawing.
const BEYOND: f64 = 25.;

struct Cost {
    spent: f64,
    area: f64,
    /// Pixels to one unit of the drawing, when it is drawn at its largest.
    scale: f64,
}

/// Whether a drawing can be drawn in reasonable time.
pub(crate) fn is_fair(tree: &Tree) -> bool {
    of(tree) <= MOST
}

fn of(tree: &Tree) -> f64 {
    let (w, h) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    let mut cost =
        Cost { spent: 0., area: (w * h).max(f64::MIN_POSITIVE), scale: f64::from(super::LONGEST) / w.max(h) };
    cost.group(tree.root());
    cost.spent
}

impl Cost {
    fn part(&self, width: f32, height: f32, most: f64) -> f64 {
        let part = f64::from(width) * f64::from(height) / self.area;
        if part.is_finite() { part.clamp(0., most) } else { most }
    }

    fn group(&mut self, group: &Group) {
        let area = group.abs_layer_bounding_box();
        if group.should_isolate() {
            self.spent += self.part(area.width(), area.height(), 1.);
        }
        let mut clip = group.clip_path();
        while let Some(path) = clip.filter(|_| self.spent <= MOST) {
            self.spent += self.part(area.width(), area.height(), 1.);
            self.group(path.root());
            clip = path.clip_path();
        }
        let mut mask = group.mask();
        while let Some(one) = mask.filter(|_| self.spent <= MOST) {
            self.spent += self.part(area.width(), area.height(), 1.);
            self.group(one.root());
            mask = one.mask();
        }
        for effect in group.filters().iter().flat_map(|f| f.primitives()) {
            self.spent += self.part(area.width(), area.height(), BEYOND) * self.effect(effect.kind());
        }
        for node in group.children() {
            self.spent += EACH;
            if self.spent > MOST {
                return;
            }
            self.node(node);
        }
    }

    fn node(&mut self, node: &Node) {
        match node {
            Node::Group(group) => self.group(group),
            Node::Path(path) => {
                let at = path.abs_stroke_bounding_box();
                self.spent += self.part(at.width(), at.height(), 1.) * SHAPE;
                let paints = [path.fill().map(|f| f.paint()), path.stroke().map(|s| s.paint())];
                for paint in paints.into_iter().flatten() {
                    if let Paint::Pattern(pattern) = paint {
                        self.group(pattern.root());
                    }
                }
            }
            Node::Image(image) => {
                let at = image.abs_bounding_box();
                self.spent += self.part(at.width(), at.height(), 1.);
                if let ImageKind::SVG(tree) = image.kind() {
                    self.spent += of(tree);
                }
            }
            Node::Text(text) => self.group(text.flattened()),
        }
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
