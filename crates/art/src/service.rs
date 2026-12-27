//! Symbols for what runs on machines, in the family of [`crate::Icon`].
//!
//! Every one is our own drawing of what the thing *does*. None is, or is like, anybody's
//! logo, mascot, letter or colours: where a maker's mark is a whale, there is no whale here.
//! Each says in words what it shows, so that this can be checked.

use crate::{
    icon::{Dot, Glyph, glyph_parts},
    path::Path,
};

/// A drawing and what it is of.
#[derive(Clone, Copy, Debug)]
pub struct Symbol {
    /// The service it was drawn for, or the name of a group.
    pub slug: &'static str,
    /// What the picture shows.
    pub shows: &'static str,
    line: &'static [&'static str],
    tint: &'static str,
    node: &'static [(f32, f32, f32)],
}

impl PartialEq for Symbol {
    fn eq(&self, other: &Self) -> bool {
        self.slug == other.slug
    }
}

impl Symbol {
    pub fn glyph(&self) -> Glyph {
        Glyph {
            line: self.line.iter().map(|d| Path::art(d)).collect(),
            tint: if self.tint.is_empty() { Vec::new() } else { vec![Path::art(self.tint)] },
            node: self.node.iter().map(|&(x, y, r)| Dot { center: [x, y], r }).collect(),
        }
    }

    /// The whole symbol as an SVG in `currentColor`.
    pub fn svg(&self) -> String {
        whole(&glyph_parts(&self.glyph()))
    }

    /// Everything but the node, which can so have a colour of its own.
    pub fn body_svg(&self) -> String {
        whole(&glyph_parts(&Glyph { node: Vec::new(), ..self.glyph() }))
    }

    /// Only the node: the light that is on while the thing runs.
    pub fn node_svg(&self) -> String {
        whole(&glyph_parts(&Glyph { node: self.glyph().node, ..Glyph::default() }))
    }
}

fn whole(inner: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">{inner}</svg>"#)
}

/// The picture of a service: its own, or that of another that does the same, or that of its
/// group. There always is one, also for a service nobody here has heard of.
pub fn symbol(slug: &str, group: &str) -> &'static Symbol {
    own_symbol(slug).or_else(|| find(group)).unwrap_or(&SYMBOLS[0])
}

/// The picture made for a service, if it has one, or shares one with others that do the same.
pub fn own_symbol(slug: &str) -> Option<&'static Symbol> {
    let same = SAME.iter().find(|(from, _)| *from == slug).map(|(_, to)| *to);
    find(same.unwrap_or(slug))
}

fn find(slug: &str) -> Option<&'static Symbol> {
    SYMBOLS.iter().find(|s| s.slug == slug)
}

/// Every drawing, the groups first.
pub fn symbols() -> &'static [Symbol] {
    SYMBOLS
}

// Parts that several share, so that a page is the same page everywhere.
const WINDOW: &str = "M2.5 6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z";
const BAR: &str = "M2.5 8.5h19";
const SCREEN: &str = "M2.5 5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v9.5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z";
const FOOT: &str = "M8 21h8";
const PAGE: &str = "M4.5 4.5a2 2 0 0 1 2-2h7.5l5.5 5.5v11.5a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2z";
const FOLD: &str = "M14 2.5V8h5.5";
const FOLDER: &str =
    "M2.5 6.5a2 2 0 0 1 2-2h4.4l2.6 2.8h8a2 2 0 0 1 2 2v8.2a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z";
const DISC: &str = "M4 6c0-1.66 3.58-3 8-3s8 1.34 8 3-3.58 3-8 3-8-1.34-8-3z";
const DRUM: &str = "M4 6v12c0 1.66 3.58 3 8 3s8-1.34 8-3V6";
const SHORT_DISC: &str = "M2.5 5.5C2.5 4 5.4 3 9 3s6.5 1 6.5 2.5S12.6 8 9 8 2.5 7 2.5 5.5z";
const SHORT_DRUM: &str = "M2.5 5.5v11C2.5 18 5.4 19 9 19";
const SHIELD: &str = "M12 2.5l7.5 3v5.7c0 4.6-3.1 8.4-7.5 10.3-4.4-1.9-7.5-5.7-7.5-10.3V5.5z";
const CLOUD: &str = "M7 19a5 5 0 0 1-.6-9.96A6 6 0 0 1 18 10.1 4.5 4.5 0 0 1 17.5 19z";
const HIGH_CLOUD: &str = "M7.5 13.5a4.3 4.3 0 0 1-.4-8.58A5.4 5.4 0 0 1 17.2 5.8a3.9 3.9 0 0 1-.4 7.7z";
const BUBBLE: &str =
    "M4.5 3.5h15a2 2 0 0 1 2 2V15a2 2 0 0 1-2 2H12l-5 4v-4H4.5a2 2 0 0 1-2-2V5.5a2 2 0 0 1 2-2z";
const BALL: &str = "M21.5 12a9.5 9.5 0 1 1-19 0a9.5 9.5 0 1 1 19 0z";
const SLAB: &str = "M4 15.5h16a1.5 1.5 0 0 1 1.5 1.5v2.5A1.5 1.5 0 0 1 20 21H4a1.5 1.5 0 0 1-1.5-1.5V17A1.5 1.5 0 0 1 4 15.5z";
const HOUSE: &str = "M4 10.2V19a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8.8";
const ROOF: &str = "M2.5 11.5 12 3l9.5 8.5";
const PHONE: &str = "M6 4.5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v15a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2z";
const LETTER: &str = "M2.5 6.5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z";
const FLAP: &str = "M3 6.5l9 6.8 9-6.8";
const CRATE: &str = "M3 8.5h18V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
const GLASS: &str = "M20 14.5a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z";
const HANDLE: &str = "M18.8 17.8l2.9 3";

macro_rules! symbols {
    ($($slug:literal, $shows:literal, [$($line:expr),*], $tint:expr, [$($node:expr),*];)*) => {
        static SYMBOLS: &[Symbol] = &[$(Symbol {
            slug: $slug, shows: $shows, line: &[$($line),*], tint: $tint, node: &[$($node),*],
        }),*];
    };
}

