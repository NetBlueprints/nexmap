//! Where each thing of a plan is, at the size it is drawn in. The drawing, the pointer, the
//! keyboard and the tour all ask here, so that what is seen is what is pressed.
//!
//! From afar a machine shows only the symbols of what runs on it, side by side. They are then
//! somewhere else than the rows of names that are there close up.

use std::{cell::RefCell, rc::Rc};

use nexmap_running::plan::{Arranged, FOOT, Part, Sheet, Spot};

/// Below this, services are shown by their symbols alone.
pub const NAMED: f32 = 0.46;

/// How much of its cell a symbol takes, and what is left of it on each side.
const SYMBOL: f32 = 0.78;
const ROUND: f32 = (1. - SYMBOL) / 2.;

pub struct Places {
    pub sheet: Rc<Sheet>,
    /// Machines show only symbols, with the places here in the order of those of the sheet.
    /// Without them things are where the sheet has them.
    afar: Option<Vec<Spot>>,
    /// The size that is for.
    scale: f32,
}

impl Places {
    fn new(sheet: &Rc<Sheet>, afar: bool, scale: f32) -> Self {
        Self { sheet: sheet.clone(), afar: afar.then(|| symbols(sheet, scale)), scale }
    }

    /// Whether machines show only the symbols of what is on them.
    pub fn is_afar(&self) -> bool {
        self.afar.is_some()
    }

    /// All that is drawn. The names of what others run on are not, from afar.
    pub fn spots(&self) -> &[Spot] {
        self.afar.as_deref().unwrap_or(&self.sheet.spots)
    }

    /// Where a thing is: the place that names or shows it. From afar, what others run on is
    /// somewhere in its machine.
    pub fn find(&self, thing: usize) -> Option<Spot> {
        let own = |s: &&Spot| s.thing == thing && !matches!(s.part, Part::Case | Part::Head);
        self.spots().iter().find(own).copied().or_else(|| {
            let at = self.sheet.spots.iter().position(|s| own(&s))?;
            self.sheet.spots[..at].iter().rev().find(|s| s.part == Part::Case).copied()
        })
    }

    /// What is drawn at a point of the sheet: the smallest thing there. A symbol has its cell,
    /// and what is empty in a machine is the machine.
    pub fn hit(&self, (x, y): (f32, f32)) -> Option<Spot> {
        let within = |[left, top, w, h]: [f32; 4]| x >= left && x < left + w && y >= top && y < top + h;
        let afar = self.is_afar();
        let under = self.spots().iter().filter(|s| match s.part {
            Part::Head => false,
            Part::Row(_) if afar => within(cell(s.at)),
            _ => within(s.at),
        });
        under.min_by(|a, b| (a.at[2] * a.at[3]).total_cmp(&(b.at[2] * b.at[3]))).copied()
    }
}

/// The cell of a symbol. Cells touch each other and never overlap.
fn cell([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let round = w / SYMBOL * ROUND;
    [x - round, y - round, w + 2. * round, h + 2. * round]
}

/// The places from afar: what runs on a machine as symbols that fill its frame, in their order.
fn symbols(sheet: &Sheet, scale: f32) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::with_capacity(sheet.spots.len());
    let mut rest = sheet.spots.as_slice();
    // What is in a frame comes right after it.
    while let Some((first, others)) = rest.split_first() {
        rest = others;
        match first.part {
            Part::Case => {
                let end = others.iter().position(|s| !is_in_a_case(s)).unwrap_or(others.len());
                let (inside, after) = others.split_at(end);
                out.push(*first);
                out.extend(inside.iter().filter(|s| s.part == Part::Foot));
                let rows: Vec<&Spot> = inside.iter().filter(|s| matches!(s.part, Part::Row(_))).collect();
                fill(first.at, &rows, scale, &mut out);
                rest = after;
            }
            // The round sign of people is larger from afar than their place on the sheet.
            Part::People => {
                let [x, y, w, h] = first.at;
                let high = h.max(PEOPLE);
                out.push(Spot { at: [x, y + (h - high) / 2., w, high], ..*first });
            }
            _ => out.push(*first),
        }
    }
    out
}

/// How large the sign of people is from afar.
pub const PEOPLE: f32 = 51.;

fn is_in_a_case(spot: &Spot) -> bool {
    matches!(spot.part, Part::Foot | Part::Host(_) | Part::Row(_))
}

