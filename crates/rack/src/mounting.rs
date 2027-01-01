//! Racks that stand on the floor and racks that hang on a wall, and what follows from it.

use nexmap_model::{Device, Document, PostType, Rack};

use crate::{
    catalogue::RackKind,
    gear::Side,
    layout::{cabinet_size, hanging},
    placement::{Fixing, Slot, height_of, resize_rack},
};

/// About how high the top of a rack on a wall is, so that people can reach it.
const REACH_MM: f64 = 2000.;
/// The same for a bracket whose ports face up: low enough to look down on them.
const LOOK_DOWN_MM: f64 = 1500.;
/// Nearer the floor than this, a rack nobody measured is not drawn.
const LOWEST_MM: f64 = 300.;
/// Higher than any ceiling a rack hangs under.
pub const MOST_LIFT_MM: f64 = 6000.;

/// The most units a vertical bracket has.
pub const BRACKET_UNITS: i32 = 6;
/// How far along the wall a bracket usually reaches.
pub const BRACKET_MM: f64 = 500.;

/// The depth of an open frame on the floor.
const FRAME_MM: f64 = 750.;

/// Which way the fronts of gear in a vertical bracket point, seen from the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Facing {
    Up,
    Down,
    Left,
    Right,
}

impl Facing {
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    pub fn label(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }

    pub fn post_type(self) -> PostType {
        match self {
            Self::Up => PostType::BracketUp,
            Self::Down => PostType::BracketDown,
            Self::Left => PostType::BracketLeft,
            Self::Right => PostType::BracketRight,
        }
    }

    /// Whether the gear lies on its side, so that its width runs up the wall.
    pub fn is_sideways(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    fn of(posts: &PostType) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.post_type() == *posts)
    }
}

/// Which way a vertical bracket's gear points, or nothing for any other rack.
pub fn bracket(rack: &Rack) -> Option<Facing> {
    Facing::of(rack.post_type.as_ref()?)
}

/// Whether a rack hangs on a wall.
pub fn on_wall(rack: &Rack) -> bool {
    matches!(rack.post_type, Some(PostType::Wall | PostType::WallSwing | PostType::WallOpen))
        || bracket(rack).is_some()
}

/// Whether it is bare posts, with no sides, roof or doors.
pub fn is_open(rack: &Rack) -> bool {
    matches!(rack.post_type, Some(PostType::TwoPost | PostType::OpenFrame | PostType::WallOpen))
        || bracket(rack).is_some()
}

/// Whether nobody can get at its rear: a cabinet screwed flat to a wall.
pub fn is_shut_behind(rack: &Rack) -> bool {
    rack.post_type == Some(PostType::Wall)
}

/// How much of the wall a rack takes from its lowest edge up.
pub fn tall(rack: &Rack) -> f64 {
    // What the drawing of a bracket has over it is the fronts, turned to the viewer.
    hanging(rack).map_or_else(|| cabinet_size(rack).1, |r| r.height)
}

/// Where a rack of this height usually hangs: its top a little under two metres up, or at
/// the chest for a bracket that is looked down into.
pub fn usual_lift(rack: &Rack) -> f64 {
    let top = if bracket(rack) == Some(Facing::Up) { LOOK_DOWN_MM } else { REACH_MM };
    ((top - tall(rack)) / 50.).floor().mul_add(50., 0.).max(LOWEST_MM)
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
    if bracket(rack).is_some() {
        return 2. + 0.5 * units;
    }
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
        Some(posts) if Facing::of(posts).is_some() => "Vertical wall bracket",
        _ => "Floor cabinet",
    }
}

/// How high a rack on a wall is to hang, when somebody has said so. NexMap draws the others at the
/// usual height.
pub fn lift_said(rack: &Rack) -> Option<f64> {
    rack.floor_mm.filter(|mm| mm.is_finite() && *mm >= 0. && on_wall(rack)).map(|_| lift(rack))
}

/// How high a rack hangs, as words beside its drawing. It is drawn at a usual height where nobody
/// has said one, and that is not said as if somebody had.
pub fn lift_words(rack: &Rack) -> String {
    lift_said(rack).map_or("height not set".into(), millimetres)
}

/// The same for its top edge.
pub fn top_words(rack: &Rack) -> String {
    lift_said(rack).map_or("height not set".into(), |mm| millimetres(mm + tall(rack)))
}

/// "On the wall, 1,300 mm above the floor", or where it stands.
pub fn standing(rack: &Rack) -> String {
    if on_wall(rack) {
        let ports = match bracket(rack) {
            Some(Facing::Up) => ", ports up",
            Some(Facing::Down) => ", ports down",
            Some(Facing::Left) => ", ports to the left",
            Some(Facing::Right) => ", ports to the right",
            None => "",
        };
        match lift_said(rack) {
            Some(mm) => format!("On the wall, {} above the floor{ports}", millimetres(mm)),
            None => format!("On the wall, its height above the floor is not set{ports}"),
        }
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

/// "Ports face up"
pub fn faces(facing: Facing) -> &'static str {
    match facing {
        Facing::Up => "Ports face up",
        Facing::Down => "Ports face down",
        Facing::Left => "Ports face left",
        Facing::Right => "Ports face right",
    }
}

/// Why a rack cannot be another kind. The message can be shown as it is.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum CannotBe {
    #[error("That rack is no longer in the project.")]
    NoRack,
    #[error("A vertical bracket holds gear by its front, inside its units. {0} Nothing is changed.")]
    Bracket(String),
}

