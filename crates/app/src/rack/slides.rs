//! Gear on the last bit of its way into its place, and gear that is refused. The rack holds it
//! by then, or does not: this is only how it is drawn for a moment, in the flat view.

use std::{collections::HashMap, rc::Rc, time::Instant};

use nexmap_model::Id;
use nexmap_rack::Side;

use super::{floor::Floor, paint::Ghost};
use crate::motion::{Beat, Motion, Run};

/// More gear than this is there at once, as it is when a rack is filled from a list.
const MOST: usize = 40;
/// How far above its place gear that is let go begins, in pixels: it sits down on its rails.
const DROP: f64 = 5.;
/// How far refused gear shakes, in pixels.
const SHAKE: f32 = 3.;

struct Slide {
    /// From where, in millimetres on the floor beside its place. Gear that was let go has
    /// none, and sits down over the last few pixels.
    from: Option<(f64, f64)>,
}

/// How things stand in one frame.
#[derive(Clone, Default)]
pub struct Sliding {
    /// How far beside its place each is drawn, in millimetres.
    pub beside: Rc<HashMap<Id, (f64, f64)>>,
    /// How brightly the ears light up where they took hold.
    pub ears: f32,
    /// What was refused, and how far it is to one side in pixels.
    pub refused: Option<(Rc<Vec<Ghost>>, f32)>,
    pub moving: bool,
}

#[derive(Default)]
pub(super) struct Slides {
    gear: Option<(HashMap<Id, Slide>, Instant)>,
    refused: Option<(Rc<Vec<Ghost>>, Run)>,
    /// The next edit puts down what was in the hand.
    pub put_down: bool,
}

impl Slides {
    /// Looks at what an edit moved in the racks.
    pub fn follow(&mut self, before: &Floor, after: &Floor, side: Side, now: Instant) {
        if before.document.devices.same(&after.document.devices) {
            return;
        }
        let by_hand = std::mem::take(&mut self.put_down);
        self.gear = None;
        if before.racks.is_empty() {
            return;
        }
        let mut gear = HashMap::new();
        for (index, ids) in after.gear.iter().enumerate() {
            let same_rack = after.racks.get(index).zip(before.racks.get(index)).is_some_and(|(a, b)| a == b);
            for id in ids {
                let (Some(is), was) = (after.device(id), before.device(id)) else { continue };
                if was.is_some_and(|was| std::ptr::eq(was, is)) {
                    continue;
                }
                let Some(place) = after.seen_at(index, is, side) else { continue };
                let there = was.filter(|w| w.rack_id == is.rack_id && w.ru.is_some());
                let there = there.filter(|_| same_rack).and_then(|w| before.seen_at(index, w, side));
                let from = match there {
                    // Its name or its ports were changed, and not its place.
                    Some(at) if (at.x, at.y) == (place.x, place.y) => continue,
                    Some(_) if by_hand => None,
                    Some(at) => Some((at.x - place.x, at.y - place.y)),
                    None => None,
                };
                gear.insert(id.clone(), Slide { from });
                if gear.len() > MOST {
                    return;
                }
            }
        }
        if !gear.is_empty() {
            self.gear = Some((gear, now));
        }
    }

    /// What was let go does not fit there.
    pub fn refuse(&mut self, ghosts: Vec<Ghost>, now: Instant) {
        self.refused = Some((Rc::new(ghosts), Run::new(Beat::Refuse, now)));
    }

    /// Ends everything at once.
    pub fn settle(&mut self) {
        (self.gear, self.refused) = (None, None);
    }

    /// How things stand now, at this many pixels to the millimetre.
    pub fn frame(&self, scale: f64, now: Instant, motion: Motion) -> Sliding {
        let mut out = Sliding::default();
        if let Some((gear, since)) = &self.gear {
            let (slot, ears) = (Run::new(Beat::Slot, *since), Run::new(Beat::Light, *since));
            let left = f64::from(1. - slot.way(now, motion));
            if left > 0. {
                let from = |slide: &Slide| slide.from.unwrap_or((0., -DROP / scale.max(0.01)));
                let beside = gear.iter().map(|(id, slide)| {
                    let (x, y) = from(slide);
                    (id.clone(), (x * left, y * left))
                });
                out.beside = Rc::new(beside.collect());
            }
            out.ears = 1. - ears.way(now, motion);
            if out.beside.is_empty() && out.ears > 0. {
                out.beside = Rc::new(gear.keys().map(|id| (id.clone(), (0., 0.))).collect());
            }
            out.moving = !(slot.is_over(now, motion) && ears.is_over(now, motion));
        }
        if let Some((ghosts, run)) = self.refused.as_ref().filter(|(_, run)| !run.is_over(now, motion)) {
            let t = run.at(now, motion);
            let aside = SHAKE * (t * std::f32::consts::TAU * 2.).sin() * (1. - t);
            out.refused = Some((ghosts.clone(), aside));
            out.moving = true;
        }
        out
    }
}
