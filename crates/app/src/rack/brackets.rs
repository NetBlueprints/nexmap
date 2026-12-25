//! Draws vertical wall brackets. Their ports are on an edge that nobody in front of them
//! can see, so the fronts are drawn turned to the viewer, with the wall they stand on under
//! the first unit. Below that is the gear as it hangs.

use gpui_kit::{BorderStyle, Bounds, PathBuilder, Pixels, TextAlign, fill, outline, point, px, size};
use nexmap_model::{Point, Rect};
use nexmap_rack::{
    faceplate::Material,
    layout::{CABINET_END_MM, CHANNEL_MM, OFF_WALL_MM, arms, hanging, hung},
    mounting::{Facing, bracket, faces},
};

use super::{
    floor::{Floor, Hit},
    paint::{Look, Pen, Style, style},
    palette::Palette,
};

/// The rails round the units, and the wall under the first one. Returns that there is
/// nothing round the gear.
pub(super) fn paint_rails(pen: &mut Pen, place: Rect, active: bool, names: bool, c: &Palette) -> bool {
    let line = if active { c.ink.opacity(0.7) } else { c.frame_line };
    let foot = place.y + place.height - CABINET_END_MM + OFF_WALL_MM;
    let top = place.y + CABINET_END_MM - 8.;
    for x in [place.x + CHANNEL_MM - 16., place.x + place.width - CHANNEL_MM - 8.] {
        let rail = pen.crisp(Rect { x, y: top, width: 24., height: foot - top });
        pen.window.paint_quad(fill(rail, c.post).border_widths(px(1.)).border_color(line));
    }
    // The wall is cut through here, as on a plan, so it is hatched.
    let wall = pen.crisp(Rect { x: place.x, y: foot, width: place.width, height: 16. });
    pen.quad(wall, c.wall_foot);
    let hatch = c.muted.opacity(0.55);
    let (step, tall) = (px(7.), wall.size.height);
    if tall >= px(4.) {
        let mut strokes = PathBuilder::stroke(px(1.));
        let mut x = wall.left() + step;
        while x < wall.right() {
            strokes.move_to(point(x, wall.top()));
            strokes.line_to(point((x - tall).max(wall.left()), wall.bottom()));
            x += step;
        }
        if let Ok(strokes) = strokes.build() {
            pen.window.paint_path(strokes, hatch);
        }
    }
    pen.quad(Bounds { origin: wall.origin, size: size(wall.size.width, px(1.)) }, c.muted);
    let room = pen.view.scale * (CABINET_END_MM - OFF_WALL_MM - 16.);
    if names && room >= 9. {
        let words = Style { align: TextAlign::Right, ..style(9.5, c.muted) };
        pen.text("wall", point(wall.right(), wall.bottom() + px(7.)), words);
    }
    true
}

/// The gear as it hangs, that farthest from the wall in front.
pub(super) fn paint(pen: &mut Pen, floor: &Floor, look: &Look, index: usize, c: &Palette) {
    let (Some(rack), Some(place)) = (floor.rack(index), floor.cabinet(index)) else { return };
    let (Some(area), Some(facing), Some(arms)) = (hanging(rack), bracket(rack), arms(rack)) else { return };
    let on_floor = |r: Rect| Rect { x: r.x + place.x, y: r.y + place.y, ..r };
    for arm in arms {
        let arm = pen.crisp(on_floor(arm));
        pen.window.paint_quad(fill(arm, c.post).border_widths(px(1.)).border_color(c.frame_line));
    }
    let gear: Vec<_> =
        floor.gear.get(index).into_iter().flatten().filter_map(|id| floor.device(id)).collect();
    let units = hung(rack, &gear);
    for unit in &units {
        let body = pen.crisp(on_floor(unit.rect));
        pen.quad(body, c.material(Material::BackPlate));
        if let Some(tint) = look.tints.get(&unit.device) {
            pen.quad(body, tint.opacity(0.2));
        }
        let past = unit.rect.x < area.x - 1.
            || unit.rect.y < area.y - 1.
            || unit.rect.x + unit.rect.width > area.x + area.width + 1.
            || unit.rect.y + unit.rect.height > area.y + area.height + 1.;
        // A dashed edge is a depth that nobody has given.
        let (edge, kind) = match (past, unit.guessed) {
            (true, false) => (c.warning, BorderStyle::Solid),
            (_, true) => (c.muted, BorderStyle::Dashed),
            _ => (c.frame_line, BorderStyle::Solid),
        };
        pen.window.paint_quad(outline(body, edge, kind).border_widths(px(1.)));
        let front = pen.crisp(on_floor(unit.front));
        pen.quad(front, c.material(Material::Latch));
    }
    for unit in &units {
        let body = pen.crisp(on_floor(unit.rect));
        if look.selection.contains(&unit.device) {
            pen.ring(body, c.spark, 2.);
        } else if look.hover == Some(Hit::Device(unit.device.clone())) {
            pen.ring(body, c.ink.opacity(0.55), 1.);
        }
    }
    if look.names {
        // On the largest unit when the words fit on it, or else in the middle.
        let large = units.iter().map(|u| u.rect).max_by(|a, b| {
            let size = |r: &Rect| r.width * r.height;
            size(a).total_cmp(&size(b))
        });
        let on = large.map(|r| pen.rect(on_floor(r)));
        let on = on.filter(|b| b.size.width >= px(100.) && b.size.height >= px(52.));
        way(pen, on.unwrap_or_else(|| pen.rect(on_floor(area))), on.is_none(), facing, c);
    }
}

/// Says which way the ports face, with an arrow.
fn way(pen: &mut Pen, area: Bounds<Pixels>, ground: bool, facing: Facing, c: &Palette) {
    let (wide, tall) = (f32::from(area.size.width), f32::from(area.size.height));
    if wide < 44. || tall < 44. {
        return;
    }
    let middle = area.center();
    let (dx, dy) = match facing {
        Facing::Up => (0., -1.),
        Facing::Down => (0., 1.),
        Facing::Left => (-1., 0.),
        Facing::Right => (1., 0.),
    };
    let long = 9.;
    let shown = wide >= 96.;
    let at = middle - point(px(0.), px(if shown { 12. } else { 0. }));
    let to = |along: f32, aside: f32| at + point(px(dx * along - dy * aside), px(dy * along + dx * aside));
    let mut arrow = PathBuilder::stroke(px(1.5));
    arrow.move_to(to(-long, 0.));
    arrow.line_to(to(long, 0.));
    arrow.move_to(to(long - 5., -5.));
    arrow.line_to(to(long, 0.));
    arrow.line_to(to(long - 5., 5.));
    if let Ok(arrow) = arrow.build() {
        pen.window.paint_path(arrow, c.muted);
    }
    if shown {
        let ground = ground.then(|| c.wall.opacity(0.94));
        let words = Style { align: TextAlign::Center, most: wide - 8., ground, ..style(10.5, c.muted) };
        pen.text(faces(facing), middle + point(px(0.), px(9.)), words);
    }
}

/// The unit under a point of the drawing of the gear as it hangs, measured from the top
/// left corner of the rack's drawing.
pub(super) fn unit_at(floor: &Floor, index: usize, at: Point) -> Option<nexmap_model::Id> {
    let gear: Vec<_> =
        floor.gear.get(index).into_iter().flatten().filter_map(|id| floor.device(id)).collect();
    hung(floor.rack(index)?, &gear).into_iter().rev().find(|u| u.rect.contains(at)).map(|u| u.device)
}