/// The gear that keeps a rack from being a bracket of so many units, and why.
fn in_the_way(document: &Document, rack: &str, units: i32) -> Option<String> {
    let gear = document.devices.iter().filter(|d| d.ru.is_some());
    let gear: Vec<&Device> =
        gear.filter(|d| d.rack_id.as_ref().is_some_and(|r| r.as_str() == rack)).collect();
    let named = |which: &dyn Fn(&Slot) -> bool| {
        let names: Vec<&str> = gear.iter().filter(|d| which(&Slot::of(d))).map(|d| d.name.as_str()).collect();
        let more = names.len().saturating_sub(3);
        let shown = names.iter().take(3).copied().collect::<Vec<_>>().join(", ");
        let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
        (!names.is_empty()).then(|| format!("{shown}{rest}"))
    };
    let said = [
        named(&|s| s.fixing == Fixing::Rail).map(|n| format!("Take off the side rails: {n}.")),
        named(&|s| s.fixing == Fixing::Rack && s.side == Side::Rear)
            .map(|n| format!("Take off the rear: {n}.")),
        named(&|s| s.fixing == Fixing::Rack && s.side == Side::Front && s.top() > i64::from(units))
            .map(|n| format!("Move to U{units} or below: {n}.")),
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// Whether a rack can be a vertical bracket of so many units with all that is in it.
pub fn check_bracket(document: &Document, rack: &str, units: i32) -> Result<(), CannotBe> {
    if !document.racks.contains(rack) {
        return Err(CannotBe::NoRack);
    }
    in_the_way(document, rack, units).map_or(Ok(()), |why| Err(CannotBe::Bracket(why)))
}

/// Builds a rack another way, where it stands. Nothing changes when its gear would have no
/// place in it.
pub fn build(document: &mut Document, rack: &str, posts: PostType) -> Result<(), CannotBe> {
    let now = document.racks.get(rack).ok_or(CannotBe::NoRack)?;
    if now.post_type.as_ref() == Some(&posts) {
        return Ok(());
    }
    let (was, will) = (bracket(now).is_some(), Facing::of(&posts).is_some());
    let height = if will { height_of(now).min(BRACKET_UNITS) } else { height_of(now) };
    if will && !was {
        check_bracket(document, rack, BRACKET_UNITS)?;
    }
    document.racks.update(rack, |r| {
        r.post_type = Some(posts);
        if was != will {
            // A depth and a height on the wall mean something else there.
            r.depth_mm = Some(if will { BRACKET_MM } else { usual_depth(height) });
            r.floor_mm = None;
        }
        if !(was && will) {
            r.preset_id = None;
        }
        r.ru_height = height;
    });
    Ok(())
}

/// Makes a rack one of the kinds on offer and returns the height it got: never lower than
/// the gear in it. A bracket goes on pointing the way it did.
pub fn set_kind(document: &mut Document, rack: &str, kind: &RackKind) -> Result<i32, CannotBe> {
    let now = document.racks.get(rack).ok_or(CannotBe::NoRack)?;
    let (facing, height) = (bracket(now), now.ru_height);
    let to_bracket = Facing::of(&kind.posts).is_some();
    if to_bracket && facing.is_none() {
        check_bracket(document, rack, BRACKET_UNITS)?;
    }
    document.racks.update(rack, |r| {
        kind.apply(r);
        r.ru_height = height;
        if let Some(facing) = facing.filter(|_| to_bracket) {
            r.post_type = Some(facing.post_type());
        } else if facing.is_some() != to_bracket {
            r.floor_mm = None;
        }
    });
    resize_rack(document, rack, kind.height).ok_or(CannotBe::NoRack)
}

/// Moves a rack between the floor and a wall, keeping as much of how it is built as makes
/// sense there.
pub fn stand(rack: &mut Rack, wall: bool) {
    if on_wall(rack) == wall {
        return;
    }
    if bracket(rack).is_some() {
        rack.depth_mm = Some(FRAME_MM);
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
        // It is drawn at the usual height, which is no reason to drill there.
        assert_eq!(standing(&wall(6)), "On the wall, its height above the floor is not set");
        assert_eq!([lift_words(&wall(6)), top_words(&wall(6))], ["height not set"; 2]);
        let said = Rack { floor_mm: Some(1300.), ..wall(6) };
        assert_eq!(lift_words(&said), "1,300 mm");
        assert_eq!(top_words(&said), millimetres(1300. + tall(&said)));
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
