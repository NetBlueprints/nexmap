//! Isometric device models as flat polygons with named materials.

use crate::Look;
use crate::path::Pt;
use crate::solid::{Builder, Drawn};
use std::sync::OnceLock;

/// Side of the square every model is drawn in. All three levels of detail share
/// one frame, so an app can swap them without the drawing moving.
pub const VIEW: f32 = 100.;

/// How much to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Detail {
    /// Shape only. For a zoomed-out canvas and thumbnails.
    Low,
    /// Ports, vents and lights. For normal zoom.
    Medium,
    /// Everything. For the inspector and close zoom.
    High,
}

impl Detail {
    /// Every level, coarse to fine.
    pub const ALL: [Detail; 3] = [Detail::Low, Detail::Medium, Detail::High];

    /// The level that suits a model shown this many pixels wide.
    pub fn for_size(px: f32) -> Detail {
        if px < 56. {
            Detail::Low
        } else if px < 160. {
            Detail::Medium
        } else {
            Detail::High
        }
    }
}

/// What a polygon is made of. The renderer decides the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Material {
    /// Casing, facing front.
    Body,
    /// Casing, facing up.
    BodyTop,
    /// Casing, facing the side.
    BodySide,
    /// Screens, lenses and clear walls.
    Glass,
    /// Brackets, bars and contacts.
    Metal,
    /// Sockets, slots and anything open and dark.
    Port,
    /// A light, at rest.
    Led,
    /// The one spark of colour.
    Accent,
    /// Printing on the casing: always the ink colour.
    Print,
}

impl Material {
    /// Every material.
    pub const ALL: [Material; 9] = [
        Material::Body,
        Material::BodyTop,
        Material::BodySide,
        Material::Glass,
        Material::Metal,
        Material::Port,
        Material::Led,
        Material::Accent,
        Material::Print,
    ];

    /// The material's name.
    pub fn name(self) -> &'static str {
        match self {
            Material::Body => "body",
            Material::BodyTop => "body-top",
            Material::BodySide => "body-side",
            Material::Glass => "glass",
            Material::Metal => "metal",
            Material::Port => "port",
            Material::Led => "led",
            Material::Accent => "accent",
            Material::Print => "print",
        }
    }
}

/// How a polygon is outlined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    None,
    /// A quiet inner line.
    Fine,
    /// The drawing's ink line, about one pixel at any zoom.
    Hair,
}

/// One flat, closed polygon.
#[derive(Clone, Debug, PartialEq)]
pub struct Poly {
    pub points: Vec<Pt>,
    pub material: Material,
    /// Lighter above zero, darker below, from -1 to 1.
    pub shade: f32,
    pub opacity: f32,
    /// False when only the outline is drawn.
    pub fill: bool,
    pub line: Line,
}

/// What a light says, so an app can give each its own rhythm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LedKind {
    /// Steady while the device is on.
    Power,
    /// Steady while a port or drive is up.
    Link,
    /// Flickers with traffic.
    Activity,
}

/// A light, given apart from the polygons so that it can be animated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Led {
    pub center: Pt,
    pub radius: f32,
    pub kind: LedKind,
    /// Its resting polygon in [`Model::polys`].
    pub poly: usize,
}

/// A device drawn as polygons in a [`VIEW`] square, y down.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// In painting order, far to near.
    pub polys: Vec<Poly>,
    /// In the order they run along the device.
    pub leds: Vec<Led>,
    /// The ground under the model: front left, front right, back right, back left.
    /// For selection rings and shadows. It may reach past the view.
    pub foot: [Pt; 4],
}

/// The model for a look, or for a device as it usually looks. Built once, then shared.
pub fn model(look: impl Into<Look>, detail: Detail) -> &'static Model {
    static CACHE: [[OnceLock<Model>; 3]; Look::COUNT] =
        [const { [const { OnceLock::new() }; 3] }; Look::COUNT];
    let look = look.into();
    CACHE[look.index()][detail as usize].get_or_init(|| {
        let build = |detail| {
            let mut b = Builder::new(detail);
            look.draw(&mut b);
            b.finish()
        };
        let fit = build(Detail::High).fit();
        build(detail).place(fit)
    })
}

/// The same drawing before it is fitted to the square, for standing in a larger picture.
pub fn solid_model(look: impl Into<Look>, detail: Detail) -> Drawn {
    let mut b = Builder::new(detail);
    look.into().draw(&mut b);
    b.drawn()
}