fn fill([x, y, w, h]: [f32; 4], rows: &[&Spot], scale: f32, out: &mut Vec<Spot>) {
    let (wide, high) = ((w - 12.) * scale, (h - FOOT - 10.) * scale);
    let mut side = 26f32;
    // As large as there is room for. However small that is, they stay in their frame.
    while side > 0.1 && (wide / side).floor() * (high / side).floor() < rows.len() as f32 {
        side = if side > 5. { side - 0.5 } else { side * 0.95 };
    }
    let across = (wide / side).floor().max(1.) as usize;
    let step = (wide / across as f32).min(side * 1.15);
    out.extend(rows.iter().enumerate().map(|(i, row)| {
        let left = (i % across) as f32 * step + side * ROUND;
        let top = (i / across) as f32 * side + side * ROUND;
        let long = side * SYMBOL / scale;
        Spot { at: [x + 6. + left / scale, y + 6. + top / scale, long, long], ..**row }
    }));
}

/// The places as they were asked for last. They are worked out anew only when the sheet is
/// another, or its size from afar.
#[derive(Default)]
pub struct Known(RefCell<Option<Rc<Places>>>);

impl Known {
    pub fn at(&self, sheet: &Rc<Sheet>, direction: Arranged, scale: f32) -> Rc<Places> {
        let afar = scale < NAMED && direction == Arranged::ByMachine;
        let mut known = self.0.borrow_mut();
        let good = known
            .as_ref()
            .filter(|p| Rc::ptr_eq(&p.sheet, sheet) && p.is_afar() == afar && (!afar || p.scale == scale));
        if let Some(places) = good {
            return places.clone();
        }
        let places = Rc::new(Places::new(sheet, afar, scale));
        *known = Some(places.clone());
        places
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::{collections::HashSet, rc::Rc};

    use gpui_kit::{
        AppContext as _, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
        component::{Root, ThemeMode},
        point, px, size,
    };
    use nexmap_model::Document;
    use nexmap_running::{
        examples,
        plan::{Arranged, FOOT, Is, Key, Part, add_service},
    };

    use super::super::{
        paint::{Drop, Eye},
        stage::Drag,
        view::Plan,
    };
    use crate::editor::Session;

    /// On both sides of every size at which something is drawn in another way.
    const SCALES: [f32; 13] = [0.05, 0.09, 0.15, 0.26, 0.27, 0.35, 0.44, 0.459, 0.461, 0.49, 0.51, 1., 1.6];

    fn open(cx: &mut TestAppContext, design: Document) -> (Entity<Plan>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(ThemeMode::Dark, cx);
            cx.set_reduce_motion(true);
        });
        let slot = Rc::new(std::cell::RefCell::new(None));
        let inside = slot.clone();
        let (_, cx) = cx.add_window_view(move |window, cx| {
            let session = cx.new(|_| Session::new(design));
            let plan = cx.new(|cx| Plan::new(session, window, cx));
            *inside.borrow_mut() = Some(plan.clone());
            Root::new(plan, window, cx)
        });
        cx.simulate_resize(size(px(1500.), px(940.)));
        let plan = slot.borrow().clone().unwrap();
        draw(cx);
        (plan, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// The design from this near, with this place of the sheet in the middle, and nothing chosen.
    fn look(plan: &Entity<Plan>, scale: f32, mid: (f32, f32), cx: &mut VisualTestContext) {
        plan.update(cx, |plan, cx| {
            plan.choose_key(None, cx);
            plan.fits = false;
            let (w, h) = plan.size;
            plan.eye = Eye { scale, at: (w / 2. - mid.0 * scale, h / 2. - mid.1 * scale) };
            cx.notify();
        });
        draw(cx);
    }

    /// What the last frame has shown, and the middle of it in the window.
    fn drawn(plan: &Entity<Plan>, cx: &mut VisualTestContext) -> Vec<(usize, Point<Pixels>)> {
        plan.read_with(cx, |plan, _| {
            let kept = plan.kept.borrow();
            let mid = |[x, y, w, h]: [f32; 4]| plan.origin + point(px(x + w / 2.), px(y + h / 2.));
            kept.drawn.iter().map(|(thing, at)| (*thing, mid(*at))).collect()
        })
    }

    /// Three services on two machines.
    fn few() -> Document {
        let mut design = examples::bare();
        let on = design.devices.iter().find(|d| d.name == "Host 2").map(|d| Key::Device(d.id.clone()));
        let on = on.unwrap().target();
        for kind in ["postgresql", "gitea", "caddy"] {
            add_service(&mut design, Ok(nexmap_services::find(kind).unwrap()), on.as_ref());
        }
        design
    }

    fn check(design: Document, cx: &mut TestAppContext) {
        let (plan, cx) = open(cx, design);
        for direction in [Arranged::ByMachine, Arranged::ByNeed] {
            plan.update(cx, |plan, cx| plan.turn(direction, cx));
            draw(cx);
            let (wide, high) = plan.read_with(cx, |plan, _| plan.sheet.size);
            let mut seen = HashSet::new();
            for scale in SCALES {
                let said = format!("{direction:?} at {scale}");
                // Not in the middle of the sheet only, or a frame at the edge of the window is never seen.
                for mid in [(wide / 2., high / 2.), (wide * 0.2, high * 0.3)] {
                    look(&plan, scale, mid, cx);
                    let all = drawn(&plan, cx);
                    assert!(!all.is_empty(), "nothing is drawn, {said}");
                    plan.read_with(cx, |plan, _| {
                        for (thing, at) in &all {
                            let aim = plan.aim(*at).map(|i| &plan.design.things[i].name);
                            let own = &plan.design.things[*thing];
                            assert_eq!(aim, Some(&own.name), "{said}");
                            assert_eq!(plan.aim(*at), Some(*thing), "{said}");
                            if own.is == Is::Service {
                                seen.insert(*thing);
                            }
                        }
                    });
                    // Some of them with the pointer itself, clear of what floats over the drawing.
                    let (origin, (w, h)) = plan.read_with(cx, |plan, _| (plan.origin, plan.size));
                    let free: Vec<_> = all
                        .iter()
                        .filter(|(_, at)| {
                            let p = *at - origin;
                            p.x > px(40.) && p.x < px(w - 340.) && p.y > px(80.) && p.y < px(h - 90.)
                        })
                        .copied()
                        .collect();
                    for (thing, at) in free.iter().step_by((free.len() / 6).max(1)) {
                        let key = plan.read_with(cx, |plan, _| plan.design.things[*thing].key.clone());
                        look(&plan, scale, mid, cx);
                        cx.simulate_click(*at, Modifiers::default());
                        draw(cx);
                        let picked = plan.read_with(cx, |plan, _| plan.picked.clone());
                        assert_eq!(picked, std::slice::from_ref(&key), "a click, {said}");
                        look(&plan, scale, mid, cx);
                        cx.simulate_mouse_down(*at, MouseButton::Left, Modifiers::default());
                        let to = *at + point(px(9.), px(9.));
                        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
                        plan.update(cx, |plan, _| {
                            if key.service().is_some() {
                                assert!(matches!(plan.drag, Some(Drag::Moving { .. })), "{said}");
                                assert_eq!(plan.picked, [key], "the start of a drag, {said}");
                            }
                            plan.drag = None;
                        });
                    }
                }
            }
            let services = plan
                .read_with(cx, |plan, _| plan.design.things.iter().filter(|t| t.is == Is::Service).count());
            assert_eq!(seen.len(), services, "every service was drawn at some size");
        }
    }

    #[gpui_kit::test]
    fn what_is_drawn_is_what_is_pressed_among_three(cx: &mut TestAppContext) {
        check(few(), cx);
    }

    #[gpui_kit::test]
    fn what_is_drawn_is_what_is_pressed_in_an_office(cx: &mut TestAppContext) {
        check(examples::office(), cx);
    }

    #[gpui_kit::test]
    fn what_is_drawn_is_what_is_pressed_among_hundreds(cx: &mut TestAppContext) {
        check(examples::large(60, 540), cx);
    }

    fn named(plan: &Entity<Plan>, name: &str, cx: &mut VisualTestContext) -> usize {
        plan.read_with(cx, |plan, _| plan.design.at(&plan.key_of(name).unwrap()).unwrap())
    }

    /// The gaps between symbols, and every bit of a frame: a symbol, or the machine.
    #[gpui_kit::test]
    fn from_afar_a_frame_holds_its_symbols_and_else_its_machine(cx: &mut TestAppContext) {
        for design in [few(), examples::office(), examples::large(60, 540)] {
            let (plan, cx) = open(cx, design);
            for scale in [0.05, 0.2, 0.459] {
                look(&plan, scale, (400., 300.), cx);
                plan.read_with(cx, |plan, _| {
                    let places = plan.places();
                    let frames: Vec<_> = places.spots().iter().filter(|s| s.part == Part::Case).collect();
                    let mut empty = 0;
                    for frame in frames {
                        let [x, y, w, h] = frame.at;
                        for step in 0..1600u16 {
                            let (across, down) = (f32::from(step % 40), f32::from(step / 40));
                            let p = (x + (across + 0.5) * w / 40., y + (down + 0.5) * h / 40.);
                            let hit = places.hit(p).unwrap();
                            assert_eq!(plan.design.machine(hit.thing), frame.thing);
                            assert_ne!(plan.design.things[hit.thing].is, Is::Host, "a name nobody sees");
                            empty += u32::from(hit.thing == frame.thing);
                            if matches!(hit.part, Part::Row(_)) {
                                let [left, top, long, _] = hit.at;
                                let round = long * 0.15;
                                assert!(p.0 > left - round && p.0 < left + long + round);
                                assert!(p.1 > top - round && p.1 < top + long + round);
                                // And nothing hangs out of the frame.
                                assert!(left >= x && left + long <= x + w);
                                assert!(top >= y && top + long <= y + h - FOOT);
                            }
                        }
                    }
                    assert!(empty > 0);
                });
            }
        }
    }

    #[gpui_kit::test]
    fn everything_that_points_at_a_service_from_afar_points_at_its_symbol(cx: &mut TestAppContext) {
        let (plan, cx) = open(cx, examples::office());
        let (wide, high) = plan.read_with(cx, |plan, _| plan.sheet.size);
        look(&plan, 0.45, (wide / 2., high / 2.), cx);
        let all = drawn(&plan, cx);
        let middle = |thing: usize| all.iter().find(|d| d.0 == thing).unwrap().1;
        // The frame of the tour is round the symbol.
        let shown = plan.read_with(cx, |plan, _| plan.design.at(&plan.to_show(false).unwrap()).unwrap());
        let frame = cx.debug_bounds("tour-service").unwrap();
        assert!(frame.contains(&middle(shown)) && frame.size.width < px(30.), "{frame:?}");
        // What is let go over a symbol goes in front of it, and into the frame beside one.
        let (first, second) = (named(&plan, "Invoices", cx), named(&plan, "MariaDB", cx));
        plan.read_with(cx, |plan, _| {
            assert_eq!(plan.landing_at(middle(first), false), Some(Drop::Before(first)));
            let frame = plan.sheet.spots.iter().find(|s| s.part == Part::Case).unwrap();
            let edge = plan.over(frame.at[0] + 2., frame.at[1] + 2.);
            let edge = plan.origin + point(px(edge.0), px(edge.1));
            assert_eq!(plan.landing_at(edge, false), Some(Drop::On(frame.thing)));
        });
        cx.simulate_mouse_down(middle(second), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(middle(first), MouseButton::Left, Modifiers::default());
        draw(cx);
        cx.simulate_mouse_up(middle(first), MouseButton::Left, Modifiers::default());
        draw(cx);
        plan.read_with(cx, |plan, _| {
            let at = |name: &str| plan.design.at(&plan.key_of(name).unwrap()).unwrap();
            assert_eq!(plan.design.things[at("MariaDB")].on, plan.design.things[at("Invoices")].on);
            assert_eq!(plan.picked, [plan.key_of("MariaDB").unwrap()]);
        });
    }

    /// Part of a frame out of the window does not move the symbols in it.
    #[gpui_kit::test]
    fn symbols_stay_where_they_are_when_the_drawing_slides(cx: &mut TestAppContext) {
        let (plan, cx) = open(cx, examples::office());
        let (wide, high) = plan.read_with(cx, |plan, _| plan.sheet.size);
        look(&plan, 0.44, (wide / 2., high / 2.), cx);
        let before = drawn(&plan, cx);
        let by = |plan: &Plan| plan.eye.at;
        let from = plan.read_with(cx, |plan, _| by(plan));
        look(&plan, 0.44, (wide / 2., high / 2. + 1100.), cx);
        let to = plan.read_with(cx, |plan, _| by(plan));
        let after = drawn(&plan, cx);
        assert!(!after.is_empty() && after.len() < before.len(), "some are out of the window");
        for (thing, at) in after {
            let was = before.iter().filter(|b| b.0 == thing);
            let near = |b: &(usize, Point<Pixels>)| {
                let x = f32::from(at.x - b.1.x) - (to.0 - from.0);
                x.hypot(f32::from(at.y - b.1.y) - (to.1 - from.1)) < 0.1
            };
            assert!(was.into_iter().any(near));
        }
    }

    /// They are kept while the pointer moves and the drawing slides.
    #[gpui_kit::test]
    fn places_are_worked_out_once_for_a_size(cx: &mut TestAppContext) {
        let (plan, cx) = open(cx, examples::office());
        look(&plan, 0.4, (400., 300.), cx);
        let first = plan.read_with(cx, |plan, _| plan.places());
        look(&plan, 0.4, (500., 200.), cx);
        assert!(Rc::ptr_eq(&first, &plan.read_with(cx, |plan, _| plan.places())));
        look(&plan, 0.41, (500., 200.), cx);
        assert!(!Rc::ptr_eq(&first, &plan.read_with(cx, |plan, _| plan.places())));
    }
}
