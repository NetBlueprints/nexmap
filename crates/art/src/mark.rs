//! The NexMap mark: one traced route that spells an N, from where you are to
//! the one lit node.

use crate::path::{Path, Pt, lerp, num};
use crate::theme::{Theme, hex};

/// Side of the square the mark is drawn in.
pub const MARK_SIZE: f32 = 32.;
/// Corner radius of the app icon's tile.
pub const MARK_RADIUS: f32 = 7.;

/// A point on the mark's route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkNode {
    pub center: Pt,
    pub r: f32,
    /// How far along the trace it sits, 0 to 1: when to light it.
    pub at: f32,
    /// True for the one blue node.
    pub accent: bool,
}

/// The mark as geometry. Draw the trace from start to end and light each node
/// as the line reaches it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// One unbroken, ordered line, stroked with round caps and joins.
    pub trace: Path,
    pub stroke: f32,
    pub nodes: [MarkNode; 2],
}

const ROUTE: [Pt; 4] = [[7.5, 24.5], [7.5, 7.5], [24.5, 24.5], [24.5, 15.]];

/// The mark on its 32-unit grid.
pub fn mark() -> Mark {
    Mark {
        trace: Path::polyline(&ROUTE, false),
        stroke: 3.,
        nodes: [
            MarkNode { center: [7.5, 24.5], r: 2.9, at: 0., accent: false },
            MarkNode { center: [24.5, 8.5], r: 4., at: 1., accent: true },
        ],
    }
}

/// The first part of the trace, from 0 to 1 of its length, for drawing it on.
/// The last point is the tip of the pen.
pub fn mark_trace(progress: f32) -> Vec<Pt> {
    let legs: Vec<f32> = ROUTE.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).collect();
    let mut left = progress.clamp(0., 1.) * legs.iter().sum::<f32>();
    let mut out = vec![ROUTE[0]];
    for (leg, pair) in legs.iter().zip(ROUTE.windows(2)) {
        if left < leg - 1e-4 {
            if left > 0. {
                out.push(lerp(pair[0], pair[1], left / leg));
            }
            break;
        }
        out.push(pair[1]);
        left -= leg;
    }
    out
}

fn body(line: &str, accent: &str) -> String {
    let mark = mark();
    let mut out = format!(
        r#"<path fill="none" stroke="{line}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" d="{}"/>"#,
        num(mark.stroke),
        mark.trace.to_svg()
    );
    for node in mark.nodes {
        let fill = if node.accent { accent } else { line };
        out.push_str(&format!(
            r#"<circle fill="{fill}" cx="{}" cy="{}" r="{}"/>"#,
            num(node.center[0]),
            num(node.center[1]),
            num(node.r)
        ));
    }
    out
}

/// The bare mark in the theme's ink, for use on the page.
pub fn mark_svg(theme: Theme) -> String {
    let inner = body(&hex(theme.ink()), &hex(theme.accent()));
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">{inner}</svg>"#)
}

/// The app icon: the mark on a tile of ink, for a page in the given theme.
pub fn app_icon_svg(theme: Theme) -> String {
    let (tile, line, accent) = match theme {
        Theme::Light => ([10, 10, 10], [255, 255, 255], Theme::Dark.accent()),
        Theme::Dark => ([250, 250, 250], [10, 10, 10], Theme::Light.accent()),
    };
    let inner = body(&hex(line), &hex(accent));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="{MARK_RADIUS}" fill="{}"/>{inner}</svg>"#,
        hex(tile)
    )
}
