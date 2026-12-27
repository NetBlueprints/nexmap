//! Colours that come from a design rather than from the theme.

use gpui_kit::{Hsla, Rgba, rgba};
use nexmap_export::colour;
use nexmap_model::Document;
use nexmap_plan::colour::{DARK_COLOURS, LIGHT_COLOURS};

/// A colour someone chose, or one of the six chart hues.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ink {
    /// Red, green, blue and alpha, a byte each.
    Chosen(u32),
    Hue(usize),
}

impl Ink {
    /// Reads a colour however it is written, so that the screen shows what an export does.
    pub fn parse(text: &str) -> Option<Self> {
        let Some(hex) = text.trim().strip_prefix('#') else {
            // Other programs also write `rgba(37, 99, 235, 0.08)`, and names.
            let [r, g, b] = colour::parse(text)?;
            let solid = (colour::solidity(text) * 255.).round() as u8;
            return Some(Self::Chosen(u32::from_be_bytes([r, g, b, solid])));
        };
        let value = u32::from_str_radix(hex, 16).ok()?;
        let wide = |v: u32| (0..4).rev().fold(0, |out, i| (out << 8) | (((v >> (4 * i)) & 0xf) * 0x11));
        Some(Self::Chosen(match hex.len() {
            3 => wide((value << 4) | 0xf),
            4 => wide(value),
            6 => (value << 8) | 0xff,
            8 => value,
            _ => return None,
        }))
    }

    pub fn hex(self) -> String {
        match self {
            Self::Chosen(v) => format!("#{:06x}", v >> 8),
            Self::Hue(hue) => LIGHT_COLOURS[hue % LIGHT_COLOURS.len()].to_owned(),
        }
    }

    /// The colour to draw with, moved away from the page if it would vanish.
    pub fn on(self, dark: bool) -> Hsla {
        let colour = match self {
            Self::Chosen(v) => Hsla::from(rgba(v)),
            Self::Hue(hue) => {
                let colours = if dark { DARK_COLOURS } else { LIGHT_COLOURS };
                Rgba::try_from(colours[hue % colours.len()]).map(Hsla::from).unwrap_or_default()
            }
        };
        if dark { Hsla { l: colour.l.max(0.42), ..colour } } else { Hsla { l: colour.l.min(0.62), ..colour } }
    }
}

impl From<nexmap_plan::colour::GroupStyle> for Ink {
    fn from(style: nexmap_plan::colour::GroupStyle) -> Self {
        match style.own {
            Some([r, g, b]) => Self::Chosen(u32::from_be_bytes([r, g, b, 0xff])),
            None => Self::Hue(style.hue),
        }
    }
}

/// The colour of a VLAN: its own, or a hue by where it comes in the VLAN list.
pub fn vlan_ink(document: &Document, vlan: u16) -> Ink {
    let found = document.vlans.iter().enumerate().find(|(_, v)| v.vlan_id == i64::from(vlan));
    match found {
        Some((i, v)) => v.color.as_deref().and_then(Ink::parse).unwrap_or(Ink::Hue(i)),
        None => Ink::Hue(usize::from(vlan)),
    }
}

/// Eight colours offered for links, zones and VLANs.
pub const CHOICES: [(&str, &str); 8] = [
    ("Blue", "#2a6fd6"),
    ("Amber", "#dd9000"),
    ("Green", "#00916a"),
    ("Rust", "#c03a1e"),
    ("Sky", "#3ea6e0"),
    ("Pink", "#c86fa6"),
    ("Violet", "#7c5cd6"),
    ("Grey", "#8a8a8a"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_write_a_colour_is_read() {
        assert_eq!(Ink::parse("#fa0"), Some(Ink::Chosen(0xffaa00ff)));
        assert_eq!(Ink::parse(" #112233 "), Some(Ink::Chosen(0x112233ff)));
        assert_eq!(Ink::parse("#11223380"), Some(Ink::Chosen(0x11223380)));
        assert_eq!(Ink::parse("rgba(37, 99, 235, 0.08)"), Some(Ink::Chosen(0x2563eb14)));
        assert_eq!(Ink::parse("rgb(1,2,3)"), Some(Ink::Chosen(0x010203ff)));
        for bad in ["", "#", "nothing", "#12", "#zzzzzz", "rgb(1,2)"] {
            assert_eq!(Ink::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_colour_close_to_the_page_is_still_seen() {
        let (black, white) = (Ink::Chosen(0x0000_00ff), Ink::Chosen(0xffff_ffff));
        assert!(black.on(true).l > 0.4 && white.on(false).l < 0.7);
    }
}