symbols! {
    // ---- groups --------------------------------------------------------------
    "other", "A plain block with a light",
        ["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M8 16h8"],
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", [(12., 9.5, 2.)];
    "machines-virtual", "A machine with two smaller ones on it",
        [SLAB, "M5 3h4a1 1 0 0 1 1 1v7.5H4V4a1 1 0 0 1 1-1z", "M15 3h4a1 1 0 0 1 1 1v7.5h-6V4a1 1 0 0 1 1-1z"],
        "M5 3h4a1 1 0 0 1 1 1v7.5H4V4a1 1 0 0 1 1-1zM15 3h4a1 1 0 0 1 1 1v7.5h-6V4a1 1 0 0 1 1-1z", [(6., 18.25, 1.15)];
    "containers", "A closed crate",
        ["M12 2.8 21 7.4v9.2l-9 4.6-9-4.6V7.4z", "M3 7.4l9 4.6 9-4.6", "M12 12v9.2"],
        "M12 2.8 21 7.4 12 12 3 7.4z", [(7.4, 14.6, 1.4)];
    "network", "One point that reaches four others",
        ["M12 9V5.8", "M12 15v3.2", "M9 12H5.8", "M15 12h3.2",
         "M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z"],
        "M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z", [(12., 3.8, 1.7), (12., 20.2, 1.7), (3.8, 12., 1.7), (20.2, 12., 1.7)];
    "names", "A signpost with two arms",
        ["M12 2.5v19", "M8.5 21.5h7", "M12 4.5h6l3 2.75-3 2.75h-6z", "M12 11.5H6l-3 2.75L6 17h6z"],
        "M12 4.5h6l3 2.75-3 2.75h-6z", [(15.6, 7.25, 1.1)];
    "web-front", "A page in a browser",
        [WINDOW, BAR, "M6 12.5h6", "M6 16h4", "M15 12.2h3.2v4H15z"],
        "M2.5 8.5V6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v2.5z", [(5.6, 6.25, 1.05)];
    "identity", "A person on a card",
        ["M2.5 7a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z",
         "M10.4 10a2.1 2.1 0 1 1-4.2 0a2.1 2.1 0 1 1 4.2 0z", "M5 16a3.3 3.3 0 0 1 6.6 0", "M14.5 13.5h4"],
        "M2.5 7a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z", [(15.4, 9.4, 1.2)];
    "storage", "Two drives, one over the other",
        ["M4.5 3h15a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
         "M4.5 13h15a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2z", "M6.5 7h6", "M6.5 17h6"],
        "M4.5 3h15a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", [(17.8, 7., 1.2), (17.8, 17., 1.2)];
    "backup", "A box, and an arrow into it",
        [CRATE, "M12 2.5v11.8", "M8.4 10.9 12 14.5l3.6-3.6", "M3 8.5 5 4.5h2.4", "M21 8.5l-2-4h-2.4"],
        CRATE, [(17.4, 17.6, 1.15)];
    "media", "A television that plays",
        [SCREEN, FOOT, "M10 6.9l4.8 2.85L10 12.6z"],
        SCREEN, [(18.2, 13.4, 1.05)];
    "photos-files", "A photo in front of another",
        ["M4.5 7.5h11a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2z",
         "M2.8 18.4l4.4-4.6 3.4 3.4 2.2-2.2 4.4 4.2", "M7 4.5l.1-.1A2 2 0 0 1 8.5 3.5h11a2 2 0 0 1 2 2v9a2 2 0 0 1-1.2 1.8"],
        "M4.5 7.5h11a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2z", [(12.8, 11.4, 1.3)];
    "home", "A house with one lit window",
        [ROOF, HOUSE, "M10 21v-5h4v5"], "M12 3l8 7.2V19a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8.8z", [(12., 11.2, 1.4)];
    "monitoring", "A pulse on a screen",
        [SCREEN, FOOT, "M5.8 10.4h2.7l1.9-3.9 3 6.6 1.8-2.7h1.4"], SCREEN, [(18.2, 10.4, 1.15)];
    "databases", "A drum of three layers",
        [DISC, DRUM, "M4 12c0 1.66 3.58 3 8 3s8-1.34 8-3"], DISC, [(12., 18., 1.15)];
    "messaging", "A letter", [LETTER, FLAP], LETTER, [(17.6, 16.2, 1.15)];
    "development", "Two brackets with something between",
        ["M8.4 5.5 2.6 12l5.8 6.5", "M15.6 5.5 21.4 12l-5.8 6.5"], "M8.4 5.5 2.6 12l5.8 6.5h7.2L21.4 12l-5.8-6.5z", [(12., 12., 1.7)];
    "office-work", "A page with a chart in its corner",
        [PAGE, FOLD, "M8 12.5h7.5", "M8 17v-1", "M11.8 17v-1"], PAGE, [(15.4, 16.4, 1.2)];
    "security", "A shield with a light in it",
        [SHIELD, "M12 13v3.4"], SHIELD, [(12., 10., 1.9)];
    "voice", "A handset",
        ["M5 3.5h3.3l1.6 4.6-2.2 1.7a12 12 0 0 0 5.5 5.5l1.7-2.2 4.6 1.6V18a2.5 2.5 0 0 1-2.7 2.5A15.6 15.6 0 0 1 2.5 6.2 2.5 2.5 0 0 1 5 3.5z",
         "M15 3.5a6.3 6.3 0 0 1 5.5 5.5"],
        "M5 3.5h3.3l1.6 4.6-2.2 1.7a12 12 0 0 0 5.5 5.5l1.7-2.2 4.6 1.6V18a2.5 2.5 0 0 1-2.7 2.5A15.6 15.6 0 0 1 2.5 6.2 2.5 2.5 0 0 1 5 3.5z", [(15.2, 8.8, 1.3)];
    "games", "A controller",
        ["M7.5 6.5h9c3 0 4.3 2.6 4.8 6.4.4 3-.2 5.1-2.2 5.1-1.8 0-2.6-1.4-3.6-3h-7c-1 1.6-1.8 3-3.6 3-2 0-2.6-2.1-2.2-5.1.5-3.8 1.8-6.4 4.8-6.4z", "M8.2 9v3.6", "M6.4 10.8H10"],
        "M7.5 6.5h9c3 0 4.3 2.6 4.8 6.4.4 3-.2 5.1-2.2 5.1-1.8 0-2.6-1.4-3.6-3h-7c-1 1.6-1.8 3-3.6 3-2 0-2.6-2.1-2.2-5.1.5-3.8 1.8-6.4 4.8-6.4z", [(16., 10.8, 1.5)];
    "ai", "A chip with a spark in it",
        ["M7.5 5.5h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2z", "M9 5.5v-3", "M15 5.5v-3", "M9 21.5v-3", "M15 21.5v-3", "M2.5 9h3", "M2.5 15h3", "M18.5 9h3", "M18.5 15h3"],
        "M7.5 5.5h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2z", [(12., 12., 2.2)];

    // ---- virtual machines ------------------------------------------------------
    "virtual-machine", "A small screen within a screen",
        [SCREEN, FOOT, "M8.5 6.8h7v5.8h-7z"], "M8.5 6.8h7v5.8h-7z", [(18.4, 13.4, 1.)];
    "proxmox-ve", "A machine that carries a screen and a crate",
        [SLAB, "M4.5 4h6a1 1 0 0 1 1 1v6.5h-8V5a1 1 0 0 1 1-1z", "M17.3 3.4l3.7 2v4.2l-3.7 2-3.7-2V5.4z", "M13.8 5.5l3.5 1.9 3.5-1.9"],
        "M4.5 4h6a1 1 0 0 1 1 1v6.5h-8V5a1 1 0 0 1 1-1z", [(6., 18.25, 1.15), (9.6, 18.25, 1.15)];
    "vmware-esxi", "A machine with one screen behind another on it",
        [SLAB, "M4.5 5.5h8a1 1 0 0 1 1 1v5.2h-10V6.5a1 1 0 0 1 1-1z", "M8 2.7h11.5a1 1 0 0 1 1 1v8h-3.5"],
        "M4.5 5.5h8a1 1 0 0 1 1 1v5.2h-10V6.5a1 1 0 0 1 1-1z", [(6., 18.25, 1.15)];
    "vmware-vcenter", "One desk over three machines",
        ["M8.5 2.5h7a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1z", "M12 8.5v5", "M4.7 15.5v-2h14.6v2", "M2.5 15.5h4.4v6H2.5z", "M9.8 15.5h4.4v6H9.8z", "M17.1 15.5h4.4v6h-4.4z"],
        "M8.5 2.5h7a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1z", [(12., 5.5, 1.2)];
    "hyper-v", "A screen lifted off its machine",
        [SLAB, "M7 2.7h10a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z", "M8 12.6h.01", "M12 12.6h.01", "M16 12.6h.01"],
        "M7 2.7h10a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z", [(6., 18.25, 1.15)];
    "cockpit", "A machine with a dial over it",
        [SLAB, "M4.5 11.7a7.5 7.5 0 0 1 15 0", "M12 11.7l3.4-3.7"], "M4.5 11.7a7.5 7.5 0 0 1 15 0z", [(12., 11.7, 1.4)];
    "xcp-ng", "Two machines, and a screen that changes over",
        ["M2.5 14.5h8v6h-8z", "M13.5 14.5h8v6h-8z", "M8.5 3h7v5.5h-7z", "M5 11.5C5 8 5.5 5.75 8.5 5.75", "M15.5 5.75c3 0 3.5 2.25 3.5 5.2", "M16.9 9.2l2.1 2.1 2.1-2.1"], "M8.5 3h7v5.5h-7z", [(6.5, 17.5, 1.2), (17.5, 17.5, 1.2)];
    "kvm-libvirt", "A screen and the line that starts it",
        ["M4.5 3h15a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z", "M3.5 16.5l2.5 2.25L3.5 21", "M9.5 21h6"], "M4.5 3h15a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z", [(12., 8., 1.7), (19.3, 21., 1.2)];
    "xen-orchestra", "A list of machines and one hand on them",
        ["M2.5 3.5h9V8h-9z", "M2.5 10.5h9V15h-9z", "M2.5 17.5h7V21h-7z", "M11.5 5.75h3a2 2 0 0 1 2 2v4", "M13 13.5l8 3-3.4 1.4L16.2 21.3z"], "M13 13.5l8 3-3.4 1.4L16.2 21.3z", [(5.6, 5.75, 1.1), (5.6, 12.75, 1.1)];
    "incus", "A crate inside a screen",
        [SCREEN, FOOT, "M12 5.2l3.9 2v4.2l-3.9 2-3.9-2V7.2z", "M8.1 7.2l3.9 2 3.9-2"], "M12 5.2l3.9 2v4.2l-3.9 2-3.9-2V7.2z", [(18.4, 13.4, 1.)];

    // ---- containers ------------------------------------------------------------
    "docker", "An open crate with something running in it",
        ["M4 10h16v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z", "M4 10 2 5.5h6L10 10", "M20 10l2-4.5h-6L14 10"],
        "M4 10h16v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z", [(12., 15.5, 1.9)];
    "podman", "Two crates that stand by themselves",
        ["M2.5 11.5h8.5v9H2.5z", "M13 11.5h8.5v9H13z", "M7.7 3h8.6v6H7.7z", "M12 3v2"], "M7.7 3h8.6v6H7.7z", [(6.75, 16., 1.4), (17.25, 16., 1.4)];
    "portainer", "A crate with sliders beside it",
        ["M2.5 8.2 8.2 5l5.7 3.2v7.3l-5.7 3.3-5.7-3.3z", "M2.5 8.2l5.7 3.3 5.7-3.3", "M8.2 11.5v7.3", "M18.5 3v5", "M18.5 13v8", "M16.4 10.5h4.2"],
        "M2.5 8.2 8.2 5l5.7 3.2-5.7 3.3z", [(18.5, 10.5, 1.7)];
    "dockge", "A written list that becomes a crate",
        ["M3.5 2.7h9v8.6h-9z", "M6 5.7h4", "M6 8.4h2.5", "M12 14.5h9V21h-9z", "M16.5 6.5h1.5a1.5 1.5 0 0 1 1.5 1.5v3.2", "M17.2 9.3l2.3 2.3 2.3-2.3"],
        "M12 14.5h9V21h-9z", [(16.5, 17.75, 1.3)];
    "kubernetes", "Crates in their places, and one that moves to another",
        ["M3 3h6.5v6.5H3z", "M3 14.5h6.5V21H3z", "M14.5 14.5H21V21h-6.5z", "M13 6.25h3.25A1.5 1.5 0 0 1 17.75 7.75V11", "M15.4 9l2.35 2.35L20.1 9"],
        "M3 3h6.5v6.5H3zM3 14.5h6.5V21H3zM14.5 14.5H21V21h-6.5z", [(17.75, 17.75, 1.3)];
    "k3s", "Two crates, and one that moves over",
        ["M3 12.5h7.5V20H3z", "M13.5 12.5H21V20h-7.5z", "M6.75 9.5V7a2.5 2.5 0 0 1 2.5-2.5h5.5a2.5 2.5 0 0 1 2.5 2.5v2.5", "M14.9 7.3l2.35 2.35 2.35-2.35"],
        "M3 12.5h7.5V20H3z", [(17.25, 16.25, 1.4)];
    "container-registry", "Crates on shelves",
        ["M3 11h18", "M3 20.5h18", "M5.5 4.5h5V11h-5z", "M13.5 6.5h5V11h-5z", "M5.5 15.5h5v5h-5z", "M13.5 13.8h5v6.7h-5z"],
        "M5.5 4.5h5V11h-5zM13.5 13.8h5v6.7h-5z", [(16., 17.1, 1.2)];
    "watchtower", "A crate with an arrow going round it",
        ["M8 9.3 12 7l4 2.3v4.9l-4 2.3-4-2.3z", "M20.3 9.5A8.8 8.8 0 0 0 4 8.3", "M3.7 14.5A8.8 8.8 0 0 0 20 15.7", "M4 4.3v4.2h4.2", "M20 19.7v-4.2h-4.2"],
        "M8 9.3 12 7l4 2.3v4.9l-4 2.3-4-2.3z", [(12., 11.75, 1.3)];
    "argo-cd", "A branch that ends in a crate",
        ["M5.5 6.7v10.6", "M5.5 12c0-2.5 1.5-4 4-4h2.5", "M14.5 4.5h7v7h-7z", "M14.5 15.5h7", "M14.5 19.5h4"],
        "M14.5 4.5h7v7h-7z", [(5.5, 4.5, 1.9), (5.5, 19.5, 1.9), (18., 8., 1.2)];
    "rancher", "Two yards of crates under one eye",
        ["M2.5 12.5h8.5v8.5H2.5z", "M13 12.5h8.5v8.5H13z", "M5.5 15.5h2.5V18H5.5z", "M16 15.5h2.5V18H16z", "M6.75 12.5V9.5h10.5v3"], "M2.5 12.5h8.5v8.5H2.5zM13 12.5h8.5v8.5H13z", [(12., 5.5, 2.4)];
    "harbor", "A crate that has been checked",
        ["M14 18.7l-2.5 1.3-8.5-4.3V7.2L11.5 3 20 7.2v3.3", "M3 7.2l8.5 4.2L20 7.2", "M11.5 11.4V20", "M15.5 16.5l2.2 2.2 4-4.5"], "M11.5 3 20 7.2l-8.5 4.2L3 7.2z", [(7., 13.8, 1.3)];

    // ---- network ---------------------------------------------------------------
    "router", "A box with aerials",
        ["M4.5 13h15a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2z", "M6.5 13V4", "M17.5 13V4", "M10 8.5a2.8 2.8 0 0 1 4 0", "M12.5 16.5h5"],
        "M4.5 13h15a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2z", [(6.3, 16.5, 1.1)];
    "firewall", "A wall of bricks",
        ["M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", "M3 9h18", "M3 15h18", "M12 3v6", "M8 9v6", "M12 15v6"], "M8 9h13v6H8z", [(14.6, 12., 1.3)];
    "opnsense", "A wall with a gate that lets something through",
        ["M8.2 21H4.5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3.7", "M2.5 9h6.2", "M15.3 9h6.2", "M8.2 21v-8.2a3.8 3.8 0 0 1 7.6 0V21", "M12 3v3", "M2.5 15h5.7", "M15.8 15h5.7"],
        "M8.2 21v-8.2a3.8 3.8 0 0 1 7.6 0V21z", [(12., 15.8, 1.5)];
    "pfsense", "A wall that one arrow passes and one does not",
        ["M9.5 2.5h5v19h-5z", "M9.5 8.8h5", "M9.5 15.2h5", "M2.5 7.5h3.8", "M4.6 5.2 6.9 7.5 4.6 9.8", "M17.2 7.5H21", "M2.5 16.5h2.7"],
        "M9.5 2.5h5v19h-5z", [(5.9, 16.5, 1.4), (21., 7.5, 1.3)];
    "dhcp-server", "A ticket with a number, handed out",
        ["M5 2.5h14v5.2a1.8 1.8 0 0 0 0 3.6v3.2H5v-3.2a1.8 1.8 0 0 0 0-3.6z", "M9 6.5h6", "M9 10.3h3.5", "M12 17v4.5", "M9.5 19.2l2.5 2.5 2.5-2.5"],
        "M5 2.5h14v5.2a1.8 1.8 0 0 0 0 3.6v3.2H5v-3.2a1.8 1.8 0 0 0 0-3.6z", [(15.4, 10.3, 1.2)];
    "vpn-server", "A road into a tunnel",
        ["M2.5 20.5V13a9.5 9.5 0 0 1 19 0v7.5", "M2 20.5h20", "M7 20.5V13.5a5 5 0 0 1 10 0v7", "M12 20.5v-1"], "M7 20.5V13.5a5 5 0 0 1 10 0v7z", [(12., 14.8, 1.6)];
    "wireguard", "A tunnel between two ends",
        ["M7.5 5.5h9.5a3.5 6.5 0 0 1 0 13H7.5", "M11 12a3.5 6.5 0 1 1-7 0a3.5 6.5 0 1 1 7 0z", "M20.5 12h1.5", "M12.5 12H15"], "M7.5 5.5h9.5a3.5 6.5 0 0 1 0 13H7.5z", [(7.5, 12., 1.5)];
    "wg-easy", "A tunnel that people are added to",
        ["M7.5 4.5h8a3.2 5.5 0 0 1 3 4", "M10.7 10a3.2 5.5 0 1 1-6.4 0a3.2 5.5 0 1 1 6.4 0z", "M7.5 15.5h4", "M17.5 13v8", "M13.5 17h8"], "M10.7 10a3.2 5.5 0 1 1-6.4 0a3.2 5.5 0 1 1 6.4 0z", [(7.5, 10., 1.4)];
    "openvpn", "A tunnel with a lock before it",
        ["M2.5 17V11.5a9 9 0 0 1 17.5-3", "M6.8 17v-5a5 5 0 0 1 6-4.9", "M2 17h7", "M13 14h7a1.5 1.5 0 0 1 1.5 1.5v4A1.5 1.5 0 0 1 20 21h-7a1.5 1.5 0 0 1-1.5-1.5v-4A1.5 1.5 0 0 1 13 14z", "M14 14v-1.2a2.5 2.5 0 0 1 5 0V14"],
        "M13 14h7a1.5 1.5 0 0 1 1.5 1.5v4A1.5 1.5 0 0 1 20 21h-7a1.5 1.5 0 0 1-1.5-1.5v-4A1.5 1.5 0 0 1 13 14z", [(16.5, 17.5, 1.3)];
    "tailscale", "A laptop, a phone and a server, joined two by two",
        ["M3 13.5h7.5v5.5H3z", "M1.8 21.3h10", "M16 12.5h4a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1z", "M8 2.7h8v5H8z", "M9.8 7.7 7.5 13.5", "M14.2 7.7l2.4 4.8"],
        "M8 2.7h8v5H8z", [(12., 5.2, 1.2)];
    "netbird", "Three who reach each other within one ring",
        ["M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0z", "M12 8.5 8.5 15h7z"], "M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0z", [(12., 7.8, 1.8), (8., 15.2, 1.8), (16., 15.2, 1.8)];
    "zerotier", "One long switch that far places are plugged into",
        ["M2.5 10h19v5h-19z", "M6 10V5.5", "M12 10V3.5", "M18 10V5.5", "M8.5 15v3.5", "M15.5 15v3.5"], "M2.5 10h19v5h-19z", [(6., 4.2, 1.5), (18., 4.2, 1.5), (8.5, 20., 1.5), (15.5, 20., 1.5), (12., 12.5, 1.1)];
    "headscale", "A desk that keeps three devices joined",
        ["M12 13.5V9.8", "M8.6 16l-3 2", "M15.4 16l3 2", "M9 15.3a3 3 0 1 1 6 0a3 3 0 1 1-6 0z", "M8.5 3h7v5.2h-7z"], "M8.5 3h7v5.2h-7z", [(4.2, 19., 1.8), (19.8, 19., 1.8), (12., 15.3, 1.1)];
    "freeradius", "A radio signal that has been let in",
        ["M2.5 9a13.5 13.5 0 0 1 19 0", "M6 13a8.5 8.5 0 0 1 10-1.5", "M12.5 17.5l3 3 5.5-6.5"], "", [(8.5, 18., 2.)];
    "unifi-network", "A dish of light over the ports it looks after",
        ["M2.5 14.5h19v6h-19z", "M6.5 14.5v2.3", "M10.2 14.5v2.3", "M13.9 14.5v2.3", "M17.6 14.5v2.3", "M6 10a6 3 0 0 1 12 0z", "M8 5.2a5.8 5.8 0 0 1 8 0"],
        "M2.5 14.5h19v6h-19z", [(12., 8.7, 1.1)];
    "mikrotik-routeros", "A row of ports and a line to type in",
        ["M2.5 4h19v7h-19z", "M6.5 4v3", "M10.2 4v3", "M13.9 4v3", "M17.6 4v3", "M4 15.2l3 2.6-3 2.6", "M10 20.4h7"], "M2.5 4h19v7h-19z", [(20., 20.4, 1.2)];
    "openwrt", "A router with a spanner on it",
        ["M4.5 14.5h15a2 2 0 0 1 2 2V19a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-2.5a2 2 0 0 1 2-2z", "M6 14.5V9.5", "M20 3.6l-2.8 2.8-1.7-1.7 2.8-2.8a4.2 4.2 0 0 0-5.3 5.3L10 10.2l2 2 3-3a4.2 4.2 0 0 0 5-5.6z"],
        "M4.5 14.5h15a2 2 0 0 1 2 2V19a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-2.5a2 2 0 0 1 2-2z", [(6.3, 17.75, 1.1), (9.7, 17.75, 1.1)];
    "ntp-server", "A clock that others follow",
        ["M18.5 9.5a6.5 6.5 0 1 1-13 0a6.5 6.5 0 1 1 13 0z", "M12 5.8v3.7l2.5 1.6", "M12 16v2", "M5 21v-1.5A1.5 1.5 0 0 1 6.5 18h11a1.5 1.5 0 0 1 1.5 1.5V21"], "M18.5 9.5a6.5 6.5 0 1 1-13 0a6.5 6.5 0 1 1 13 0z", [(5., 21., 1.3), (12., 21., 1.3), (19., 21., 1.3)];
    "netbox", "A cabinet beside the list of what is in it",
        ["M3 2.5h8.5v19H3z", "M3 7h8.5", "M3 11.5h8.5", "M3 16h8.5", "M15 4.8h6.5", "M15 9.3h6.5", "M15 13.8h4", "M15 18.3h5.5"], "M3 7h8.5v4.5H3z", [(7.25, 9.25, 1.1)];
    "guacamole", "A far screen seen in a near one",
        ["M2.5 4.5a1.5 1.5 0 0 1 1.5-1.5h16a1.5 1.5 0 0 1 1.5 1.5V11", "M2.5 4.5V15A1.5 1.5 0 0 0 4 16.5h4.5", "M12.5 13.5h9v7.5h-9z", "M6 7.2l2.7 2.5L6 12.2", "M5 21h4"], "M12.5 13.5h9v7.5h-9z", [(17., 17.25, 1.3)];
    "windows-rds", "Two desks on one machine far away",
        ["M2.5 3h8v6h-8z", "M13.5 3h8v6h-8z", "M6.5 9v3.5h11V9", "M12 12.5v3", SLAB], "M2.5 3h8v6h-8zM13.5 3h8v6h-8z", [(6., 18.25, 1.15)];
    "meshcentral", "A hand on three far screens",
        ["M2.5 4h7v5.5h-7z", "M14.5 4h7v5.5h-7z", "M2.5 14.5h7V20h-7z", "M14 13.5l7.3 3-3.2 1.3-1.3 3.2z"], "M14 13.5l7.3 3-3.2 1.3-1.3 3.2z", [(6., 6.75, 1.2)];

    // ---- names -----------------------------------------------------------------
    "dns-server", "A signpost with an address on it",
        ["M12 2.5v2", "M12 12.5v9", "M8 21.5h8", "M3 4.5h14.5l3.5 4-3.5 4H3z", "M10 8.5h5.5"], "M3 4.5h14.5l3.5 4-3.5 4H3z", [(6.6, 8.5, 1.3)];
    "pi-hole", "A funnel that lets one through and keeps the rest",
        ["M2.5 7.5h19l-7 7v4.5l-5 2.5v-7z"], "M2.5 7.5h19l-7 7v4.5l-5 2.5v-7z", [(6.5, 3.6, 1.4), (12., 3.6, 1.4), (17.5, 3.6, 1.4), (12., 11.2, 1.4)];
    "adguard-home", "A loudspeaker, struck out",
        ["M4.5 9.5v4a1 1 0 0 0 1 1h2.7l7.3 4v-14l-7.3 4H5.5a1 1 0 0 0-1 1z", "M9 14.8l1 5.2", "M3 3l18 18"], "M4.5 9.5v4a1 1 0 0 0 1 1h2.7l7.3 4v-14l-7.3 4H5.5a1 1 0 0 0-1 1z", [(19.8, 11.5, 1.4)];
    "unbound", "A tree followed from its root to one leaf",
        ["M12 6v3.5", "M12 9.5H5.5V13", "M12 9.5v3.5", "M12 9.5h6.5V13", "M18.5 17v1.5h-6.5"], "", [(12., 4., 2.), (5.5, 15., 1.6), (12., 15., 1.6), (18.5, 15., 2.), (10.3, 18.5, 1.4)];
    "bind", "An address book",
        ["M6.5 2.5H18a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H6.5z", "M3.5 6.5h3", "M3.5 12h3", "M3.5 17.5h3", "M10.3 9h5.5", "M10.3 13h5.5"], "M6.5 2.5H18a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H6.5z", [(13., 17., 1.2)];
    "dnsmasq", "A small sign on one post, and a ticket",
        ["M7.5 3v18.5", "M4.5 21.5h6", "M7.5 4.5h9l3 3-3 3h-9z", "M13 15h8v5.5h-8z", "M15.5 17.75h1"], "M7.5 4.5h9l3 3-3 3h-9z", [(11.5, 7.5, 1.2), (18.6, 17.75, 1.)];
    "powerdns", "A sign that points into a drum of data",
        ["M2.5 3.5h9l3 3-3 3h-9z", "M6 9.5v12", "M11 14.2c0-1.2 2.3-2 5-2s5.2.8 5.2 2-2.4 2-5.2 2-5-.8-5-2z", "M11 14.2v5.3c0 1.2 2.3 2 5 2s5.2-.8 5.2-2v-5.3"], "M2.5 3.5h9l3 3-3 3h-9z", [(6., 6.5, 1.2)];
    "technitium-dns", "A signpost on a page",
        [WINDOW, "M9 7.5v9.5", "M9 8.5h6.5l2 2-2 2H9z", "M6.5 17h5"], WINDOW, [(16.8, 16.6, 1.2)];
    "cloudflare-dns", "The globe, with a label on it",
        ["M9.5 17.3A7.6 7.6 0 1 1 17.5 8.5", "M2.7 10h9", "M10 2.5c-2.2 2-3.2 4.5-3.2 7.5s1 5.4 2.7 7.3", "M10 2.5c1.7 1.5 2.7 3.3 3.1 5.5", "M12 12h6.5l3 3.5-3 3.5H12z"], "M12 12h6.5l3 3.5-3 3.5H12z", [(15., 15.5, 1.2)];
    "ddns-updater", "A label that is written again and again",
        ["M3 10h9.5l4 4-4 4H3z", "M20.5 9A7 7 0 0 0 8 5.5", "M7.5 2.5v3.5H11"], "M3 10h9.5l4 4-4 4H3z", [(6.8, 14., 1.3)];

    // ---- web -------------------------------------------------------------------
    "reverse-proxy", "One way in and three out",
        ["M9.5 3h4v18h-4z", "M2.5 12h7", "M13.5 6.5h5", "M13.5 12h5", "M13.5 17.5h5"], "M9.5 3h4v18h-4z", [(20.2, 6.5, 1.6), (20.2, 12., 1.6), (20.2, 17.5, 1.6)];
    "nginx", "A page whose requests go three ways",
        ["M3 4a1.5 1.5 0 0 1 1.5-1.5h15A1.5 1.5 0 0 1 21 4v7.5H3z", "M3 6.5h18", "M12 11.5v3", "M4.5 18v-1.5a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2V18", "M12 14.5V18"], "M3 6.5h18v5H3z", [(4.5, 20., 1.7), (12., 20., 1.7), (19.5, 20., 1.7)];
    "nginx-proxy-manager", "A list of names, each with its arrow",
        ["M2.5 3.5h8v4.5h-8z", "M2.5 10h8v4.5h-8z", "M2.5 16.5h8V21h-8z", "M13.5 5.75h5", "M13.5 12.25h5", "M13.5 18.75h5"], "M2.5 10h8v4.5h-8z", [(20.2, 5.75, 1.5), (20.2, 12.25, 1.5), (20.2, 18.75, 1.5)];
    "traefik", "A fork in the road with a light at it",
        ["M9 21.5V16L3.5 9.5V3", "M15 21.5V16l5.5-6.5V3", "M8.5 3v4.7L12 12l3.5-4.3V3", "M12 21v-1.5"], "M9 21.5V16L3.5 9.5V3h5v4.7L12 12l3.5-4.3V3h5v6.5L15 16v5.5z", [(12., 16.2, 1.4)];
    "caddy", "A page with a seal on it",
        ["M12 18.5H4.5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v3.5", BAR, "M6 12.5h4", "M20.8 14.3a3.3 3.3 0 1 1-6.6 0a3.3 3.3 0 1 1 6.6 0z", "M15.5 17.2v4.6l2-1.3 2 1.3v-4.6"], "M20.8 14.3a3.3 3.3 0 1 1-6.6 0a3.3 3.3 0 1 1 6.6 0z", [(17.5, 14.3, 1.1)];
    "haproxy", "A pair of scales, level",
        ["M12 4v17", "M8 21h8", "M4.5 7h15", "M4.5 7 2 13.5h5z", "M19.5 7 17 13.5h5z", "M2 13.5a2.5 2.5 0 0 0 5 0", "M17 13.5a2.5 2.5 0 0 0 5 0"], "M4.5 7 2 13.5a2.5 2.5 0 0 0 5 0zM19.5 7 17 13.5a2.5 2.5 0 0 0 5 0z", [(12., 4.2, 1.7)];
    "apache-httpd", "A page on a serving tray",
        ["M6 2.5h12V14H6z", "M9 6h6", "M9 9.5h3.5", "M2.5 17.5h19", "M5 17.5a7 3.5 0 0 0 14 0"], "M6 2.5h12V14H6z", [(15.2, 9.5, 1.1)];
    "iis", "A page from a machine",
        ["M5.5 2.5h13a1 1 0 0 1 1 1v8.3h-15V3.5a1 1 0 0 1 1-1z", "M4.5 6h15", "M12 11.8v3.7", SLAB], "M4.5 6h15v5.8h-15z", [(6., 18.25, 1.15)];
    "tomcat", "A page with a cup on it",
        [WINDOW, BAR, "M7 11.3h7.5v2.7a2.7 2.7 0 0 1-2.7 2.7H9.7A2.7 2.7 0 0 1 7 14z", "M14.5 12.3h1.2a1.4 1.4 0 0 1 0 2.8h-1.3"], "M7 11.3h7.5v2.7a2.7 2.7 0 0 1-2.7 2.7H9.7A2.7 2.7 0 0 1 7 14z", [(5.6, 6.25, 1.05)];
    "cloudflare-tunnel", "A way out through a tunnel",
        ["M2.5 21V12.5a9.5 9.5 0 0 1 19 0V21", "M7.5 21v-8a4.5 4.5 0 0 1 9 0v8", "M2.5 21h5", "M16.5 21h5", "M12 21v-3"], "M2.5 21V12.5a9.5 9.5 0 0 1 19 0V21h-5v-8a4.5 4.5 0 0 0-9 0v8z", [(12., 14., 1.7)];
    "varnish", "A page with a copy ready behind it",
        ["M2.5 8h13v12.5h-13z", "M2.5 11.7h13", "M7 4.5V3.5h14.5V16h-2.5", "M9.8 13.7l-1.8 2.4h2.6l-1.7 2.3"], "M2.5 8h13v12.5h-13z", [(18.4, 7.4, 1.2)];
    "squid", "A page fetched for somebody inside",
        ["M12 2.5h9.5v8H12z", "M12 5.5h9.5", "M9.5 15.5a3 3 0 1 1-6 0", "M9 14.5a2.7 2.7 0 1 1-5.4 0a2.7 2.7 0 1 1 5.4 0z", "M2.5 21.5a4 4 0 0 1 7.8 0", "M17 13.5v2a3 3 0 0 1-3 3h-1.5"], "M12 5.5h9.5v5H12z", [(6.3, 7., 1.5)];
    "wordpress", "A page and the pen that writes it",
        ["M12.5 20H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v4", "M6.5 7.5h8.5", "M6.5 11.5h5", "M20.2 11.8l1.7 1.7-6.6 6.6-2.5.8.8-2.5z"], "M20.2 11.8l1.7 1.7-6.6 6.6-2.5.8.8-2.5z", [(7.5, 16., 1.3)];
    "ghost", "A page that goes out as a letter",
        ["M4 2.5h12v8H4z", "M7 6h6", "M9.5 13h12v8.5h-12z", "M9.5 13.5l6 4.5 6-4.5", "M4 14v4h2.5"], "M9.5 13h12v8.5h-12z", [(19.4, 6., 1.4)];
    "homepage", "A start page of tiles",
        [WINDOW, "M6 7.5h5v4H6z", "M6 14.5h5v2.5H6z", "M14 7.5h4v2.5h-4z", "M14 13h4v4h-4z"], "M6 7.5h5v4H6zM14 13h4v4h-4z", [(16., 15., 1.1)];
    "homarr", "Tiles, one being put in its place",
        ["M3 3h7.5v7.5H3z", "M3 13.5h7.5V21H3z", "M13.5 13.5H21V21h-7.5z", "M15.5 2.7l5.8 2-2 5.8-5.8-2z"], "M15.5 2.7l5.8 2-2 5.8-5.8-2z", [(6.75, 17.25, 1.3)];
    "dashy", "A start page with lights for what is up",
        [WINDOW, BAR, "M10 12.3h7.5", "M10 16.3h5"], "M2.5 8.5V6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v2.5z", [(6.5, 12.3, 1.3), (6.5, 16.3, 1.3)];
    "heimdall", "Tiles, and a star on one",
        ["M3 3h7.5v7.5H3z", "M13.5 13.5H21V21h-7.5z", "M3 13.5h7.5V21H3z", "M17.25 2.6l1.4 2.9 3.2.4-2.3 2.2.6 3.2-2.9-1.6-2.9 1.6.6-3.2-2.3-2.2 3.2-.4z"], "M17.25 2.6l1.4 2.9 3.2.4-2.3 2.2.6 3.2-2.9-1.6-2.9 1.6.6-3.2-2.3-2.2 3.2-.4z", [(6.75, 6.75, 1.3)];
    "matomo", "Visits to a page, counted",
        [WINDOW, BAR, "M7 17v-2", "M10.7 17v-4.5", "M14.4 17v-3"], WINDOW, [(18., 12.4, 1.2)];

    // ---- identity ----------------------------------------------------------------
    "directory-server", "People in the order they belong to",
        ["M14.2 5a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", "M12 7.2v4.3", "M5.5 15v-1.5a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2V15", "M7.7 17.3a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", "M20.7 17.3a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z"], "M14.2 5a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", [(12., 17.3, 1.5), (12., 11.5, 1.)];
    "openldap", "Names in branches, on a card",
        ["M4.5 3h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M7 7v9.5", "M7 11.5h4.5", "M7 16.5h4.5", "M14.5 11.5h3.5", "M14.5 16.5h2.5", "M10.5 7H15"], "M4.5 3h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", [(7., 7., 1.4)];
    "lldap", "A short list of people",
        ["M8.3 6.5a2.3 2.3 0 1 1-4.6 0a2.3 2.3 0 1 1 4.6 0z", "M2.5 13.5a3.5 3.5 0 0 1 7 0", "M13 5.5h8.5", "M13 10.5h6", "M6 18.5h15.5"], "M2.5 13.5a3.5 3.5 0 0 1 7 0z", [(3.2, 18.5, 1.3), (6., 6.5, 0.9)];
    "freeipa", "People and machines under one rule",
        ["M9.2 8.5a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", "M3 15.5a4 4 0 0 1 8 0", "M13.5 7h7.5v8.5h-7.5z", "M2.5 3h19", "M2.5 19.5h19"], "M13.5 7h7.5v8.5h-7.5z", [(17.25, 11.25, 1.4)];
    "active-directory", "A book of people",
        ["M5 2.5h13.5a1.5 1.5 0 0 1 1.5 1.5v13H6a2 2 0 0 0-2 2.2V4.5a2 2 0 0 1 1-2z", "M4 19.3a2.2 2.2 0 0 0 2.2 2.2H20", "M14 7.8a2 2 0 1 1-4 0a2 2 0 1 1 4 0z", "M8.7 13.5a3.3 3.3 0 0 1 6.6 0"], "M5 2.5h13.5a1.5 1.5 0 0 1 1.5 1.5v13H4V4.5a2 2 0 0 1 1-2z", [(17., 5.6, 1.)];
    "entra-id", "A person signed in from afar",
        [CLOUD, "M14 11.2a2 2 0 1 1-4 0a2 2 0 1 1 4 0z", "M8.7 16.3a3.3 3.3 0 0 1 6.6 0"], CLOUD, [(17.8, 14.5, 1.1)];
    "ad-certificate-services", "A certificate with a ribbon",
        ["M10 17.5H4.5a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2V9", "M6 8h8", "M6 12h4", "M20.5 13.5a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z", "M15 16.7V21.5l2-1.3 2 1.3v-4.8"], "M20.5 13.5a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z", [(17., 13.5, 1.2)];
    "keycloak", "One key for several doors",
        ["M10.7 7a4.1 4.1 0 1 1-8.2 0a4.1 4.1 0 1 1 8.2 0z", "M10.7 7h10.8v3.5", "M17.5 7v2.8", "M3 21.5V15h4.5v6.5", "M9.8 21.5V15h4.5v6.5", "M16.6 21.5V15h4.5v6.5"], "M10.7 7a4.1 4.1 0 1 1-8.2 0a4.1 4.1 0 1 1 8.2 0z", [(6.6, 7., 1.4)];
    "authentik", "A door that asks who is there",
        ["M5 21.5V4.5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v17", "M3 21.5h18", "M14 8a2 2 0 1 1-4 0a2 2 0 1 1 4 0z", "M8.7 14a3.3 3.3 0 0 1 6.6 0"], "M5 21.5V4.5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v17z", [(15.6, 17.6, 1.2)];
    "authelia", "A code on a phone as a second proof",
        [PHONE, "M9.5 14.5h5", "M9.5 9.5V8.3a2.5 2.5 0 0 1 5 0v1.2", "M9 9.5h6v5H9z"], "M9 9.5h6v5H9z", [(9.4, 18., 1.), (12., 18., 1.), (14.6, 18., 1.)];
    "okta", "A card that has been checked",
        ["M12 17.5H4.5a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2V10", "M10 9.3a1.9 1.9 0 1 1-3.8 0a1.9 1.9 0 1 1 3.8 0z", "M5.3 14.5a2.9 2.9 0 0 1 5.6 0", "M14.5 17.5l2.5 2.5 4.5-5.2"], "M2.5 6.5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2V10l-6 7.5h-11a2 2 0 0 1-2-2z", [(15.5, 8.8, 1.2)];

    // ---- storage -----------------------------------------------------------------
    "file-server", "A shared folder on a machine",
        ["M4 4.5a1.5 1.5 0 0 1 1.5-1.5h3.7l2 2.2h7.3A1.5 1.5 0 0 1 20 6.7v5.1H4z", "M12 11.8v3.7", SLAB], "M4 4.5a1.5 1.5 0 0 1 1.5-1.5h3.7l2 2.2h7.3A1.5 1.5 0 0 1 20 6.7v5.1H4z", [(6., 18.25, 1.15)];
    "nas", "A box with four drives",
        ["M4.5 3h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M6.5 7v6.5", "M10.2 7v6.5", "M13.9 7v6.5", "M17.6 7v6.5", "M2.5 16.8h19"], "M2.5 16.8V5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v11.8z", [(17.6, 19., 1.05)];
    "truenas", "Drives that keep pictures of earlier times",
        ["M3 11.5h13V21H3z", "M3 16.25h13", "M6.5 8V7h13.5v10.5h-1", "M10.5 3.5H21.5", "M6 13.9h3.5", "M6 18.6h3.5"], "M3 11.5h13V21H3z", [(13., 13.9, 1.1), (13., 18.6, 1.1)];
    "synology-dsm", "A small box with two drives",
        ["M5.5 3h13a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M7 6.5h4v8.5H7z", "M13 6.5h4v8.5h-4z", "M7 18.2h3"], "M7 6.5h4v8.5H7zM13 6.5h4v8.5h-4z", [(16.5, 18.2, 1.1)];
    "qnap-qts", "A box with drives and a display",
        ["M4.5 3h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M6 6.7h7v3.6H6z", "M6.5 14v3.5", "M10.2 14v3.5", "M13.9 14v3.5", "M17.6 14v3.5"], "M6 6.7h7v3.6H6z", [(17.5, 8.5, 1.3)];
    "unraid", "Drives of different sizes in one row",
        ["M3 13h4.5v8H3z", "M9.75 8h4.5v13h-4.5z", "M16.5 3H21v18h-4.5z"], "M9.75 8h4.5v13h-4.5z", [(5.25, 18., 1.1), (12., 18., 1.1), (18.75, 18., 1.1)];
    "openmediavault", "A drive in an ordinary computer",
        ["M6 2.5h12a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 20V4A1.5 1.5 0 0 1 6 2.5z", "M7.5 6h9", "M8 11h8v6.5H8z"], "M8 11h8v6.5H8z", [(12., 14.25, 1.3)];
    "samba", "A folder that two screens share",
        ["M5.5 11.5V9A1.5 1.5 0 0 1 7 7.5", "M7 4a1 1 0 0 1 1-1h3l1.7 1.8H16a1 1 0 0 1 1 1V10H7z", "M2.5 13h7.5v5.5H2.5z", "M14 13h7.5v5.5H14z", "M4.5 21.5h3.5", "M16 21.5h3.5", "M17 7.5a1.5 1.5 0 0 1 1.5 1.5v1.5"], "M7 4a1 1 0 0 1 1-1h3l1.7 1.8H16a1 1 0 0 1 1 1V10H7z", [(12., 7.4, 1.1)];
    "nfs-server", "A folder that is lent out",
        ["M2.5 5a1.5 1.5 0 0 1 1.5-1.5h3.7l2 2.2H16A1.5 1.5 0 0 1 17.5 7.2v5.3H2.5z", "M6 17.5h13.5", "M16.7 14.7l2.8 2.8-2.8 2.8"], "M2.5 5a1.5 1.5 0 0 1 1.5-1.5h3.7l2 2.2H16A1.5 1.5 0 0 1 17.5 7.2v5.3H2.5z", [(3.5, 17.5, 1.3)];
    "iscsi-target", "A drive on a long lead",
        ["M4 3h10a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 14 15H4a1.5 1.5 0 0 1-1.5-1.5v-9A1.5 1.5 0 0 1 4 3z", "M6 11h3", "M9 15v2.5a3 3 0 0 0 3 3h4", "M16 18.2h5v4.6h-5z"], "M4 3h10a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 14 15H4a1.5 1.5 0 0 1-1.5-1.5v-9A1.5 1.5 0 0 1 4 3z", [(12., 7., 1.4)];
    "minio", "Pigeonholes with things in them",
        ["M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", "M3 12h18", "M9 3v9", "M15 12v9", "M13.5 9h4", "M6.5 18h4.5"], "M3 12h12v9H5a2 2 0 0 1-2-2z", [(6., 8., 1.4), (18., 17., 1.4)];
    "ceph", "One drum held by three machines",
        ["M6.5 4.5C6.5 3.4 9 2.5 12 2.5s5.5.9 5.5 2-2.5 2-5.5 2-5.5-.9-5.5-2z", "M6.5 4.5V9c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2V4.5", "M12 11v5", "M7.5 10.5 5 16", "M16.5 10.5 19 16", "M2.5 16h5v5h-5z", "M9.5 16h5v5h-5z", "M16.5 16h5v5h-5z"], "M6.5 4.5V9c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2V4.5z", [(5., 18.5, 1.), (12., 18.5, 1.), (19., 18.5, 1.)];
    "syncthing", "Two folders kept the same",
        ["M2.5 4a1 1 0 0 1 1-1h2.7l1.5 1.7h3.8a1 1 0 0 1 1 1v5.8h-10z", "M11.5 13.5a1 1 0 0 1 1-1h2.7l1.5 1.7h3.8a1 1 0 0 1 1 1V21h-10z", "M16 4.5h1.5a2 2 0 0 1 2 2V9", "M8 19.5H6.5a2 2 0 0 1-2-2V15"], "M11.5 13.5a1 1 0 0 1 1-1h2.7l1.5 1.7h3.8a1 1 0 0 1 1 1V21h-10z", [(15.8, 4.5, 1.3), (8.2, 19.5, 1.3)];
    "sftpgo", "Files that go up and come down",
        [PAGE, FOLD, "M9 17v-5.5", "M7 13.3l2-2 2 2", "M14.5 11.3v5.5", "M12.5 15l2 2 2-2"], PAGE, [(8.5, 7., 1.2)];

    // ---- backup --------------------------------------------------------------------
    "backup-server", "A box, and time turned back",
        ["M3 13.5h18v6a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 19.5z", "M10 17.2h4", "M6.8 7.5a5.2 5.2 0 1 1 1.7 3", "M6.3 3.7v4h4", "M12 5.2v2.5l1.7 1"], "M3 13.5h18v6a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 19.5z", [(17.6, 17.2, 1.1)];
    "proxmox-backup-server", "A screen put away in a box",
        ["M7 2.5h10a1 1 0 0 1 1 1v5.5a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1z", "M2.5 13.5h5l1.5 2.5h6l1.5-2.5h5v6a1.5 1.5 0 0 1-1.5 1.5H4a1.5 1.5 0 0 1-1.5-1.5z"], "M7 2.5h10a1 1 0 0 1 1 1v5.5a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1z", [(12., 6.25, 1.3), (12., 13., 1.)];
    "veeam-backup", "Copies in a row, the last one checked",
        ["M2.5 7h8.5v12H2.5z", "M8 7V4.5h8.5v3.5", "M20.5 14.5a4 4 0 1 1-8 0a4 4 0 1 1 8 0z", "M14.8 14.6l1.3 1.3 2.3-2.7", "M16.5 4.5"], "M2.5 7h8.5v12H2.5z", [(6.75, 13., 1.4)];
    "restic", "A box with a lock on it",
        ["M3 9.5h18V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", "M3 9.5 5.5 4h13L21 9.5", "M12 15.5v2"], "M3 9.5h18V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", [(12., 14.3, 1.7)];
    "borg", "Blocks, with those that repeat kept once",
        ["M3 13h5.5v5.5H3z", "M9.25 13h5.5v5.5h-5.5z", "M15.5 13H21v5.5h-5.5z", "M3 3.5h5.5V9H3z", "M12.5 6.25h3.3", "M18 9.2V6.75"], "M3 13h5.5v5.5H3zM9.25 13h5.5v5.5h-5.5zM15.5 13H21v5.5h-5.5z", [(18.2, 6.25, 1.5), (5.75, 6.25, 1.1)];
    "kopia", "Snapshots in a row",
        ["M2.5 8h7v8h-7z", "M12 6h2v12h-2", "M16.8 4h2v16h-2", "M4.5 21h6"], "M2.5 8h7v8h-7z", [(6., 12., 1.4)];
    "duplicati", "A box sent up to the cloud",
        [HIGH_CLOUD, "M12 21.5v-10.5", "M9.2 13.8 12 11l2.8 2.8", "M7 21.5h10"], HIGH_CLOUD, [(12., 7.6, 1.2)];
    "time-machine", "A laptop as it was before",
        ["M5 9.5V6a1.5 1.5 0 0 1 1.5-1.5h11A1.5 1.5 0 0 1 19 6v9.5H9", "M2.5 19.5h19", "M2.7 12.5a3.6 3.6 0 1 1 1 2.6", "M2.3 9.8v2.9h2.9"], "M5 6A1.5 1.5 0 0 1 6.5 4.5h11A1.5 1.5 0 0 1 19 6v9.5H9z", [(6.2, 12.4, 1.1)];
    "backblaze-b2", "A copy in another building",
        ["M10.5 21V5a1.5 1.5 0 0 1 1.5-1.5h7.5A1.5 1.5 0 0 1 21 5v16", "M8.5 21h13.5", "M14 7.5h3.5", "M14 11.5h3.5", "M2 14.5h5.5", "M5.3 12.2l2.3 2.3-2.3 2.3"], "M10.5 21V5a1.5 1.5 0 0 1 1.5-1.5h7.5A1.5 1.5 0 0 1 21 5v16z", [(15.75, 16.3, 1.4)];

    // ---- media -----------------------------------------------------------------------
    "jellyfin", "A clapperboard",
        ["M3 10h18v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", "M3 10 2.5 6.5 19.5 3l.6 3.5z", "M7.8 5.5l2.3 3", "M13 4.4l2.3 3"], "M3 10h18v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", [(12., 15.5, 1.8)];
    "plex", "A strip of film",
        ["M4.5 3h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M7 3v18", "M17 3v18", "M7 12h10", "M2.5 9H7", "M2.5 15H7", "M17 9h4.5", "M17 15h4.5"], "M7 3h10v9H7z", [(12., 7.5, 1.4)];
    "emby", "A reel of film",
        ["M20 11a8 8 0 1 1-16 0a8 8 0 1 1 16 0z", "M12 19h9.5", "M12 7h.01", "M8.2 13.2h.01", "M15.8 13.2h.01"], "M20 11a8 8 0 1 1-16 0a8 8 0 1 1 16 0z", [(12., 11., 1.6)];
    "navidrome", "A record on its player",
        ["M4.5 3h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M15.5 12a5 5 0 1 1-10 0a5 5 0 1 1 10 0z", "M18.5 6.5v7l-2 2.5"], "M15.5 12a5 5 0 1 1-10 0a5 5 0 1 1 10 0z", [(10.5, 12., 1.4)];
    "audiobookshelf", "A book with headphones on",
        ["M6.5 10.5h11v11h-11z", "M9.5 10.5v11", "M3.5 14.5V11a8.5 8.5 0 0 1 17 0v3.5", "M3.5 12.5v3.5", "M20.5 12.5v3.5"], "M6.5 10.5h11v11h-11z", [(13.6, 16., 1.4)];
    "kavita", "A page of a comic",
        ["M5 2.5h14a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 20V4A1.5 1.5 0 0 1 5 2.5z", "M3.5 10.5 20.5 8", "M11 9.5v12", "M11 16h9.5"], "M11 9.5l9.5-1.5v8H11z", [(8., 6.2, 1.3)];
    "calibre-web", "Books on a shelf",
        ["M2.5 20.5h19", "M4 5h4v15.5H4z", "M8 3h4v17.5H8z", "M13.8 6.3l3.7-1 3.7 14.2-3.7 1z"], "M8 3h4v17.5H8z", [(6., 9., 1.05), (10., 7., 1.05)];
    "sonarr", "A television with its episodes listed",
        ["M3.5 3h17a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-17a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z", "M7 17.2h14.5", "M7 21h10"], "M3.5 3h17a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-17a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z", [(3.6, 17.2, 1.2), (3.6, 21., 1.2), (12., 8., 1.5)];
    "radarr", "A film looked for in a list",
        ["M3 3.5h11.5v7.5H3z", "M6 3.5V11", "M3 15h5", "M3 19.5h6", GLASS, HANDLE], "M3 3.5h11.5v7.5H3z", [(15.5, 14.5, 1.3)];
    "lidarr", "A note beside a list",
        ["M8.5 17.5V5l8-2v4.5l-8 2", "M8.5 17.5a2.7 2.7 0 1 1-5.4 0a2.7 2.7 0 1 1 5.4 0z", "M13.5 13h8", "M13.5 17h8", "M13.5 21h5"], "M8.5 17.5a2.7 2.7 0 1 1-5.4 0a2.7 2.7 0 1 1 5.4 0z", [(20., 6., 1.4)];
    "prowlarr", "One glass over several lists",
        ["M14.5 9.5a6 6 0 1 1-12 0a6 6 0 1 1 12 0z", "M13 14l6.5 6.5", "M6 8h5", "M6 11.3h3", "M17.5 4.5h4", "M17.5 9h4"], "M14.5 9.5a6 6 0 1 1-12 0a6 6 0 1 1 12 0z", [(11.4, 11.3, 1.)];
    "bazarr", "Words under a picture",
        [WINDOW, "M6 16.5h4", "M13 16.5h5", "M8.5 12.5h7"], WINDOW, [(12., 8., 1.4)];
    "jellyseerr", "A film that somebody asks for",
        ["M12 20H4.5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v5", "M9.5 8.3l4.7 2.7-4.7 2.8z", "M18.5 14.5v7", "M15 18h7"], "M12 20H4.5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v5z", [(6., 7.4, 1.1)];
    "tautulli", "What is played, as a chart",
        ["M3 3v16.5a1.5 1.5 0 0 0 1.5 1.5H21", "M7.5 17v-3.5", "M12 17v-6", "M16.5 17v-2.5", "M14.5 3.3l5.5 3.2-5.5 3.2z"], "M14.5 3.3l5.5 3.2-5.5 3.2z", [(8., 7., 1.4)];
    "qbittorrent", "A file that comes in pieces",
        ["M3 3h6v6H3z", "M9.5 11.5h5v5h-5z", "M15 3h6v6h-6z", "M3 21h18", "M12 3v5", "M5 13.5v3", "M19 13.5v3"], "M3 3h6v6H3zM15 3h6v6h-6z", [(12., 14., 1.2)];
    "transmission", "One arrow down and one up",
        ["M7.5 3v11", "M4 10.8l3.5 3.5 3.5-3.5", "M16.5 14.5v-11", "M13 6.7l3.5-3.5L20 6.7", "M2.5 17v2.5A1.5 1.5 0 0 0 4 21h16a1.5 1.5 0 0 0 1.5-1.5V17"], "M2.5 17h19v2.5A1.5 1.5 0 0 1 20 21H4a1.5 1.5 0 0 1-1.5-1.5z", [(12., 17.6, 1.2)];
    "sabnzbd", "A newspaper that is fetched",
        ["M3 3h14v11H3z", "M6 6.5h8", "M6 10h4", "M17 6.5h2.5a1.5 1.5 0 0 1 1.5 1.5v4.5", "M12 17v4.5", "M9.3 19.3 12 22l2.7-2.7"], "M3 3h14v11H3z", [(13.5, 10., 1.2)];
    "tvheadend", "A television with rabbit ears",
        ["M4.5 8h15a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2z", "M7.5 2.5 12 8l4.5-5.5", "M17 8v12"], "M4.5 8H17v12H4.5a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2z", [(19.3, 12., 1.)];
    "music-assistant", "A loudspeaker in the room",
        ["M6 2.5h9a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 20V4A1.5 1.5 0 0 1 6 2.5z", "M13.7 15a3.2 3.2 0 1 1-6.4 0a3.2 3.2 0 1 1 6.4 0z", "M19.5 8.5a5.5 5.5 0 0 1 0 7"], "M13.7 15a3.2 3.2 0 1 1-6.4 0a3.2 3.2 0 1 1 6.4 0z", [(10.5, 7., 1.4)];
    "tdarr", "A film that becomes a smaller one",
        ["M2.5 4.5h8v15h-8z", "M2.5 9.5h8", "M2.5 14.5h8", "M13 12h2.5", "M17.5 8.5h4v7h-4z"], "M2.5 9.5h8v5h-8z", [(6.5, 12., 1.2), (13.3, 12., 1.)];

    // ---- photos and files ----------------------------------------------------------------
    "immich", "A photo on its way from a phone",
        ["M4.5 2.5h6a1.5 1.5 0 0 1 1.5 1.5v3", "M8 21.5H4.5A1.5 1.5 0 0 1 3 20V4a1.5 1.5 0 0 1 1.5-1.5", "M10 10h9.5a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V12a2 2 0 0 1 2-2z", "M8.3 20l3.7-3.7 2.6 2.5 2-1.9 4.5 4"], "M10 10h9.5a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V12a2 2 0 0 1 2-2z", [(17.4, 13.6, 1.3)];
    "photoprism", "A photo under a glass",
        ["M9.5 18H4.5a2 2 0 0 1-2-2V5.5a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2V8", "M2.8 15l4.2-4.5 2.2 2.2", GLASS, HANDLE], "M20 14.5a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(12.7, 7., 1.4)];
    "nextcloud", "A folder that is kept in step",
        [FOLDER, "M8.7 13.2a3.5 3.5 0 0 1 6.3-1.5", "M15.3 14a3.5 3.5 0 0 1-6.3 1.5", "M15.3 9.5v2.3H13", "M8.7 17.7v-2.3H11"], FOLDER, [(5.7, 8., 1.05)];
    "owncloud", "A folder that people share",
        [FOLDER, "M14 11.8a2 2 0 1 1-4 0a2 2 0 1 1 4 0z", "M8.7 17a3.3 3.3 0 0 1 6.6 0"], FOLDER, [(5.7, 8., 1.05)];
    "seafile", "A folder within a folder",
        [FOLDER, "M7 19.5V13a1 1 0 0 1 1-1h2.5l1.3 1.3h4.2a1 1 0 0 1 1 1v5.2"], "M7 19.5V13a1 1 0 0 1 1-1h2.5l1.3 1.3h4.2a1 1 0 0 1 1 1v5.2z", [(5.7, 8., 1.05)];
    "paperless-ngx", "A paper going through a scanner",
        ["M7 9V2.5h10V9", "M4.5 9h15a2 2 0 0 1 2 2v3.5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V11a2 2 0 0 1 2-2z", "M7 16.5v5", "M17 16.5v5", "M10 20h4", "M10 5.7h4"], "M4.5 9h15a2 2 0 0 1 2 2v3.5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V11a2 2 0 0 1 2-2z", [(17.8, 12.75, 1.15)];
    "filebrowser", "A folder in a browser",
        [WINDOW, BAR, "M7.5 12.5a1 1 0 0 1 1-1h2.2l1.3 1.3h3.5a1 1 0 0 1 1 1V17h-9z"], "M7.5 12.5a1 1 0 0 1 1-1h2.2l1.3 1.3h3.5a1 1 0 0 1 1 1V17h-9z", [(5.6, 6.25, 1.05)];
    "sharepoint-online", "Pages that a building shares",
        ["M3 21V6a1.5 1.5 0 0 1 1.5-1.5h6A1.5 1.5 0 0 1 12 6v3", "M6 8.5h3", "M6 12.5h2", "M2 21h7", "M11 11.5h8.5a1.5 1.5 0 0 1 1.5 1.5v8.5H11z", "M14 15h4"], "M11 11.5h8.5a1.5 1.5 0 0 1 1.5 1.5v8.5H11z", [(14.4, 18.4, 1.1)];
    "onedrive", "A folder in the cloud",
        [CLOUD, "M8.5 11.8a.8.8 0 0 1 .8-.8h1.9l1.1 1.2h2.4a.8.8 0 0 1 .8.8v3.3h-7z"], CLOUD, [(17.9, 14.6, 1.)];
    "stirling-pdf", "A page cut in two",
        ["M5 9.5V4a1.5 1.5 0 0 1 1.5-1.5h7.5L19 7.5v2", "M5 14.5V20a1.5 1.5 0 0 0 1.5 1.5h11A1.5 1.5 0 0 0 19 20v-5.5", "M2.5 12h2.7", "M8.7 12h2.7", "M14.9 12h2.7"], "M5 14.5V20a1.5 1.5 0 0 0 1.5 1.5h11A1.5 1.5 0 0 0 19 20v-5.5z", [(20.8, 12., 1.3)];

    // ---- home ---------------------------------------------------------------------------
    "home-assistant", "A panel on the wall with switches",
        ["M5 2.5h14a2 2 0 0 1 2 2v15a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-15a2 2 0 0 1 2-2z", "M9 6.3h6a2.2 2.2 0 0 1 0 4.4H9a2.2 2.2 0 0 1 0-4.4z", "M9 13.7h6a2.2 2.2 0 0 1 0 4.4H9a2.2 2.2 0 0 1 0-4.4z"], "M9 6.3h6a2.2 2.2 0 0 1 0 4.4H9a2.2 2.2 0 0 1 0-4.4z", [(15., 8.5, 1.15), (9., 15.9, 1.15)];
    "openhab", "A dial for the whole house",
        [ROOF, "M4.5 10v9.5A1.5 1.5 0 0 0 6 21h12a1.5 1.5 0 0 0 1.5-1.5V10", "M16 14.5a4 4 0 1 1-8 0a4 4 0 1 1 8 0z", "M12 14.5l1.8-1.8"], "M16 14.5a4 4 0 1 1-8 0a4 4 0 1 1 8 0z", [(12., 14.5, 1.1)];
    "domoticz", "A house with a switch in it",
        [ROOF, "M4.5 10v9.5A1.5 1.5 0 0 0 6 21h12a1.5 1.5 0 0 0 1.5-1.5V10", "M10 12h4a2.5 2.5 0 0 1 0 5h-4a2.5 2.5 0 0 1 0-5z"], "M10 12h4a2.5 2.5 0 0 1 0 5h-4a2.5 2.5 0 0 1 0-5z", [(14., 14.5, 1.2)];
    "iobroker", "A lamp, a plug and a dial on one point",
        ["M12 9.5V7", "M9.8 13.5 7 15.3", "M14.2 13.5l2.8 1.8", "M9.5 2.5h5V7h-5z", "M2.5 15h5v5.5h-5z", "M16.5 15h5v5.5h-5z"], "M9.5 2.5h5V7h-5zM2.5 15h5v5.5h-5zM16.5 15h5v5.5h-5z", [(12., 12., 2.3)];
    "homebridge", "A bridge between two sides",
        ["M2.5 17h19", "M6.5 21V6", "M17.5 21V6", "M2.5 12.5c2.2-.6 3.5-2.5 4-5.5 1 4.3 2.8 6 5.5 6s4.5-1.7 5.5-6c.5 3 1.8 4.9 4 5.5", "M12 13v4"], "M6.5 7c1 4.3 2.8 6 5.5 6s4.5-1.7 5.5-6v10h-11z", [(6.5, 4.3, 1.4), (17.5, 4.3, 1.4)];
    "esphome", "A small board with an aerial",
        ["M5 9h14a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 20H5a1.5 1.5 0 0 1-1.5-1.5v-8A1.5 1.5 0 0 1 5 9z", "M8 12.5h4.5v4H8z", "M8.5 5.8a5 5 0 0 1 7 0", "M6.3 3a8.3 8.3 0 0 1 11.4 0"], "M5 9h14a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 20H5a1.5 1.5 0 0 1-1.5-1.5v-8A1.5 1.5 0 0 1 5 9z", [(16.6, 14.5, 1.3)];
    "zigbee2mqtt", "A stick that talks to small things",
        ["M7 10.5h5a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1z", "M7.5 10.5v-3h4v3", "M9.5 7.5V2.5", "M16 11.5a4.5 4.5 0 0 1 0 6.5", "M19 8.7a8.5 8.5 0 0 1 0 12"], "M7 10.5h5a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1z", [(9.5, 15.8, 1.4)];
    "zwave-js-ui", "A plug that listens",
        ["M7 8.5h8a1.5 1.5 0 0 1 1.5 1.5v4.5a5.5 5.5 0 0 1-11 0V10A1.5 1.5 0 0 1 7 8.5z", "M8.5 8.5V4", "M13.5 8.5V4", "M11 20v1.5", "M19 5a6 6 0 0 1 2.3 4.7"], "M7 8.5h8a1.5 1.5 0 0 1 1.5 1.5v4.5a5.5 5.5 0 0 1-11 0V10A1.5 1.5 0 0 1 7 8.5z", [(11., 13.5, 1.5)];
    "node-red", "Steps and a question between them",
        ["M3 2.5h8V8H3z", "M7 8v3.5", "M7 11.5l4 3.7-4 3.8-4-3.8z", "M11 15.2h4", "M15 12.5h6.5V18H15z"], "M7 11.5l4 3.7-4 3.8-4-3.8z", [(7., 21., 1.1), (18.2, 15.25, 1.2)];
    "frigate", "A camera's picture with somebody marked in it",
        ["M3 7V5a2 2 0 0 1 2-2h2", "M17 3h2a2 2 0 0 1 2 2v2", "M21 17v2a2 2 0 0 1-2 2h-2", "M7 21H5a2 2 0 0 1-2-2v-2", "M14.2 9a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", "M7.8 17a4.2 4.2 0 0 1 8.4 0"], "M7.8 17a4.2 4.2 0 0 1 8.4 0z", [(18.2, 6.2, 1.2)];
    "scrypted", "A camera passed on to a screen",
        ["M2.5 4.5h7.5v5h-7.5z", "M10 6l3-1.5v5L10 8", "M6 13v3a2 2 0 0 0 2 2h2", "M12.5 13h9v7.5h-9z"], "M12.5 13h9v7.5h-9z", [(17., 16.75, 1.3), (5., 7., 1.)];
    "matter-server", "Three things that fit together",
        ["M3 3h8v3a2 2 0 1 0 0 4v1H3z", "M21 13h-8v-3", "M13 3h8v10", "M3 13h8v8H3z", "M13 16h8v5h-8z"], "M3 13h8v8H3z", [(7., 17., 1.4)];
    "grocy", "A basket of shopping",
        ["M2.5 10h19l-2 9.5a2 2 0 0 1-2 1.5h-11a2 2 0 0 1-2-1.5z", "M7.5 10 11 3.5", "M16.5 10 13 3.5", "M9.5 14v3", "M14.5 14v3"], "M2.5 10h19l-2 9.5a2 2 0 0 1-2 1.5h-11a2 2 0 0 1-2-1.5z", [(12., 15.5, 1.1)];
    "mealie", "A pot on the stove",
        ["M4.5 9.5h15v8a3.5 3.5 0 0 1-3.5 3.5H8a3.5 3.5 0 0 1-3.5-3.5z", "M2 12h2.5", "M19.5 12H22", "M9 2.5c-1 1.3 1 2.5 0 4", "M14.5 2.5c-1 1.3 1 2.5 0 4"], "M4.5 9.5h15v8a3.5 3.5 0 0 1-3.5 3.5H8a3.5 3.5 0 0 1-3.5-3.5z", [(12., 15.2, 1.4)];
    "evcc", "A car under the sun",
        ["M2.5 19v-3.5l2-4.5a1.5 1.5 0 0 1 1.4-1h7.2a1.5 1.5 0 0 1 1.4 1l2 4.5V19z", "M2.5 15.5h14", "M19 2v1.3", "M14.5 4.3l.9.9", "M22 8.5h-.5"], "M2.5 19v-3.5h14V19z", [(19., 7., 2.1), (5.8, 19.2, 1.7), (13.2, 19.2, 1.7)];
    "philips-hue-bridge", "Lamps on one small box",
        ["M4.5 15h15a1.5 1.5 0 0 1 1.5 1.5v3a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 19.5v-3A1.5 1.5 0 0 1 4.5 15z", "M10 9.8V12h4V9.8", "M12 15v-3", "M10 9.8a4 4 0 1 1 4 0"], "M10 9.8a4 4 0 1 1 4 0V12h-4z", [(12., 18., 1.2)];

    // ---- monitoring ------------------------------------------------------------------------
    "monitoring-server", "An eye over a machine",
        ["M3 8c2.3-3.5 5.3-5.2 9-5.2S18.7 4.5 21 8c-2.3 3.5-5.3 5.2-9 5.2S5.3 11.5 3 8z", SLAB], "M3 8c2.3-3.5 5.3-5.2 9-5.2S18.7 4.5 21 8c-2.3 3.5-5.3 5.2-9 5.2S5.3 11.5 3 8z", [(12., 8., 2.), (6., 18.25, 1.15)];
    "prometheus", "A gauge with its needle",
        ["M4.7 19A9.5 9.5 0 1 1 19.3 19", "M12 13l4.3-4.8", "M5.5 13h.8", "M12 6.3v.8", "M8.5 19h7"], "M4.7 19A9.5 9.5 0 1 1 19.3 19z", [(12., 13., 1.8)];
    "grafana", "Curves in a frame",
        ["M3 3v16a2 2 0 0 0 2 2h16", "M6.5 15.5l4-5 3.5 3 6-8"], "M6.5 15.5l4-5 3.5 3 6-8V17.5H6.5z", [(20., 5.4, 1.6), (10.5, 10.5, 1.2)];
    "influxdb", "Figures that change with time, in a drum",
        [DISC, DRUM, "M7 14.5h2.2l1.5-2.7 2.6 5.2 1.5-2.5H17"], DISC, [(12., 6., 1.05)];
    "telegraf", "Figures gathered from several places",
        ["M3 4.5h4", "M3 12h4", "M3 19.5h4", "M7 4.5c5 0 3 7.5 8 7.5", "M7 19.5c5 0 3-7.5 8-7.5", "M7 12h8", "M15 8h6.5v8H15z"], "M15 8h6.5v8H15z", [(18.25, 12., 1.4)];
    "node-exporter", "A machine that tells how it is",
        ["M4.5 11h15a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2z", "M12.5 16h5.5", "M6 7.5V5", "M10 7.5v-4", "M14 7.5V6", "M18 7.5V4.5"], "M4.5 11h15a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2z", [(7., 16., 1.3)];
    "alertmanager", "A bell",
        ["M5.5 17V10.5a6.5 6.5 0 0 1 13 0V17", "M3.5 17h17", "M12 4V2.5", "M9.8 20.5a2.3 2.3 0 0 0 4.4 0"], "M5.5 17V10.5a6.5 6.5 0 0 1 13 0V17z", [(12., 11., 1.7)];
    "loki", "Lines of a log, marked at the edge",
        ["M8 5h13.5", "M8 9.7h9", "M8 14.4h11.5", "M8 19h6", "M3.5 3v18"], "", [(3.5, 9.7, 1.9)];
    "zabbix", "Three machines with one that is wrong",
        ["M3 3.5h11v4H3z", "M3 10h11v4H3z", "M3 16.5h11v4H3z", "M19 9.5v3.5"], "M3 10h11v4H3z", [(19., 16.2, 1.3), (6., 5.5, 1.), (6., 18.5, 1.)];
    "nagios-core", "A list of checks and when they were made",
        ["M3 5.2l1.6 1.6L7.5 3.7", "M11 5h10.5", "M3 12.2l1.6 1.6 2.9-3.1", "M11 12h3.5", "M21.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", "M17 14.8V17h1.8", "M3 19h6"], "M21.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(18.5, 9., 1.1)];
    "icinga", "Checks made at several places",
        ["M10.5 4h11", "M10.5 9h7", "M3 4.3l1.3 1.3 2.7-3", "M12 13v3", "M5 19v-3h14v3"], "", [(4.7, 9., 1.5), (5., 20., 1.7), (12., 20., 1.7), (19., 20., 1.7)];
    "checkmk", "Things found on a machine, ticked off",
        ["M5 2.5h14a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 20V4A1.5 1.5 0 0 1 5 2.5z", "M7 8l1.3 1.3L10.7 7", "M14 8h3", "M7 14.5l1.3 1.3 2.4-2.3", "M14 14.7h3"], "M5 2.5h14a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 20V4A1.5 1.5 0 0 1 5 2.5z", [(12., 19., 1.)];
    "librenms", "Joined points under a glass",
        ["M5 5.5h5.5", "M5 5.5v7", GLASS, HANDLE, "M13 14.5h5"], "M20 14.5a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(5., 5.5, 1.9), (12.5, 5.5, 1.7), (5., 14.5, 1.7)];
    "prtg", "Gauges in a row",
        ["M2.5 9.5a4.5 4.5 0 0 1 9 0", "M12.5 9.5a4.5 4.5 0 0 1 9 0", "M7 9.5l2-2.2", "M17 9.5 15.5 7", "M3 14.5h18", "M3 19.5h11"], "M2.5 9.5a4.5 4.5 0 0 1 9 0zM12.5 9.5a4.5 4.5 0 0 1 9 0z", [(18.5, 19.5, 1.5)];
    "uptime-kuma", "A row of answers, one of them missing",
        [WINDOW, "M6 8.5v7", "M9 8.5v7", "M12 8.5v7", "M18 8.5v7"], WINDOW, [(15., 12., 1.2)];
    "netdata", "Bars that never stand still",
        ["M3.5 20v-7", "M7.75 20V8", "M12 20v-9.5", "M16.25 20V4", "M20.5 20v-5"], "", [(12., 6.3, 1.5)];
    "graylog", "Logs from everywhere in one tray",
        ["M6 3h12", "M6 7h12", "M6 11h6", "M2.5 13.5h5l1.5 3h6l1.5-3h5V19a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z"], "M2.5 13.5h5l1.5 3h6l1.5-3h5V19a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z", [(15.8, 11., 1.2)];
    "elasticsearch", "Lines of text under a glass",
        ["M3 4.5h16", "M3 9h7", "M3 13.5h4.5", "M3 18h5.5", GLASS, HANDLE], "M20 14.5a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(15.5, 14.5, 1.4)];
    "syslog-server", "A long roll of lines",
        ["M6 3h12.5a2.5 2.5 0 0 1 2.5 2.5V7h-5", "M16 7V18.5a2.5 2.5 0 0 1-2.5 2.5h-9A2.5 2.5 0 0 1 2 18.5V17.5h9", "M6 13.5v-8A2.5 2.5 0 0 0 3.5 3H6", "M9.5 8h3.5", "M9.5 12.5h3.5"], "M6 17.5V3h10v15.5a2.5 2.5 0 0 1-5 0v-1z", [(18.5, 5., 1.)];
    "scrutiny", "The pulse of a drive",
        ["M5 2.5h14a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 20V4A1.5 1.5 0 0 1 5 2.5z", "M3.5 16.5h17", "M6.5 10h2.3l1.6-3.3 2.7 6.3 1.5-3h2.9"], "M3.5 16.5V4A1.5 1.5 0 0 1 5 2.5h14a1.5 1.5 0 0 1 1.5 1.5v12.5z", [(16.8, 19., 1.05)];
    "speedtest-tracker", "How fast the line is",
        ["M3 16.5a9 9 0 0 1 18 0", "M12 16.5 7.5 11", "M3 20.5h18", "M18 13.5l-1.2.6"], "M3 16.5a9 9 0 0 1 18 0z", [(12., 16.2, 1.6)];
    "nut", "A battery and its plug",
        ["M4 6h11a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 15 17H4a1.5 1.5 0 0 1-1.5-1.5v-8A1.5 1.5 0 0 1 4 6z", "M19.5 9.5v4", "M10.3 8.3 7.7 12h4l-2.5 3.2", "M9.5 17v1.5a2.5 2.5 0 0 0 2.5 2.5h5.5"], "M4 6h11a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 15 17H4a1.5 1.5 0 0 1-1.5-1.5v-8A1.5 1.5 0 0 1 4 6z", [(19.5, 21., 1.5)];

    // ---- databases --------------------------------------------------------------------------
    "postgresql", "A drum with a table before it",
        [SHORT_DISC, SHORT_DRUM, "M15.5 5.5v3", "M2.5 11c0 1.4 2.5 2.3 5.5 2.5", "M12 12h9.5v9H12z", "M12 15.5h9.5", "M16 15.5V21"], "M12 12h9.5v3.5H12z", [(18.8, 18.2, 1.1)];
    "mysql", "A drum behind a page",
        [SHORT_DISC, SHORT_DRUM, "M15.5 5.5v3", "M2.5 11c0 1.4 2.5 2.3 5.5 2.5", "M12 12h9.5v9H12z", "M14.7 15.2h4", "M14.7 18.2h2"], "M12 12h9.5v9H12z", [(19., 18.2, 1.)];
    "mariadb", "Two drums that say the same",
        ["M2.5 5C2.5 3.9 4.6 3 7.2 3S12 3.9 12 5s-2.1 2-4.8 2S2.5 6.1 2.5 5z", "M2.5 5v9.5c0 1.1 2.1 2 4.7 2", "M12 5v2", "M12 12c0-1.1 2.1-2 4.7-2s4.8.9 4.8 2-2.1 2-4.8 2-4.7-.9-4.7-2z", "M12 12v7c0 1.1 2.1 2 4.7 2s4.8-.9 4.8-2v-7"], "M12 12v7c0 1.1 2.1 2 4.7 2s4.8-.9 4.8-2v-7z", [(16.7, 17.7, 1.2), (6., 11.3, 1.2)];
    "microsoft-sql-server", "A drum with a sum before it",
        [SHORT_DISC, SHORT_DRUM, "M15.5 5.5v3", "M2.5 11c0 1.4 2.5 2.3 5.5 2.5", "M12 21v-4", "M16.5 21v-9", "M21 21v-6"], SHORT_DISC, [(12., 13.6, 1.2)];
    "oracle-database", "A tall drum with a lock",
        [SHORT_DISC, SHORT_DRUM, "M15.5 5.5v2", "M2.5 11c0 1.4 2.5 2.3 5.5 2.5", "M13 14.5h7a1.5 1.5 0 0 1 1.5 1.5v3.5A1.5 1.5 0 0 1 20 21h-7a1.5 1.5 0 0 1-1.5-1.5V16a1.5 1.5 0 0 1 1.5-1.5z", "M14 14.5v-1a2.5 2.5 0 0 1 5 0v1"], "M13 14.5h7a1.5 1.5 0 0 1 1.5 1.5v3.5A1.5 1.5 0 0 1 20 21h-7a1.5 1.5 0 0 1-1.5-1.5V16a1.5 1.5 0 0 1 1.5-1.5z", [(16.5, 17.75, 1.2)];
    "mongodb", "A drum of papers held by braces",
        ["M7 3.5H6A2.5 2.5 0 0 0 3.5 6v3.5L2 12l1.5 2.5V18A2.5 2.5 0 0 0 6 20.5h1", "M17 3.5h1A2.5 2.5 0 0 1 20.5 6v3.5L22 12l-1.5 2.5V18a2.5 2.5 0 0 1-2.5 2.5h-1", "M8.5 8h7v8h-7z"], "M8.5 8h7v8h-7z", [(12., 12., 1.4)];
    "redis", "A memory module, quick as lightning",
        ["M2.5 6.5h19V17h-19z", "M6 17v3", "M10 17v3", "M14 17v3", "M18 17v3", "M13 8.5l-2.8 3.7h3.6L11 15.5"], "M2.5 6.5h19V17h-19z", [(6., 11.75, 1.2), (18., 11.75, 1.2)];
    "valkey", "Two memory modules",
        ["M2.5 4h19v6.5h-19z", "M2.5 13.5h19V20h-19z", "M9.5 7.25h8.5", "M9.5 16.75h8.5"], "M2.5 4h19v6.5h-19z", [(6., 7.25, 1.2), (6., 16.75, 1.2)];
    "memcached", "A memory module that only remembers a while",
        ["M2.5 4h19v7", "M2.5 4v10.5H10", "M6 14.5v3", "M6.5 9h5", "M21.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", "M17 14.8V17h1.7"], "M21.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(16., 8.5, 1.2)];
    "qdrant", "Points that lie close together",
        ["M3 3v18h18", "M18.5 9a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z"], "M18.5 9a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(12.4, 8.2, 1.2), (15.6, 7.6, 1.2), (14.2, 11., 1.2), (7., 16.8, 1.2), (18.5, 16.8, 1.2)];
    "clickhouse", "Columns read in one go",
        ["M3 3.5h4V21H3z", "M10 3.5h4V21h-4z", "M17 3.5h4V21h-4z", "M3 12.2h4", "M17 12.2h4"], "M10 3.5h4V21h-4z", [(12., 12.2, 1.3)];
    "adminer", "A drum in a browser",
        [WINDOW, "M7.5 9c0-.9 2-1.7 4.5-1.7s4.5.8 4.5 1.7-2 1.7-4.5 1.7S7.5 9.9 7.5 9z", "M7.5 9v5.8c0 .9 2 1.7 4.5 1.7s4.5-.8 4.5-1.7V9"], "M7.5 9v5.8c0 .9 2 1.7 4.5 1.7s4.5-.8 4.5-1.7V9z", [(5.4, 6.8, 1.)];

    // ---- messages ---------------------------------------------------------------------------
    "mail-server", "A letter over a machine",
        ["M5.5 2.5h13a1 1 0 0 1 1 1v8.3h-15V3.5a1 1 0 0 1 1-1z", "M4.8 3.5 12 8.5l7.2-5", SLAB], "M5.5 2.5h13a1 1 0 0 1 1 1v8.3h-15V3.5a1 1 0 0 1 1-1z", [(6., 18.25, 1.15)];
    "mqtt-broker", "Short messages that pass through one point",
        ["M15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z", "M2.5 4.5h5v3.5h-5z", "M16.5 4.5h5v3.5h-5z", "M2.5 16h5v3.5h-5z", "M16.5 16h5v3.5h-5z", "M7.5 8l2 1.7", "M16.5 8l-2 1.7", "M7.5 16l2-1.7", "M16.5 16l-2-1.7"], "M15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z", [(12., 12., 1.4)];
    "emqx", "One point with very many devices",
        ["M12 8.5v-3", "M12 15.5v3", "M8.5 12h-3", "M15.5 12h3", "M9.5 9.5 7.3 7.3", "M14.5 9.5l2.2-2.2", "M9.5 14.5l-2.2 2.2", "M14.5 14.5l2.2 2.2", "M15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z"], "M15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z", [(12., 3.8, 1.4), (12., 20.2, 1.4), (3.8, 12., 1.4), (20.2, 12., 1.4), (6., 6., 1.4), (18., 6., 1.4), (6., 18., 1.4), (18., 18., 1.4)];
    "exchange-server", "A letter and a calendar",
        ["M2.5 3.5h13v8.5h-13z", "M2.8 4l6.2 4.5L15.2 4", "M10 15h11.5v6.5H10z", "M13 15v-1.5", "M18.5 15v-1.5", "M18.5 7v3.5"], "M10 15h11.5v6.5H10z", [(18., 18.3, 1.2)];
    "exchange-online", "A letter under a cloud",
        ["M8 9.5a3.5 3.5 0 0 1-.3-7A4.6 4.6 0 0 1 16.5 3.5a3 3 0 0 1-.3 6z", "M4 12.5h16V21H4z", "M4.3 13l7.7 4.8 7.7-4.8"], "M4 12.5h16V21H4z", [(12., 6.2, 1.2)];
    "postfix", "A letter that is sent on",
        ["M2.5 5h12v9h-12z", "M2.8 5.5l5.7 4.3 5.7-4.3", "M9 18.5h12", "M18 15.5l3 3-3 3"], "M2.5 5h12v9h-12z", [(5.5, 18.5, 1.3)];
    "dovecot", "A letterbox with its flag up",
        ["M7 7h10.5a4 4 0 0 1 4 4v6.5H3V11a4 4 0 0 1 8 0v6.5", "M12 17.5v4", "M15.5 11V3.5h3.5V6h-3.5"], "M3 11a4 4 0 0 1 8 0v6.5H3z", [(7., 12.5, 1.2)];
    "mailcow", "Letters in a whole post room",
        ["M3 9.5 12 3l9 6.5V21H3z", "M6.5 12h11v6h-11z", "M6.8 12.3l5.2 3.5 5.2-3.5"], "M6.5 12h11v6h-11z", [(12., 7.8, 1.2)];
    "roundcube", "A letter in a browser",
        [WINDOW, BAR, "M7 11.3h10V17H7z", "M7.3 11.6 12 14.5l4.7-2.9"], "M7 11.3h10V17H7z", [(5.6, 6.25, 1.05)];
    "gmail", "A tray for letters",
        ["M2.5 13.5V5.5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v8", "M2.5 13.5h5.3l1.5 2.5h5.4l1.5-2.5h5.3v5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z", "M7.5 7.5h9"], "M2.5 13.5h5.3l1.5 2.5h5.4l1.5-2.5h5.3v5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z", [(12., 11.2, 1.2)];
    "rabbitmq", "Things that wait in a queue",
        ["M2.5 8.5h19", "M2.5 15.5h19", "M18.5 5l3 3.5", "M8 12h.01"], "M2.5 8.5h19v7h-19z", [(7., 12., 1.6), (12., 12., 1.6), (17., 12., 1.6)];
    "nats", "Messages handed straight on",
        ["M2.5 7h7v5h-7z", "M14.5 12h7v5h-7z", "M12 7h5a1.5 1.5 0 0 1 1.5 1.5v1", "M12 17H7a1.5 1.5 0 0 1-1.5-1.5v-1"], "M2.5 7h7v5h-7zM14.5 12h7v5h-7z", [(12.3, 7., 1.3), (11.7, 17., 1.3)];
    "apache-kafka", "A stream that each reads at a place of their own",
        ["M2.5 6h19v5h-19z", "M7.25 6v5", "M12 6v5", "M16.75 6v5", "M7.25 14.5V19", "M16.75 14.5V19", "M5.5 16.2l1.75-1.75L9 16.2", "M15 16.2l1.75-1.75 1.75 1.75"], "M2.5 6h9.5v5H2.5z", [(7.25, 20.5, 1.3), (16.75, 20.5, 1.3)];
    "ntfy", "A notice on a phone",
        ["M11 21.5H7a2 2 0 0 1-2-2v-15a2 2 0 0 1 2-2h7a2 2 0 0 1 2 2V7", "M12 10h8.5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H17l-3 2.7V17h-2a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z"], "M12 10h8.5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H17l-3 2.7V17h-2a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z", [(16.25, 13.5, 1.3)];
    "gotify", "A bell that is passed on",
        ["M4 14.5V9.5a5 5 0 0 1 10 0v5", "M2.5 14.5h13", "M7.5 18a1.8 1.8 0 0 0 3.2 0", "M18 6.5a5.5 5.5 0 0 1 0 7", "M20.8 4a9.5 9.5 0 0 1 0 12"], "M4 14.5V9.5a5 5 0 0 1 10 0v5z", [(9., 10., 1.4)];
    "mattermost", "Two who talk",
        ["M4 3h9.5A1.5 1.5 0 0 1 15 4.5v5a1.5 1.5 0 0 1-1.5 1.5H8.5L5 14v-3H4a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 4 3z", "M18.5 8H20A1.5 1.5 0 0 1 21.5 9.5v6A1.5 1.5 0 0 1 20 17h-1v3.5L15 17h-4"], "M4 3h9.5A1.5 1.5 0 0 1 15 4.5v5a1.5 1.5 0 0 1-1.5 1.5H8.5L5 14v-3H4a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 4 3z", [(8.75, 7., 1.3)];
    "matrix-synapse", "Words behind a lock",
        ["M8.5 17v4l3.5-2.8", "M10.5 17H4.5a2 2 0 0 1-2-2V5.5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2V8", "M15 13.5h5.5a1 1 0 0 1 1 1V19a1 1 0 0 1-1 1H15a1 1 0 0 1-1-1v-4.5a1 1 0 0 1 1-1z", "M15.7 13.5v-1a2 2 0 0 1 4 0v1", "M6.5 8.2h7"], "M15 13.5h5.5a1 1 0 0 1 1 1V19a1 1 0 0 1-1 1H15a1 1 0 0 1-1-1v-4.5a1 1 0 0 1 1-1z", [(17.75, 16.75, 1.1)];
    "slack", "Several talks side by side",
        [WINDOW, "M8.5 4v16", "M12 9h6", "M12 13h4", "M5.5 8.5h.01", "M5.5 15.5h.01"], "M2.5 6a2 2 0 0 1 2-2h4v16h-4a2 2 0 0 1-2-2z", [(5.5, 12., 1.2), (17.6, 16.4, 1.1)];

    // ---- development ---------------------------------------------------------------------------
    "git-server", "A branch that leaves and comes back",
        ["M6 6.5v11", "M6 14c0-3.5 2-4.5 5-4.5 3.5 0 5-1 5-3"], "", [(6., 4.5, 2.1), (6., 19.5, 2.1), (16.5, 4.8, 2.1)];
    "gitea", "Code with a branch beside it",
        ["M7.5 6 3 11l4.5 5", "M12.5 6 17 11l-1.3 1.5", "M18.5 15v2.5", "M18.5 17.5c0 2-1.5 2.5-4.5 2.5h-1.5"], "", [(18.5, 13.5, 1.8), (10.8, 20., 1.8)];
    "forgejo", "An anvil",
        ["M7 6h14.5c-.3 3.3-2.5 5.3-6 5.5v2.5l3 3V19H7v-2l3-3v-2.7C6.5 11 3.7 9.8 2.5 7.5H7z"], "M7 6h14.5c-.3 3.3-2.5 5.3-6 5.5v2.5l3 3V19H7v-2l3-3v-2.7C6.5 11 3.7 9.8 2.5 7.5H7z", [(12.7, 8.8, 1.3)];
    "gitlab", "Steps from writing to running",
        ["M7.5 6h2", "M14.5 6h2", "M2.5 3.5h5v5h-5z", "M9.5 3.5h5v5h-5z", "M16.5 3.5h5v5h-5z", "M5 8.5V13a2 2 0 0 0 2 2h3.5", "M10.5 12.5h11v8.5h-11z", "M14 15l2.5 1.75L14 18.5"], "M10.5 12.5h11v8.5h-11z", [(19., 6., 1.1)];
    "github", "A branch kept in the cloud",
        [CLOUD, "M9.5 16v-3.5", "M9.5 14.7c0-1 .8-1.6 2.5-1.6s2.5-.6 2.5-1.3"], CLOUD, [(9.5, 11.3, 1.4), (14.6, 10.7, 1.4), (9.5, 16.2, 1.2)];
    "gitlab-runner", "A machine that carries the steps out",
        [SLAB, "M9.5 3.2l6.5 4.3-6.5 4.3z", "M3 5h3.5", "M4.5 10h2"], "M9.5 3.2l6.5 4.3-6.5 4.3z", [(6., 18.25, 1.15)];
    "jenkins", "A belt that work moves along",
        ["M4.5 14h15a3 3 0 0 1 0 6h-15a3 3 0 0 1 0-6z", "M5 6.5h5V14H5z", "M14 9h5v5h-5z", "M12 3h7", "M16.7 1.5"], "M5 6.5h5V14H5zM14 9h5v5h-5z", [(5., 17., 1.1), (12., 17., 1.1), (19., 17., 1.1)];
    "teamcity", "The same work on several machines at once",
        ["M2.5 4h6v4.5h-6z", "M2.5 15.5h6V20h-6z", "M8.5 6.25h3a2 2 0 0 1 2 2V10", "M8.5 17.75h3a2 2 0 0 0 2-2V14", "M10.5 12h6", "M16.5 9h5v6h-5z"], "M16.5 9h5v6h-5z", [(5.5, 6.25, 1.1), (5.5, 17.75, 1.1), (19., 12., 1.2)];
    "nexus-repository", "Parcels for building with",
        ["M3 7l4.5-3.5h9L21 7v12.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 19.5z", "M3 7h18", "M9.5 7v5.5l2.5-1.7 2.5 1.7V7"], "M9.5 7v5.5l2.5-1.7 2.5 1.7V7z", [(17.3, 17.5, 1.15)];
    "code-server", "A line of code in a browser",
        [WINDOW, BAR, "M8.5 12l-2.5 2.3L8.5 16.5", "M15.5 12l2.5 2.3-2.5 2.2"], WINDOW, [(12., 14.3, 1.2)];
    "ansible-awx", "One list carried out on many machines",
        ["M2.5 4h8v16h-8z", "M5 8h3", "M5 12h3", "M5 16h3", "M10.5 12h3", "M15 4h6.5v4H15z", "M15 10h6.5v4H15z", "M15 16h6.5v4H15z"], "M2.5 4h8v16h-8z", [(18.25, 6., 1.), (18.25, 12., 1.), (18.25, 18., 1.)];
    "n8n", "Dominoes, the first one falling",
        ["M4.2 12.4l3.5-9 3.2 1.3-4 10.2", "M4.2 12.4 2.5 20h4", "M12 6h3v14h-3z", "M18.5 6h3v14h-3z", "M2.5 20h19"], "M12 6h3v14h-3zM18.5 6h3v14h-3z", [(6.6, 9.6, 1.1)];
    "wsus", "Something new for every machine",
        ["M12 2.5v8", "M8.8 7.5 12 10.7l3.2-3.2", "M12 13v2", "M5 17v-2h14v2", "M2.5 17H7.5v4.5h-5z", "M9.5 17h5v4.5h-5z", "M16.5 17h5v4.5h-5z"], "M2.5 17H7.5v4.5h-5zM9.5 17h5v4.5h-5zM16.5 17h5v4.5h-5z", [(5., 6., 1.4), (19., 6., 1.4)];

    // ---- the office -----------------------------------------------------------------------------
    "microsoft-365", "Letters, pages and sums in one place",
        [HIGH_CLOUD, "M3 17h5v4.5H3z", "M9.5 17h5v4.5h-5z", "M16 17h5v4.5h-5z"], HIGH_CLOUD, [(12., 8., 1.4)];
    "google-workspace", "A desk with pages and a calendar",
        ["M2.5 4.5h8.5V14H2.5z", "M5 8h3.5", "M13.5 4.5h8v7h-8z", "M13.5 7.5h8", "M13.5 14.5h8v6h-8z", "M2.5 17v3.5H11V17z"], "M13.5 4.5h8v7h-8z", [(5.4, 11., 1.), (17.5, 17.5, 1.2)];
    "collabora-online", "A page that two write on at once",
        [PAGE, FOLD, "M8 9.5v4", "M12 13.5h3.5", "M8 17.5h4", "M15.5 16v3.5"], PAGE, [(8., 7., 1.2), (15.5, 11., 1.)];
    "bookstack", "An open book",
        ["M12 6.5C10 4.8 7 4 2.5 4v14.5c4.5 0 7.5.8 9.5 2.5 2-1.7 5-2.5 9.5-2.5V4C17 4 14 4.8 12 6.5z", "M12 6.5V21", "M15.5 9.5l2.5-.5"], "M12 6.5C10 4.8 7 4 2.5 4v14.5c4.5 0 7.5.8 9.5 2.5z", [(7., 11., 1.3)];
    "outline", "Notes with their headings",
        ["M5 3h14a1.5 1.5 0 0 1 1.5 1.5v15A1.5 1.5 0 0 1 19 21H5a1.5 1.5 0 0 1-1.5-1.5v-15A1.5 1.5 0 0 1 5 3z", "M7.5 7.5h6", "M10 12h6.5", "M10 16.5h4.5"], "M5 3h14a1.5 1.5 0 0 1 1.5 1.5v15A1.5 1.5 0 0 1 19 21H5a1.5 1.5 0 0 1-1.5-1.5v-15A1.5 1.5 0 0 1 5 3z", [(7.5, 12., 1.1), (7.5, 16.5, 1.1)];
    "wiki-js", "A page that leads to others",
        ["M3 3h9.5v11H3z", "M6 6.5h3.5", "M12.5 9.5h2.5", "M15 6.5h6.5v6H15z", "M8 14v2.5a2 2 0 0 0 2 2h1.5", "M11.5 15.5h6.5v6h-6.5z"], "M3 3h9.5v11H3z", [(6.6, 10.3, 1.2)];
    "mediawiki", "A thick book that many write in",
        ["M5.5 2.5h13v14h-13a2.5 2.5 0 0 0-2.5 2.5V5a2.5 2.5 0 0 1 2.5-2.5z", "M3 19a2.5 2.5 0 0 0 2.5 2.5H21V6", "M8 7h6.5", "M8 11h3.5"], "M5.5 2.5h13v14h-13a2.5 2.5 0 0 0-2.5 2.5V5a2.5 2.5 0 0 1 2.5-2.5z", [(14.6, 11.5, 1.3)];
    "confluence", "Pages pinned to one board",
        ["M3 3h18v18H3z", "M6.5 7h4.5v6H6.5z", "M14 7h3.5v3.5H14z", "M14 14h3.5v3.5H14z", "M6.5 17h4.5"], "M6.5 7h4.5v6H6.5z", [(15.75, 15.75, 0.9), (8.75, 10., 1.1)];
    "jira", "A board with cards",
        [WINDOW, "M9 4v16", "M15 4v16", "M5.2 8h1.3", "M11.4 8h1.3", "M11.4 12h1.3", "M17.6 8h1.3"], "M9 4h6v16H9z", [(5.8, 12., 1.2)];
    "odoo", "A shop with its awning",
        ["M4 10.5V19.5A1.5 1.5 0 0 0 5.5 21h13a1.5 1.5 0 0 0 1.5-1.5v-9", "M2.5 8 5 3h14l2.5 5a2.4 2.4 0 0 1-4.75 0 2.4 2.4 0 0 1-4.75 0 2.4 2.4 0 0 1-4.75 0A2.4 2.4 0 0 1 2.5 8z", "M9 21v-6h6v6"], "M2.5 8 5 3h14l2.5 5a2.4 2.4 0 0 1-4.75 0 2.4 2.4 0 0 1-4.75 0 2.4 2.4 0 0 1-4.75 0A2.4 2.4 0 0 1 2.5 8z", [(12.9, 18., 1.)];
    "invoice-ninja", "A receipt",
        ["M5 2.5h14v19l-2.3-1.7-2.4 1.7-2.3-1.7-2.3 1.7-2.4-1.7L5 21.5z", "M8.5 7h7", "M8.5 11h7", "M8.5 15h2.5"], "M5 2.5h14v19l-2.3-1.7-2.4 1.7-2.3-1.7-2.3 1.7-2.4-1.7L5 21.5z", [(15., 15., 1.2)];
    "zammad", "A ticket for a question",
        ["M2.5 6h19v4a2 2 0 0 0 0 4v4h-19v-4a2 2 0 0 0 0-4z", "M9 6v1.5", "M9 11v2", "M9 16.5V18", "M12.5 10h5"], "M2.5 6h19v4a2 2 0 0 0 0 4v4h-19v-4a2 2 0 0 0 0-4z", [(13.3, 14., 1.2)];
    "snipe-it", "A label on a piece of gear",
        ["M4 3.5h13a1 1 0 0 1 1 1V9", "M3 4.5v8.5h6", "M4 3.5a1 1 0 0 0-1 1", "M1.8 16.5h7.5", "M11 12.5h4.7l5.8 5.5-4 4-6.5-5.5z"], "M11 12.5h4.7l5.8 5.5-4 4-6.5-5.5z", [(13.8, 15.2, 1.1)];
    "glpi", "Gear on a clipboard",
        ["M8 4.5H6A1.5 1.5 0 0 0 4.5 6v14A1.5 1.5 0 0 0 6 21.5h12a1.5 1.5 0 0 0 1.5-1.5V6A1.5 1.5 0 0 0 18 4.5h-2", "M8 2.5h8v4H8z", "M8 10.5h8v5H8z", "M10 18.5h4"], "M8 10.5h8v5H8z", [(12., 13., 1.2)];
    "vikunja", "Things to do, the first one done",
        ["M3 3h7.5v7.5H3z", "M5 6.7l1.3 1.3 2.5-2.7", "M3 14h7.5v7H3z", "M14 6.7h7.5", "M14 17.5h5"], "M3 3h7.5v7.5H3z", [(6.75, 17.5, 1.2)];
    "nocodb", "A table with one cell lit",
        ["M4.5 3.5h15a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2z", "M2.5 9h19", "M2.5 14.7h19", "M9 3.5v17", "M15.3 3.5v17"], "M2.5 9V5.5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2V9z", [(12.2, 11.85, 1.3)];
    "actual-budget", "Coins in a pile",
        ["M14.5 6c0 1.4-2.7 2.5-6 2.5S2.5 7.4 2.5 6s2.7-2.5 6-2.5 6 1.1 6 2.5z", "M2.5 6v11.5C2.5 19 5.2 20 8.5 20", "M2.5 11.7c0 1.4 2.7 2.5 6 2.5", "M14.5 6v2.5", "M21.5 16a5 5 0 1 1-10 0a5 5 0 1 1 10 0z"], "M21.5 16a5 5 0 1 1-10 0a5 5 0 1 1 10 0z", [(16.5, 16., 1.5)];
    "print-server", "A printer",
        ["M7 8.5V3h10v5.5", "M6.5 17.5h-2a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2", "M6.5 14h11v7h-11z"], "M6.5 14h11v7h-11z", [(18., 11.6, 1.15)];
    "papercut", "Prints, counted at the printer",
        ["M5 8V3h8v5", "M10.5 15.5h-6a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v.5", "M5 12.5h5V21H5z", "M21.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", "M15 17h4"], "M21.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(14.2, 11., 1.)];
    "moodle", "A blackboard",
        ["M3 4h18v12H3z", "M7.5 21 10 16", "M16.5 21 14 16", "M6.5 8h6", "M6.5 12h4"], "M3 4h18v12H3z", [(16.5, 11.6, 1.4)];

    // ---- safety -------------------------------------------------------------------------------------
    "password-manager", "A key",
        ["M12.5 8a5 5 0 1 1-10 0a5 5 0 1 1 10 0z", "M11 11.6l10 9.9", "M17.5 18l2.5-2.5", "M14.3 14.8l2-2"], "M12.5 8a5 5 0 1 1-10 0a5 5 0 1 1 10 0z", [(7.5, 8., 1.6)];
    "vaultwarden", "A safe with its wheel",
        ["M4.5 3h15a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M6 20v1.5", "M18 20v1.5", "M15.5 11.5a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z", "M12 8V6.5", "M12 16.5V15", "M15.5 11.5H17", "M7 11.5h1.5"], "M15.5 11.5a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0z", [(12., 11.5, 1.3)];
    "bitwarden", "A password that nobody can read",
        ["M4.5 13h15a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2z", "M8.5 10.5h7V6.8a1 1 0 0 0-1-1h-5a1 1 0 0 0-1 1z", "M9.8 5.8V4.7a2.2 2.2 0 0 1 4.4 0v1.1"], "M4.5 13h15a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2z", [(7., 17., 1.25), (12., 17., 1.25), (17., 17., 1.25)];
    "hashicorp-vault", "A key that is lent for a time",
        ["M10.5 7a4 4 0 1 1-8 0a4 4 0 1 1 8 0z", "M10.5 7h11v3.5", "M17 7v3", "M20.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", "M16 14.8V17h1.7"], "M20.5 17a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z", [(6.5, 7., 1.3)];
    "crowdsec", "People who keep the gate together",
        ["M8.2 6.5a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", "M20.2 6.5a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", "M2.5 14a3.5 3.5 0 0 1 7 0", "M14.5 14a3.5 3.5 0 0 1 7 0", "M2.5 17.5h19", "M2.5 21h19"], "M2.5 17.5h19V21h-19z", [(12., 12., 1.6)];
    "fail2ban", "A gate that stays shut",
        ["M3.5 21V6", "M3.5 10h17", "M20.5 7.5v5", "M8 10l-2 4", "M13 10l-2 4", "M18 10l-2 4", "M3.5 14h17v-1.5"], "M3.5 10h17v4h-17z", [(3.5, 4., 1.7), (12., 19.5, 1.5)];
    "wazuh", "A watchtower",
        ["M6 9h12v-4L12 2.5 6 5z", "M8 9 6 21.5", "M16 9l2 12.5", "M7.3 14h9.4", "M9 14l8 7", "M4.5 9h15"], "M6 9h12v-4L12 2.5 6 5z", [(12., 6.2, 1.2)];
    "suricata", "Traffic looked at closely",
        ["M2.5 8h3l1.5-3 2.5 6 1.5-3h10.5", "M17 15.5a4 4 0 1 1-8 0a4 4 0 1 1 8 0z", "M16 18.5l3 3"], "M17 15.5a4 4 0 1 1-8 0a4 4 0 1 1 8 0z", [(13., 15.5, 1.3)];
    "greenbone", "A machine looked over for cracks",
        ["M3 4.5h18v11H3z", "M8 4.5l2 3.5-2 2.5 2 5", "M15 10h3", "M3 19.5h18"], "M3 4.5h18v11H3z", [(7., 19.5, 1.6)];
    "step-ca", "A stamp for certificates",
        ["M9.5 10.5 8.5 6a3.6 3.6 0 0 1 7 0l-1 4.5", "M5 15v-2.5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2V15z", "M4 19.5h16"], "M5 15v-2.5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2V15z", [(12., 6.2, 1.3)];
    "microsoft-defender-endpoint", "A screen behind a guard",
        ["M10 15H4a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 4 3.5h14A1.5 1.5 0 0 1 19.5 5v2", "M6 19h4", "M17 10l4.5 1.8V15c0 3-1.8 5.2-4.5 6.3-2.7-1.1-4.5-3.3-4.5-6.3v-3.2z"], "M17 10l4.5 1.8V15c0 3-1.8 5.2-4.5 6.3-2.7-1.1-4.5-3.3-4.5-6.3v-3.2z", [(17., 15.3, 1.4)];
    "clamav", "A beetle under a glass",
        ["M17 10.5a7 7 0 1 1-14 0a7 7 0 1 1 14 0z", "M15.2 15.7l5.8 5.8", "M12.5 11a2.5 3 0 1 1-5 0a2.5 3 0 1 1 5 0z", "M10 8V6.8", "M7.5 11H6.2", "M13.8 11h-1.3"], "M12.5 11a2.5 3 0 1 1-5 0a2.5 3 0 1 1 5 0z", [(10., 11., 1.1)];
    "video-surveillance", "A camera on the wall and its recorder",
        ["M3 7.5 15 4l1.8 6-12 3.5z", "M9.5 12.3V14", "M16 6.5l3.5-1 .9 3.2-3.5 1", "M4 16.5h16a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-2.5a1 1 0 0 1 1-1z"], "M3 7.5 15 4l1.8 6-12 3.5z", [(6.8, 9.3, 1.1), (17.5, 18.75, 1.05)];
    "blue-iris", "Four pictures at once",
        ["M4.5 3.5h15a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2z", "M12 3.5v6", "M12 14.5v6", "M2.5 12H9", "M15 12h6.5", "M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z"], "M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z", [(12., 12., 1.2)];
    "unifi-protect", "A round camera under the ceiling",
        ["M4 3.5h16", "M5.5 3.5v4a6.5 6.5 0 0 0 13 0v-4", "M14.5 9.5a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0z", "M4.5 17.5a11 11 0 0 0 15 0", "M8 21h.01", "M16 21h.01"], "M5.5 3.5v4a6.5 6.5 0 0 0 13 0v-4z", [(12., 9.5, 1.1), (12., 21.3, 1.2)];
    "access-control", "A door and the reader beside it",
        ["M4 21V4.5a1.5 1.5 0 0 1 1.5-1.5h7A1.5 1.5 0 0 1 14 4.5V21", "M2.5 21H15.5", "M17.5 8h4v7h-4z"], "M4 21V4.5a1.5 1.5 0 0 1 1.5-1.5h7A1.5 1.5 0 0 1 14 4.5V21z", [(11., 12.5, 1.1), (19.5, 11.5, 1.)];

    // ---- voices ---------------------------------------------------------------------------------------
    "phone-system", "A desk telephone",
        ["M3 8.5c0-2 4-4 9-4s9 2 9 4c0 1.5-.7 2-1.7 2H17c-.8 0-1.2-.5-1.2-1.5h-7.6c0 1-.4 1.5-1.2 1.5H4.7C3.7 10.5 3 10 3 8.5z", "M7.5 13h9l3 4.5V19a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 19v-1.5z"], "M7.5 13h9l3 4.5V19a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 19v-1.5z", [(12., 16.8, 1.7)];
    "freepbx", "A telephone and its settings",
        ["M3.5 3.5h2.8l1.4 4-1.9 1.5a10.5 10.5 0 0 0 4.8 4.8l1.5-1.9 4 1.4v2.8a2.2 2.2 0 0 1-2.4 2.2A13.7 13.7 0 0 1 1.8 5.9 2.2 2.2 0 0 1 3.5 3.5z", "M12.5 4.5h9", "M12.5 9h9"], "M3.5 3.5h2.8l1.4 4-1.9 1.5a10.5 10.5 0 0 0 4.8 4.8l1.5-1.9 4 1.4v2.8a2.2 2.2 0 0 1-2.4 2.2A13.7 13.7 0 0 1 1.8 5.9 2.2 2.2 0 0 1 3.5 3.5z", [(18.7, 4.5, 1.7), (15.3, 9., 1.7)];
    "asterisk", "An exchange with cords plugged across",
        ["M3 4h18v16H3z", "M7 9.5c0 4 5 0 5 5", "M17 9.5c0 2.5-1 3-1 5"], "M3 4h18v16H3z", [(7., 8., 1.3), (12., 8., 1.3), (17., 8., 1.3), (12., 16., 1.3), (16.8, 16., 1.3), (7., 16., 1.3)];
    "three-cx", "A telephone on a screen",
        [WINDOW, "M8.3 8h2l1 2.7-1.3 1a7 7 0 0 0 2.7 2.7l1-1.3 2.7 1v1.7a1.5 1.5 0 0 1-1.6 1.5A8.5 8.5 0 0 1 7 9.5 1.5 1.5 0 0 1 8.3 8z"], "M8.3 8h2l1 2.7-1.3 1a7 7 0 0 0 2.7 2.7l1-1.3 2.7 1v1.7a1.5 1.5 0 0 1-1.6 1.5A8.5 8.5 0 0 1 7 9.5 1.5 1.5 0 0 1 8.3 8z", [(17.6, 8., 1.2)];
    "microsoft-teams", "Several people round a table",
        ["M14.2 5a2.2 2.2 0 1 1-4.4 0a2.2 2.2 0 1 1 4.4 0z", "M20.5 14c0 2.2-3.8 4-8.5 4s-8.5-1.8-8.5-4 3.8-4 8.5-4 8.5 1.8 8.5 4z", "M12 18v3.5"], "M20.5 14c0 2.2-3.8 4-8.5 4s-8.5-1.8-8.5-4 3.8-4 8.5-4 8.5 1.8 8.5 4z", [(3.8, 8.3, 1.8), (20.2, 8.3, 1.8), (12., 14., 1.1)];
    "zoom", "Two faces, each in a frame",
        ["M2.5 5.5h8.5v13H2.5z", "M13 5.5h8.5v13H13z", "M4.5 18.5v-1a2.2 2.2 0 0 1 4.5 0v1", "M15 18.5v-1a2.2 2.2 0 0 1 4.5 0v1"], "M2.5 5.5h8.5v13H2.5z", [(6.75, 11., 1.7), (17.25, 11., 1.7)];
    "jitsi-meet", "People in a browser",
        [WINDOW, BAR, "M6 17v-.5a2.3 2.3 0 0 1 4.6 0V17", "M13.4 17v-.5a2.3 2.3 0 0 1 4.6 0V17"], WINDOW, [(8.3, 12.2, 1.4), (15.7, 12.2, 1.4)];
    "mumble", "A headset",
        ["M4 14V11.5a8 8 0 0 1 16 0V14", "M4 12.5h2.5V18H5a1.5 1.5 0 0 1-1.5-1.5V13", "M20 12.5h-2.5V18H19a1.5 1.5 0 0 0 1.5-1.5V13", "M19 18v.5a2.5 2.5 0 0 1-2.5 2.5H14"], "M4 12.5h2.5V18H5a1.5 1.5 0 0 1-1.5-1.5V13zM20 12.5h-2.5V18H19a1.5 1.5 0 0 0 1.5-1.5V13z", [(12.6, 21., 1.4)];
    "sip-provider", "A telephone line that comes to the house",
        ["M5.5 21V3", "M2.5 6.5h6", "M8 6.5c4 5 8 5.5 13.5 5", "M13 21.5v-4.5l4.25-3.5L21.5 17v4.5z"], "M13 21.5v-4.5l4.25-3.5L21.5 17v4.5z", [(17.25, 18.3, 1.2)];

    // ---- games ------------------------------------------------------------------------------------------
    "game-server", "A controller on a machine",
        [SLAB, "M8 3.5h8c2.3 0 3.3 2 3.7 4.7.3 2.3-.2 3.8-1.7 3.8-1.3 0-2-1-2.7-2.2H8.7C8 11 7.3 12 6 12c-1.5 0-2-1.5-1.7-3.8C4.7 5.5 5.7 3.5 8 3.5z"], "M8 3.5h8c2.3 0 3.3 2 3.7 4.7.3 2.3-.2 3.8-1.7 3.8-1.3 0-2-1-2.7-2.2H8.7C8 11 7.3 12 6 12c-1.5 0-2-1.5-1.7-3.8C4.7 5.5 5.7 3.5 8 3.5z", [(8.7, 6.7, 1.1), (15.3, 6.7, 1.1), (6., 18.25, 1.15)];
    "minecraft-java", "A pickaxe",
        ["M4 6.5C8 2.7 13.5 2.5 18 6c3.5 4.5 3.3 10-.5 14-.2-5-1.5-8-4-10.5S9 6.2 4 6.5z", "M13.5 10.5 3.5 20.5"], "M4 6.5C8 2.7 13.5 2.5 18 6c3.5 4.5 3.3 10-.5 14-.2-5-1.5-8-4-10.5S9 6.2 4 6.5z", [(6., 13., 1.3)];
    "minecraft-bedrock", "A spade in the ground",
        ["M14.5 3.5l6 6", "M17.5 6.5l-7 7", "M7.5 10.5l6 6c-1.5 3-5 4.5-9 4.5 0-5 0-9 3-10.5z", "M14 21h7.5"], "M7.5 10.5l6 6c-1.5 3-5 4.5-9 4.5 0-5 0-9 3-10.5z", [(8.4, 16.4, 1.2)];
    "valheim", "A boat with a square sail",
        ["M2.5 14.5c1.5 4 5 5.5 9.5 5.5s8-1.5 9.5-5.5l-3 1.5h-13z", "M12 16V2.5", "M6.5 5h11c-1 2.7-1 4.8 0 7.5h-11c1-2.7 1-4.8 0-7.5z"], "M6.5 5h11c-1 2.7-1 4.8 0 7.5h-11c1-2.7 1-4.8 0-7.5z", [(12., 2.8, 1.2)];
    "palworld", "The track of a paw",
        ["M12 11.5c2.7 0 5.5 3.3 5.5 6 0 2-1.5 3-3 3-1 0-1.5-.5-2.5-.5s-1.5.5-2.5.5c-1.5 0-3-1-3-3 0-2.7 2.8-6 5.5-6z"], "M12 11.5c2.7 0 5.5 3.3 5.5 6 0 2-1.5 3-3 3-1 0-1.5-.5-2.5-.5s-1.5.5-2.5.5c-1.5 0-3-1-3-3 0-2.7 2.8-6 5.5-6z", [(4.4, 11., 1.8), (9., 6., 2.), (15., 6., 2.), (19.6, 11., 1.8)];
    "terraria", "Ground in layers with something in it",
        ["M2.5 9.5l5-2 5 1.5 4-2.5 5 2V21h-19z", "M2.5 15.5l6-1 5 1.5 8-1.5"], "M2.5 15.5l6-1 5 1.5 8-1.5V21h-19z", [(8., 18.4, 1.2), (16., 18.4, 1.2), (5., 4., 1.6)];
    "factorio", "A works with its chimney",
        ["M2.5 21v-9.5l5.5 3.2v-3.2l5.5 3.2V4.5h4.5L19.5 21z", "M2.5 21h19", "M6.5 18h2"], "M2.5 21v-9.5l5.5 3.2v-3.2l5.5 3.2V4.5h4.5L19.5 21z", [(13., 18., 1.2), (20.5, 3.8, 1.3)];
    "counter-strike-2", "Two flags, one for each side",
        ["M5 21.5V3", "M5 4h7l-1.5 3L12 10H5", "M19 21.5V9", "M19 10h-6l1.3 2.7L13 15.5h6"], "M5 4h7l-1.5 3L12 10H5z", [(12., 20.3, 1.4)];
    "rust-game", "A camp fire",
        ["M12 3c.5 3 4.5 5 4.5 9a4.5 4.5 0 0 1-9 0c0-2 1.2-3 2-4.5.5 1 1 1.5 1.5 1.7C11.5 7 11 5 12 3z", "M4 21l16-3.5", "M4 17.5 20 21"], "M12 3c.5 3 4.5 5 4.5 9a4.5 4.5 0 0 1-9 0c0-2 1.2-3 2-4.5.5 1 1 1.5 1.5 1.7C11.5 7 11 5 12 3z", [(12., 13., 1.3)];
    "pterodactyl", "Several games, looked after from a page",
        [WINDOW, BAR, "M9.3 11.5h5.4c1.7 0 2.5 1.4 2.7 3 .1 1.3-.4 2-1.2 2-1 0-1.4-.8-1.8-1.5H9.6c-.4.7-.8 1.5-1.8 1.5-.8 0-1.3-.7-1.2-2 .2-1.6 1-3 2.7-3z"], "M9.3 11.5h5.4c1.7 0 2.5 1.4 2.7 3 .1 1.3-.4 2-1.2 2-1 0-1.4-.8-1.8-1.5H9.6c-.4.7-.8 1.5-1.8 1.5-.8 0-1.3-.7-1.2-2 .2-1.6 1-3 2.7-3z", [(5.6, 6.25, 1.05)];
    "romm", "A cartridge",
        ["M4.5 3h15a1 1 0 0 1 1 1v13h-3v4h-11v-4h-3V4a1 1 0 0 1 1-1z", "M8 7h8v5H8z", "M10 17.5V21", "M14 17.5V21"], "M8 7h8v5H8z", [(12., 9.5, 1.2)];

    // ---- language models -------------------------------------------------------------------------------------
    "ollama", "A chip that talks",
        ["M4 10h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 12 21H4a1.5 1.5 0 0 1-1.5-1.5v-8A1.5 1.5 0 0 1 4 10z", "M5.7 10V7.5", "M10.3 10V7.5", "M13.5 13.5H16", "M13.5 18H16", "M14 3h6a1.5 1.5 0 0 1 1.5 1.5v3A1.5 1.5 0 0 1 20 9h-2.5L15 11V9h-1"], "M4 10h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 12 21H4a1.5 1.5 0 0 1-1.5-1.5v-8A1.5 1.5 0 0 1 4 10z", [(8., 15.5, 1.7), (17.5, 6., 1.)];
    "llama-cpp", "A chip on small feet",
        ["M5.5 8.5h13a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 16v-6a1.5 1.5 0 0 1 1.5-1.5z", "M7.5 17.5V20", "M12 17.5V20", "M16.5 17.5V20", "M7.5 8.5V6", "M12 8.5V6", "M16.5 8.5V6", "M13 13h3.5"], "M5.5 8.5h13a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 16v-6a1.5 1.5 0 0 1 1.5-1.5z", [(8.5, 13., 1.6)];
    "lm-studio", "A chip in a window",
        [WINDOW, BAR, "M9.5 11.3h5v5h-5z", "M7 13.8h2.5", "M14.5 13.8H17"], "M9.5 11.3h5v5h-5z", [(12., 13.8, 1.1), (5.6, 6.25, 1.05)];
    "open-webui", "A talk with something that thinks",
        [BUBBLE, "M12 6.2l1.2 2.9 2.9 1.2-2.9 1.2-1.2 2.9-1.2-2.9-2.9-1.2 2.9-1.2z"], "M12 6.2l1.2 2.9 2.9 1.2-2.9 1.2-1.2 2.9-1.2-2.9-2.9-1.2 2.9-1.2z", [(18.2, 6.7, 1.1)];
    "librechat", "One talk, answered by several",
        ["M4 3h10a1.5 1.5 0 0 1 1.5 1.5v6A1.5 1.5 0 0 1 14 12H8.5L5 15v-3H4a1.5 1.5 0 0 1-1.5-1.5v-6A1.5 1.5 0 0 1 4 3z", "M6 7.5h6"], "M4 3h10a1.5 1.5 0 0 1 1.5 1.5v6A1.5 1.5 0 0 1 14 12H8.5L5 15v-3H4a1.5 1.5 0 0 1-1.5-1.5v-6A1.5 1.5 0 0 1 4 3z", [(11., 18.5, 2.), (16., 18.5, 2.), (21., 18.5, 1.6), (19.5, 8., 1.4)];
    "localai", "A chip under a roof",
        [ROOF, "M4.5 10v9.5A1.5 1.5 0 0 0 6 21h12a1.5 1.5 0 0 0 1.5-1.5V10", "M9 11.5h6v6H9z", "M7 14.5h2", "M15 14.5h2"], "M9 11.5h6v6H9z", [(12., 14.5, 1.2)];
    "vllm", "A chip that answers many",
        ["M9 2.5h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1z", "M5 6.5h3", "M16 6.5h3", "M12 10.5V18", "M12 13.5H5V18", "M12 13.5h7V18"], "M9 2.5h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1z", [(5., 19.8, 1.7), (12., 19.8, 1.7), (19., 19.8, 1.7), (12., 6.5, 1.3)];
    "comfyui", "A picture that is made in steps",
        ["M2.5 3.5h6v5h-6z", "M2.5 15.5h6v5h-6z", "M8.5 6c3 0 2 4 4.5 4.5", "M8.5 18c3 0 2-4 4.5-4.5", "M13 7h8.5v10H13z", "M13 15l3-3 5.5 4.5"], "M13 7h8.5v10H13z", [(18.6, 9.9, 1.1)];
    "stable-diffusion-webui", "A picture that a brush makes by itself",
        ["M12 19.5H4.5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v3", "M2.8 16.5l4.7-4.8 3.5 3.5", "M20.5 12.5l-5.5 5.5", "M14.8 17.5c-1.6 0-2 1.2-2 3.5 2.3 0 3.7-.4 3.7-2"], "M12 19.5H4.5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v3z", [(14.4, 8.2, 1.4)];
    "anythingllm", "Pages that can be asked",
        ["M9 20.5H5A1.5 1.5 0 0 1 3.5 19V4A1.5 1.5 0 0 1 5 2.5h7L16.5 7v1.5", "M7 9h4", "M7 13h2", "M12.5 11.5H20a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1-1.5 1.5h-3L13.5 21v-2.5h-1A1.5 1.5 0 0 1 11 17v-4a1.5 1.5 0 0 1 1.5-1.5z"], "M12.5 11.5H20a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1-1.5 1.5h-3L13.5 21v-2.5h-1A1.5 1.5 0 0 1 11 17v-4a1.5 1.5 0 0 1 1.5-1.5z", [(16.2, 15., 1.3)];
    "jupyter", "A notebook with a chart in it",
        ["M6.5 2.5h12A1.5 1.5 0 0 1 20 4v16a1.5 1.5 0 0 1-1.5 1.5h-12A1.5 1.5 0 0 1 5 20V4a1.5 1.5 0 0 1 1.5-1.5z", "M3 7h4", "M3 12h4", "M3 17h4", "M10.5 15l2-3.5 2 1.8 2.5-4"], "M6.5 2.5h12A1.5 1.5 0 0 1 20 4v16a1.5 1.5 0 0 1-1.5 1.5h-12A1.5 1.5 0 0 1 5 20V4a1.5 1.5 0 0 1 1.5-1.5z", [(12., 6.5, 1.2)];
    "whisper-wyoming", "A voice that becomes text",
        ["M3 9.5v3", "M6.3 7v8", "M9.6 9v4", "M13 7h8.5", "M13 11h8.5", "M13 15h5", "M3 19.5h18.5"], "M13 7h8.5v8H13z", [(20.4, 15., 1.1)];

    // ---- the rest ------------------------------------------------------------------------------------------------
    "script", "A job that the clock starts",
        ["M9.5 18.5h-5a2 2 0 0 1-2-2V5.5a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v3", "M6 7.5l3 2.5-3 2.5", "M21.5 16.5a5 5 0 1 1-10 0a5 5 0 1 1 10 0z", "M16.5 14v2.5h2"], "M21.5 16.5a5 5 0 1 1-10 0a5 5 0 1 1 10 0z", [(13.4, 8., 1.1)];
    "internet-service", "The globe",
        [BALL, "M2.5 12h19", "M12 2.5c3 3 4.2 6 4.2 9.5S15 18.5 12 21.5c-3-3-4.2-6-4.2-9.5S9 5.5 12 2.5z"], BALL, [(12., 12., 1.5)];
    "windows-server", "A machine with one window open",
        ["M5.5 2.5h13a1 1 0 0 1 1 1v8.3h-15V3.5a1 1 0 0 1 1-1z", "M4.5 5.8h15", SLAB, "M12.5 18.25h5"], "M4.5 5.8V3.5a1 1 0 0 1 1-1h13a1 1 0 0 1 1 1v2.3z", [(6., 18.25, 1.15)];
    "linux-server", "A machine with a line to type in",
        ["M5.5 2.5h13a1 1 0 0 1 1 1v8.3h-15V3.5a1 1 0 0 1 1-1z", "M7.5 5.2l2.2 2-2.2 2", "M12 9.3h4", SLAB, "M12.5 18.25h5"], "M5.5 2.5h13a1 1 0 0 1 1 1v8.3h-15V3.5a1 1 0 0 1 1-1z", [(6., 18.25, 1.15)];
    "macos-server", "A small flat machine",
        ["M5 9h14a2.5 2.5 0 0 1 2.5 2.5V15a2.5 2.5 0 0 1-2.5 2.5H5A2.5 2.5 0 0 1 2.5 15v-3.5A2.5 2.5 0 0 1 5 9z", "M6 20.5h12", "M13 13.2h4.5"], "M5 9h14a2.5 2.5 0 0 1 2.5 2.5V15a2.5 2.5 0 0 1-2.5 2.5H5A2.5 2.5 0 0 1 2.5 15v-3.5A2.5 2.5 0 0 1 5 9z", [(6.6, 13.2, 1.15)];
    "aws", "Machines rented far away",
        [HIGH_CLOUD, "M12 13.5v2.5", "M5 16h14v5H5z", "M12 18.5h4"], HIGH_CLOUD, [(8., 18.5, 1.1)];
    "azure", "A row of machines far away",
        [HIGH_CLOUD, "M4 17h4v4.5H4z", "M10 17h4v4.5h-4z", "M16 17h4v4.5h-4z"], "M4 17h4v4.5H4zM10 17h4v4.5h-4zM16 17h4v4.5h-4z", [(12., 8., 1.3)];
    "rss-reader", "A newspaper",
        ["M3 4h14.5v14.5A2.5 2.5 0 0 0 20 21H5.5A2.5 2.5 0 0 1 3 18.5z", "M17.5 9h4v9.5A2.5 2.5 0 0 1 19 21", "M6.5 8h7.5", "M6.5 12h3", "M6.5 16h7.5"], "M3 4h14.5v14.5A2.5 2.5 0 0 0 20 21H5.5A2.5 2.5 0 0 1 3 18.5z", [(13., 12., 1.2)];
    "linkwarden", "A page with a ribbon in it",
        ["M5 2.5h14a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 20V4A1.5 1.5 0 0 1 5 2.5z", "M12 2.5h5v8L14.5 8.5 12 10.5z", "M7 14.5h10", "M7 18h6"], "M12 2.5h5v8L14.5 8.5 12 10.5z", [(7.8, 7., 1.2)];
    "changedetection", "An eye on a page",
        ["M8 21.5H6A1.5 1.5 0 0 1 4.5 20V4A1.5 1.5 0 0 1 6 2.5h8L19.5 8v2.5", FOLD, "M9 17c1.7-2.5 3.7-3.7 6.3-3.7s4.6 1.2 6.2 3.7c-1.6 2.5-3.6 3.7-6.2 3.7S10.7 19.5 9 17z"], "M9 17c1.7-2.5 3.7-3.7 6.3-3.7s4.6 1.2 6.2 3.7c-1.6 2.5-3.6 3.7-6.2 3.7S10.7 19.5 9 17z", [(15.3, 17., 1.5)];
    "it-tools", "A spanner",
        ["M20.7 6.3l-3.7 3.7-3-3 3.7-3.7a5.8 5.8 0 0 0-7.4 7.4L3.2 17.8a2.1 2.1 0 0 0 3 3l7.1-7.1a5.8 5.8 0 0 0 7.4-7.4z"], "M20.7 6.3l-3.7 3.7-3-3 3.7-3.7a5.8 5.8 0 0 0-7.4 7.4L3.2 17.8a2.1 2.1 0 0 0 3 3l7.1-7.1a5.8 5.8 0 0 0 7.4-7.4z", [(12.2, 11.8, 1.3)];
    "folding-at-home", "A chain folded up",
        ["M4.5 17V8.5A2.5 2.5 0 0 1 9.5 8.5v7a2.5 2.5 0 0 0 5 0v-7a2.5 2.5 0 0 1 5 0V17"], "", [(4.5, 19., 1.9), (19.5, 19., 1.9), (12., 18., 1.3)];
}

