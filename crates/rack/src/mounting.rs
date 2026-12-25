//! Racks that stand on the floor and racks that hang on a wall, and what follows from it.

use nexmap_model::{PostType, Rack};

use crate::{layout::cabinet_size, placement::height_of};

/// About how high the top of a rack on a wall is, so that people can reach it.
const REACH_MM: f64 = 2000.;
/// Nearer the floor than this, a rack nobody measured is not drawn.
const LOWEST_MM: f64 = 300.;
/// Higher than any ceiling a rack hangs under.
pub const MOST_LIFT_MM: f64 = 6000.;

/// Whether a rack hangs on a wall.
pub fn on_wall(rack: &Rack) -> bool {
    matches!(rack.post_type, Some(PostType::Wall | PostType::WallSwing | PostType::WallOpen))
}

/// Whether it is bare posts, with no sides, roof or doors.
pub fn is_open(rack: &Rack) -> bool {
    matches!(rack.post_type, Some(PostType::TwoPost | PostType::OpenFrame | PostType::WallOpen))
}

/// Whether nobody can get at its rear: a cabinet screwed flat to a wall.
pub fn is_shut_behind(rack: &Rack) -> bool {
    rack.post_type == Some(PostType::Wall)
}

/// Where a rack of this height usually hangs: its top a little under two metres up.
pub fn usual_lift(rack: &Rack) -> f64 {
    let (_, height) = cabinet_size(rack);
    ((REACH_MM - height) / 50.).floor().mul_add(50., 0.).max(LOWEST_MM)
}

/// How far a rack's lowest edge is above the floor, in millimetres. None at all for one
/// that stands there.
pub fn lift(rack: &Rack) -> f64 {
    if !on_wall(rack) {
        return 0.;
    }
    rack.floor_mm
        .filter(|mm| mm.is_finite() && *mm >= 0.)
        .unwrap_or_else(|| usual_lift(rack))
        .min(MOST_LIFT_MM)
}

/// About what the empty rack itself weighs, in kilograms. Makers differ, so it is a guide.
pub fn own_weight(rack: &Rack) -> f64 {
    let units = f64::from(height_of(rack));
    let (base, each) = match (on_wall(rack), is_open(rack)) {
        (true, true) => (3., 0.6),
        (true, false) => (8., 1.),
        (false, true) => (12., 0.8),
        (false, false) => (30., 2.),
    };
    (base + each * units).round()
}

/// How a rack is built, in a word or two.
pub fn describe(rack: &Rack) -> &'static str {
    match &rack.post_type {
        Some(PostType::TwoPost) => "Open 2-post rack",
        Some(PostType::OpenFrame) => "Open 4-post frame",
        Some(PostType::Wall) => "Wall cabinet",
        Some(PostType::WallSwing) => "Wall cabinet that swings out",
        Some(PostType::WallOpen) => "Open wall frame",
        _ => "Floor cabinet",
    }
}

/// "On the wall, 1,300 mm above the floor", or where it stands.
pub fn standing(rack: &Rack) -> String {
    if on_wall(rack) {
        format!("On the wall, {} above the floor", millimetres(lift(rack)))
    } else {
        "On the floor".into()
    }
}

/// "1,300 mm"
pub fn millimetres(mm: f64) -> String {
    let whole = mm.round().clamp(0., 1e6) as i64;
    if whole >= 1000 { format!("{},{:03} mm", whole / 1000, whole % 1000) } else { format!("{whole} mm") }
}

/// The mounting depth a wall cabinet of this height usually has.
fn usual_depth(height: i32) -> f64 {
    match height {
        ..=6 => 300.,
        7..=12 => 400.,
        _ => 550.,
    }
}

/// Moves a rack between the floor and a wall, keeping as much of how it is built as makes
/// sense there.
pub fn stand(rack: &mut Rack, wall: bool) {
    if on_wall(rack) == wall {
        return;
    }
    rack.post_type = Some(match (wall, is_open(rack)) {
        (true, true) => PostType::WallOpen,
        (true, false) => PostType::Wall,
        (false, true) => PostType::OpenFrame,
        (false, false) => PostType::FourPost,
    });
    // It is no longer the kind it was made as, and hangs nowhere.
    rack.preset_id = None;
    rack.floor_mm = None;
    // Nothing as deep as a floor cabinet goes on a wall.
    if wall && rack.depth_mm.is_none_or(|d| d > 600.) {
        rack.depth_mm = Some(usual_depth(height_of(rack)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::rack;

    fn wall(height: i32) -> Rack {
        Rack { post_type: Some(PostType::Wall), ..rack("w", height) }
    }

    #[test]
    fn a_wall_rack_hangs_within_reach_until_somebody_says_where() {
        for height in [4, 6, 9, 12, 15, 18] {
            let rack = wall(height);
            let top = lift(&rack) + cabinet_size(&rack).1;
            assert!((1900. ..=2000.).contains(&top), "{height}U: {top}");
        }
        assert_eq!(lift(&wall(60)), LOWEST_MM);
        let at = |mm| lift(&Rack { floor_mm: Some(mm), ..wall(6) });
        assert_eq!((at(900.), at(0.), at(1e9)), (900., 0., MOST_LIFT_MM));
        assert_eq!((at(f64::NAN), at(-5.)), (usual_lift(&wall(6)), usual_lift(&wall(6))));
        // A height on a rack that stands on the floor means nothing.
        assert_eq!(lift(&Rack { floor_mm: Some(900.), ..rack("f", 42) }), 0.);
        assert_eq!(
            standing(&Rack { floor_mm: Some(1300.), ..wall(6) }),
            "On the wall, 1,300 mm above the floor"
        );
    }

    #[test]
    fn going_to_the_wall_and_back_keeps_an_open_rack_open() {
        let mut open =
            Rack { post_type: Some(PostType::TwoPost), preset_id: Some("open-42u".into()), ..rack("r", 12) };
        stand(&mut open, true);
        assert_eq!((&open.post_type, &open.preset_id), (&Some(PostType::WallOpen), &None));
        open.floor_mm = Some(700.);
        stand(&mut open, true);
        assert_eq!(open.floor_mm, Some(700.), "it is there already");
        stand(&mut open, false);
        assert_eq!((open.post_type, open.floor_mm), (Some(PostType::OpenFrame), None));
        let mut older = Rack { depth_mm: Some(900.), ..rack("old", 12) };
        stand(&mut older, true);
        assert_eq!(older.depth_mm, Some(400.));
        assert!(on_wall(&older) && !is_open(&older) && is_shut_behind(&older));
    }
}
