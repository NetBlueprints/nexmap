//! Light and dark colours for the art, and SVG output for models.

use crate::model::{Line, Material, Model, VIEW};
use crate::path::num;
use std::fmt::Write;

/// An opaque colour as red, green, blue.
pub type Rgb = [u8; 3];

/// Which paper the art is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    /// The page behind the drawing.
    pub fn page(self) -> Rgb {
        self.pick([255, 255, 255], [10, 10, 10])
    }

    /// The drawing's ink.
    pub fn ink(self) -> Rgb {
        self.pick([20, 20, 20], [244, 244, 244])
    }

    /// The one live colour.
    pub fn accent(self) -> Rgb {
        self.pick([37, 99, 235], [77, 141, 255])
    }

    /// Colour of an outline, or nothing when there is none.
    pub fn line(self, line: Line) -> Option<Rgb> {
        match line {
            Line::None => None,
            Line::Fine => Some(self.pick([176, 176, 176], [84, 84, 84])),
            Line::Hair => Some(self.pick([38, 38, 38], [176, 176, 176])),
        }
    }

    /// Colour of a polygon.
    pub fn fill(self, material: Material, shade: f32) -> Rgb {
        let (base, reach) = match material {
            // The casing is one ramp from dark to lit, so curved walls have no seam
            // where one body material hands over to the next.
            Material::Body => return self.casing(0.62 + shade),
            Material::BodyTop => return self.casing(1. + shade),
            Material::BodySide => return self.casing(0.2 + shade),
            Material::Glass => (self.pick([44, 46, 50], [14, 15, 18]), 0.3),
            Material::Metal => (self.pick([186, 186, 186], [112, 112, 112]), 0.45),
            Material::Port => (self.pick([44, 44, 44], [6, 6, 6]), 0.4),
            Material::Led | Material::Accent => (self.accent(), 0.5),
            Material::Print => (self.pick([64, 64, 64], [206, 206, 206]), 0.4),
        };
        let toward = if shade > 0. { 255. } else { 0. };
        let k = (shade.abs() * reach).clamp(0., 1.);
        base.map(|c| (f32::from(c) + (toward - f32::from(c)) * k).round() as u8)
    }

    /// Casing colour for a brightness from 0 to 1.
    fn casing(self, light: f32) -> Rgb {
        let ramp: [(f32, f32); 4] = self.pick(
            [(0., 196.), (0.2, 214.), (0.62, 240.), (1., 255.)],
            [(0., 22.), (0.2, 30.), (0.62, 46.), (1., 66.)],
        );
        let light = light.clamp(0., 1.);
        let mut grey = ramp[3].1;
        for pair in ramp.windows(2) {
            let ((a, from), (b, to)) = (pair[0], pair[1]);
            if light <= b {
                grey = from + (to - from) * (light - a) / (b - a);
                break;
            }
        }
        [grey.round() as u8; 3]
    }

    fn pick<T>(self, light: T, dark: T) -> T {
        match self {
            Theme::Light => light,
            Theme::Dark => dark,
        }
    }
}

/// A colour as `#rrggbb`.
pub fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A model as SVG elements in its [`VIEW`] square. `line` is the width of a
/// hairline in view units: one pixel is `VIEW` divided by the size on screen.
pub fn model_svg_parts(model: &Model, theme: Theme, line: f32) -> String {
    let mut out = format!(r#"<g stroke-width="{}" stroke-linejoin="round">"#, num(line));
    for poly in &model.polys {
        let mut d = String::new();
        // Writing to a string cannot fail.
        for (i, p) in poly.points.iter().enumerate() {
            let _ = write!(d, "{}{:.2} {:.2}", if i == 0 { 'M' } else { 'L' }, p[0], p[1]);
        }
        let fill = if poly.fill { hex(theme.fill(poly.material, poly.shade)) } else { "none".into() };
        let _ = write!(out, r#"<path class="m-{}" fill="{fill}""#, poly.material.name());
        if let Some(ink) = theme.line(poly.line) {
            let _ = write!(out, r#" stroke="{}""#, hex(ink));
        }
        if poly.opacity < 1. {
            let _ = write!(out, r#" fill-opacity="{}""#, num(poly.opacity));
        }
        let _ = write!(out, r#" d="{d}Z"/>"#);
    }
    out.push_str("</g>");
    out
}

/// A model as a complete SVG, `px` wide, with hairlines one pixel thick.
pub fn model_svg(model: &Model, theme: Theme, px: f32) -> String {
    let inner = model_svg_parts(model, theme, VIEW / px.max(1.));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{px}" height="{px}" viewBox="0 0 {VIEW} {VIEW}">{inner}</svg>"#
    )
}
