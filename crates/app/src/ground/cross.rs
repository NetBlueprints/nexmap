//! Pointing at a floor with the keyboard: the arrow keys move a cross, and Enter clicks with it.

use gpui_kit::{App, Context, Window};
use nexmap_ground::plans;
use nexmap_model::Point as Place;

use super::stage::{Drag, REACH};
use super::view::{Floors, Tool};
use crate::audio::{self, Sound};

impl Floors {
    /// Moves the cross that Enter clicks with. It begins where the pointer is, or in the middle of
    /// what is seen.
    pub(super) fn move_cross(&mut self, by: Place, further: bool, cx: &mut Context<Self>) {
        let least = if further { 24. } else { 1. } / self.eye.scale;
        let most = if further { 80. } else { 8. } / self.eye.scale;
        // From close by it goes in smaller steps, or no corner could be met.
        let finer = |n: f64| [1., 0.5, 0.2, 0.1, 0.05, 0.02, 0.01].map(|by| n * by);
        let step = |n: f64| {
            let long = finer(n.abs()).into_iter().find(|n| *n <= most).unwrap_or(most);
            if n == 0. { 0. } else { n.signum() * long.max(least) }
        };
        let by = Place { x: step(by.x), y: step(by.y) };
        let at = self.cross_begins();
        self.bring_cross(Place { x: at.x + by.x, y: at.y + by.y }, cx);
    }

    fn cross_begins(&self) -> Place {
        let seen = |p: &Place| {
            let (x, y) = self.eye.over(*p);
            (0. ..=f64::from(self.size.0)).contains(&x) && (0. ..=f64::from(self.size.1)).contains(&y)
        };
        let middle = || {
            let top = if self.tool.is_task() { self.card_ends } else { 60. };
            self.eye.back((self.size.0 / 2., f32::midpoint(top, self.size.1)))
        };
        let pointer = || self.pointer.map(|at| self.place_at(at)).filter(seen);
        self.cross.or_else(pointer).unwrap_or_else(middle)
    }

    fn bring_cross(&mut self, at: Place, cx: &mut Context<Self>) {
        let Some(plan) = self.open_plan() else { return };
        let all = plans::bounds(&self.doc, plan);
        let at = Place { x: at.x.clamp(all.x, all.x + all.width), y: at.y.clamp(all.y, all.y + all.height) };
        self.cross = Some(at);
        let (x, y) = self.eye.over(at);
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        let top = if self.tool.is_task() { f64::from(self.card_ends) + 16. } else { 70. };
        let into = |n: f64, from: f64, to: f64| if n < from { from - n } else { (to - n).min(0.) };
        let (dx, dy) = (into(x, 30., w - 30.), into(y, top.min(h / 2.), h - 40.));
        if dx != 0. || dy != 0. {
            self.eye.at = (self.eye.at.0 + dx, self.eye.at.1 + dy);
            self.fits = false;
        }
        self.follow_cross();
        cx.notify();
    }

    /// All that follows the pointer follows the cross then.
    pub(super) fn follow_cross(&mut self) {
        let Some(at) = self.cross else { return };
        self.pointer = Some(self.window_at(at));
        if self.tool == Tool::Room {
            self.snapped = Some(self.snap(at));
        }
        if let Some(Drag::Box { to, .. }) = &mut self.drag {
            *to = at;
        }
    }

    /// Where the cross is seen, which is at a wall when it is as good as there.
    pub(super) fn cross_seen(&self) -> Option<Place> {
        let snapped = self.snapped.as_ref().filter(|_| self.tool == Tool::Room).map(|s| s.at);
        self.cross.map(|at| snapped.unwrap_or(at))
    }

    /// Clicks where the cross is. The first time it only shows it.
    pub(super) fn click_with_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.cross else {
            return self.bring_cross(self.cross_begins(), cx);
        };
        if self.tool == Tool::Crop {
            match self.drag.take() {
                Some(Drag::Box { from, to }) => {
                    self.cross = None;
                    self.boxed(from, to, window, cx);
                }
                _ => {
                    audio::play(Sound::Snap, cx);
                    self.drag = Some(Drag::Box { from: at, to: at });
                }
            }
            return cx.notify();
        }
        // The same corner twice ends the room, as a click twice does.
        let corners = self.draft.corners();
        let near = |p: &Place| (p.x - at.x).hypot(p.y - at.y) * self.eye.scale < REACH;
        if self.tool == Tool::Room && corners.len() > 2 && corners.last().is_some_and(near) {
            return self.close_draft(window, cx);
        }
        self.clicked(at, None, false, 1, window, cx);
        self.follow_cross();
        cx.notify();
    }

    /// What the cross is over, in words.
    pub(super) fn cross_spoken(&self, at: Place, cx: &App) -> String {
        let Some(plan) = self.open_plan() else { return String::new() };
        let zero = Place { x: 0., y: 0. };
        let share = |n: f64, of: f64| format!("{:.0} percent", n / of.max(1.) * 100.);
        let along = self.length(zero, Place { x: at.x, y: 0. }, cx);
        let down = self.length(zero, Place { x: 0., y: at.y }, cx);
        let along = along.unwrap_or_else(|| share(at.x, plan.width));
        let down = down.unwrap_or_else(|| share(at.y, plan.height));
        let room = self.doc.outline_at(&plan.id, at).map(|o| format!(", in {}", self.room_name(o)));
        let far = self.draft.corners().last().or(self.measured.last()).and_then(|p| self.length(*p, at, cx));
        let far = far.map(|n| format!(", {n} from the last point")).unwrap_or_default();
        format!("{along} from the left, {down} from the top{}{far}", room.unwrap_or_default())
    }
}
