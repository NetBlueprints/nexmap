//! What each material looks like, in ink on paper and in the dark.

use gpui_kit::{App, Hsla, component::ActiveTheme as _, rgb};
use nexmap_rack::faceplate::Material;

use crate::theme::Signal;

/// Every colour a rack is drawn in, looked up once a frame.
pub struct Palette {
    materials: [Hsla; 25],
    pub dark: bool,
    pub page: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub edge: Hsla,
    pub spark: Hsla,
    pub good: Hsla,
    pub warning: Hsla,
    pub bad: Hsla,
    /// The cabinet's own metal, its shaded inside, and the posts gear bolts to.
    pub frame: Hsla,
    pub frame_line: Hsla,
    pub inside: Hsla,
    pub deep: Hsla,
    pub post: Hsla,
    pub hole: Hsla,
    /// The wall a rack hangs on, its edges, and the skirting at the floor.
    pub wall: Hsla,
    pub wall_line: Hsla,
    pub wall_foot: Hsla,
    /// The lit top edge and shaded bottom edge of a unit.
    pub lit: Hsla,
    pub shade: Hsla,
    pub off: Hsla,
}

fn index(material: Material) -> usize {
    use Material::*;
    match material {
        Plate => 0,
        Steel => 1,
        BackPlate => 2,
        Ear => 3,
        Screw => 4,
        Recess => 5,
        Vent => 6,
        Fan => 7,
        FanHub => 8,
        DriveBay => 9,
        Latch => 10,
        Module => 11,
        Handle => 12,
        Screen => 13,
        ScreenInk => 14,
        Button => 15,
        Accent => 16,
        Bristle => 17,
        Plastic => 18,
        Jack => 19,
        Cage => 20,
        Coupler => 21,
        Outlet => 22,
        Contact => 23,
        PortBlock => 24,
    }
}

const LIGHT: [u32; 25] = [
    0xf8f8f8, 0xe9e9e9, 0xececec, 0xdadada, 0xa9a9a9, 0x2e2e2e, 0xc4c4c4, 0xd2d2d2, 0x9c9c9c, 0xe6e6e6,
    0x8c8c8c, 0xe2e2e2, 0x8f8f8f, 0x1d1d1d, 0x8fb4ff, 0x9a9a9a, 0x3a3a3a, 0xb8b8b8, 0xd6d6d6, 0xbdbdbd,
    0x9d9d9d, 0x86aeab, 0xcfcfcf, 0xd8d8d8, 0x4a4a4a,
];

const DARK: [u32; 25] = [
    0x2f2f2f, 0x3d3d3d, 0x282828, 0x222222, 0x565656, 0x080808, 0x161616, 0x363636, 0x565656, 0x202020,
    0x666666, 0x3a3a3a, 0x666666, 0x04080f, 0x4d8dff, 0x5a5a5a, 0xb4b4b4, 0x111111, 0x1d1d1d, 0x484848,
    0x6b6b6b, 0x3f6f6c, 0x3a3a3a, 0x8a8a8a, 0x0d0d0d,
];

impl Palette {
    pub fn of(cx: &App) -> Self {
        let theme = cx.theme();
        let signal = Signal::of(cx);
        let dark = theme.is_dark();
        let pick = |light: u32, on_dark: u32| Hsla::from(rgb(if dark { on_dark } else { light }));
        Self {
            materials: (if dark { DARK } else { LIGHT }).map(|hex| rgb(hex).into()),
            dark,
            page: theme.background,
            ink: theme.foreground,
            muted: theme.muted_foreground,
            edge: theme.border,
            spark: signal.spark,
            good: signal.good,
            warning: signal.warning,
            bad: signal.bad,
            frame: pick(0xf1f1f1, 0x171717),
            frame_line: pick(0xb4b4b4, 0x3a3a3a),
            inside: pick(0xe6e6e6, 0x0c0c0c),
            deep: pick(0xd4d4d4, 0x050505),
            post: pick(0xefefef, 0x1c1c1c),
            hole: pick(0xa6a6a6, 0x050505),
            wall: pick(0xf4f3ef, 0x1b1b1c),
            wall_line: pick(0xdcdad3, 0x2e2e30),
            wall_foot: pick(0xe9e7e0, 0x232325),
            lit: pick(0xffffff, 0x4c4c4c),
            shade: pick(0xb3b3b3, 0x090909),
            off: pick(0xc4c4c4, 0x3a3a3a),
        }
    }

    /// For a small picture. In the dark there is little to tell its greys apart by, so they
    /// are lighter than on the stage.
    pub fn small(cx: &App) -> Self {
        let mut own = Self::of(cx);
        if own.dark {
            let lift = |c: &mut Hsla, by: f32| c.l = (c.l * 1.35 + by).min(0.9);
            own.materials.iter_mut().for_each(|c| lift(c, 0.09));
            for c in [&mut own.frame, &mut own.post, &mut own.lit] {
                lift(c, 0.08);
            }
            for c in [&mut own.frame_line, &mut own.wall_line] {
                lift(c, 0.12);
            }
            for c in [&mut own.wall, &mut own.wall_foot] {
                lift(c, 0.02);
            }
        }
        own
    }

    pub fn material(&self, material: Material) -> Hsla {
        self.materials[index(material)]
    }
}

/// A colour written in a file, as `#rgb` or `#rrggbb`.
pub fn hex(text: &str) -> Option<Hsla> {
    let digits = text.trim().strip_prefix('#')?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(rgb(value).into()),
        3 => {
            let (r, g, b) = (value >> 8 & 15, value >> 4 & 15, value & 15);
            Some(rgb((r << 16 | g << 8 | b) * 17).into())
        }
        _ => None,
    }
}

/// The design language's chart series, in their fixed order.
pub fn series(place: usize, cx: &App) -> Option<Hsla> {
    const LIGHT: [u32; 8] = [0x2a78d6, 0xeb6834, 0x1baf7a, 0xeda100, 0xe87ba4, 0x008300, 0x6250d6, 0xe34948];
    const DARK: [u32; 8] = [0x3987e5, 0xd95926, 0x199e70, 0xc98500, 0xd55181, 0x008300, 0x9085e9, 0xe66767];
    let colours = if cx.theme().is_dark() { DARK } else { LIGHT };
    colours.get(place).map(|c| rgb(*c).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_from_files_are_read_or_refused() {
        assert_eq!(hex("#2563eb"), Some(rgb(0x2563eb).into()));
        assert_eq!(hex(" #fff "), Some(rgb(0xffffff).into()));
        for bad in ["", "#", "red", "#12345", "#gggggg", "#é1", "#+12345"] {
            let _ = hex(bad);
        }
        assert_eq!(hex("red"), None);
        assert_eq!(hex("#12345"), None);
    }
}