/// Services that do the same as another, and share its picture.
#[rustfmt::skip]
const SAME: &[(&str, &str)] = &[
    ("hypervisor", "machines-virtual"), 
    ("container", "containers"), 
    ("ipfire", "firewall"), ("vyos", "mikrotik-routeros"), ("omada-controller", "unifi-network"), 
    ("windows-nps", "freeradius"), ("windows-dhcp", "dhcp-server"), ("kea-dhcp", "dhcp-server"),
    ("netboot-xyz", "wsus"), ("chrony", "ntp-server"), ("phpipam", "netbox"), ("rustdesk-server", "guacamole"),
    ("coredns", "dns-server"), ("windows-dns", "dns-server"),
    ("web-server", "web-front"), ("drupal", "wordpress"),  ("umami", "matomo"),  ("samba-ad-dc", "active-directory"),  ("ad-federation-services", "okta"), ("entra-connect", "entra-id"),
    ("windows-file-server", "file-server"), ("glusterfs", "ceph"), ("ftp-server", "sftpgo"),
    ("amazon-s3", "minio"), ("garage", "minio"),
    ("restic-rest-server", "restic"), ("urbackup", "time-machine"), ("bacula", "backup-server"),
    ("bareos", "backup-server"), ("synology-active-backup", "time-machine"), ("acronis-cyber-protect", "time-machine"),
    ("nakivo", "veeam-backup"), ("windows-server-backup", "backup-server"),
    ("media-server", "media"), ("komga", "kavita"),
    ("piwigo", "photos-files"), ("google-drive", "onedrive"), ("dropbox", "syncthing"), ("icloud", "onedrive"),   ("logstash", "graylog"), ("kibana", "elasticsearch"),
    ("database", "databases"),  ("cassandra", "ceph"), ("couchdb", "mongodb"),
    ("timescaledb", "influxdb"), ("phpmyadmin", "adminer"), ("pgadmin", "adminer"),
    ("mosquitto", "mqtt-broker"),  ("rocket-chat", "mattermost"),  ("sonarqube", "greenbone"), ("artifactory", "nexus-repository"),
    ("semaphore-ui", "ansible-awx"), ("configuration-manager", "wsus"),
    ("onlyoffice-docs", "collabora-online"),   ("erpnext", "odoo"), ("dolibarr", "invoice-ninja"), 
    ("osticket", "zammad"), ("firefly-iii", "actual-budget"), ("cups", "print-server"),
    ("windows-print-server", "print-server"),
    ("passbolt", "password-manager"), ("security-onion", "suricata"), ("snort", "suricata"),  
    ("milestone-xprotect", "video-surveillance"),  ("fusionpbx", "phone-system"), ("freeswitch", "asterisk"),
    ("bigbluebutton", "jitsi-meet"), ("teamspeak", "mumble"), ("satisfactory", "factorio"),
    ("project-zomboid", "rust-game"),  ("openai-api", "ai"),
    ("web-app", "web-front"), ("apple-content-caching", "macos-server"), ("google-cloud", "aws"),
    ("freshrss", "rss-reader"), ("miniflux", "rss-reader"), ("karakeep", "linkwarden"),
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_symbol_has_one_name_a_light_and_room_round_it() {
        let mut seen = HashSet::new();
        for symbol in symbols() {
            assert!(seen.insert(symbol.slug), "{} is drawn twice", symbol.slug);
            assert!(!symbol.shows.is_empty() && !symbol.node.is_empty(), "{}", symbol.slug);
            for dot in &symbol.glyph().node {
                let [x, y] = dot.center;
                let inside = |v: f32| v - dot.r > 0.9 && v + dot.r < 23.1;
                assert!(inside(x) && inside(y), "the light of {} is cut off", symbol.slug);
            }
        }
    }

    #[test]
    fn a_shared_picture_is_there_and_nothing_has_two() {
        for (from, to) in SAME {
            assert!(find(to).is_some(), "{from} shares {to}, which is not drawn");
            assert!(find(from).is_none(), "{from} has a picture of its own as well");
        }
    }

    #[test]
    fn what_nobody_has_heard_of_gets_the_picture_of_its_group() {
        assert_eq!(symbol("made-up", "media").slug, "media");
        assert_eq!(symbol("made-up", "made-up").slug, "other");
        assert_eq!(symbol("jellyfin", "media").slug, "jellyfin");
    }

    #[test]
    fn no_two_symbols_are_the_same_drawing() {
        let mut seen = HashSet::new();
        for symbol in symbols() {
            assert!(seen.insert(symbol.svg()), "{} looks like another", symbol.slug);
        }
    }
}
