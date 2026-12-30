//! What a tour of the floors does for somebody who would rather watch.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use gpui_kit::*;
use nexmap_ground::{
    find::Target,
    joined::{self, How},
    outlines, placing,
    written::Homes,
};
use nexmap_model::{Id, Point as Place, Rect, Spot, SpotKind, SpotThing};

use super::{
    screen::ROOMY,
    view::{Floors, Tool},
};

impl Floors {
    /// Shows the list or the details with nothing in the hand, whatever the last step left.
    fn begin_step(&mut self, list: bool, window: &mut Window, cx: &mut Context<Self>) {
        (self.hand, self.naming, self.popup, self.said) = (None, None, None, None);
        self.tool = Tool::Select;
        self.drop_draft();
        self.find.update(cx, |find, cx| find.set_value("", window, cx));
        let roomy = f32::from(window.viewport_size().width) >= ROOMY;
        if list {
            self.library_open = Some(true);
        }
        self.panel_open = Some(if roomy { self.panel_open.unwrap_or(true) || !list } else { !list });
        self.sift(cx);
        cx.notify();
    }

    /// Nothing is chosen, and the list of what is not placed is there.
    pub(crate) fn tour_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_step(true, window, cx);
        self.choose(Vec::new(), cx);
    }

    /// Puts down the first thing that waits.
    pub(crate) fn tour_place(&mut self, cx: &mut Context<Self>) {
        self.hand = None;
        let waiting = self.waiting.iter().find(|w| !w.nowhere).or_else(|| self.waiting.first());
        if let Some(what) = waiting.map(|w| w.what.clone()) {
            let at = self.good_place(&what);
            self.put(&what, at, cx);
        }
    }

    /// Draws a room that is not drawn yet, over the part of the floor that is still free.
    pub(crate) fn tour_draw(&mut self, cx: &mut Context<Self>) {
        (self.naming, self.draft) = (None, Default::default());
        let Some(plan) = self.plan.clone() else { return };
        let free = self.free_part();
        let homes = Homes::new(&self.doc);
        let here = |id: &Id| {
            self.doc.spots.iter().any(|s| {
                let at = Place { x: s.x, y: s.y };
                s.floor_plan_id == plan && free.contains(at) && homes.belongs(&s.what, id)
            })
        };
        let rooms = outlines::rooms_to_choose(&self.doc, &plan, &[]);
        // The one whose things stand there already, or a new one.
        let room = rooms.into_iter().filter_map(|r| r.id).find(here);
        let (right, bottom) = (free.x + free.width, free.y + free.height);
        let corners = [(free.x, free.y), (right, free.y), (right, bottom), (free.x, bottom)]
            .map(|(x, y)| Place { x, y });
        let made = self.change("Draw a room", cx, |doc| {
            let room = match room {
                Some(room) => room,
                None => outlines::new_room(doc, &plan, "New room")?,
            };
            outlines::draw(doc, &plan, &corners, Some(&room))
        });
        if made.is_some() {
            self.choose_room(made, cx);
        }
    }

    /// The largest part between the drawn rooms that none of them has, or else the middle.
    fn free_part(&self) -> Rect {
        let Some(sheet) = self.sheet() else { return Rect::default() };
        let mut xs: Vec<f64> = sheet.rooms.iter().flat_map(|r| &r.outline.corners).map(|p| p.x).collect();
        let mut ys: Vec<f64> = sheet.rooms.iter().flat_map(|r| &r.outline.corners).map(|p| p.y).collect();
        for all in [&mut xs, &mut ys] {
            all.sort_by(f64::total_cmp);
            all.dedup();
        }
        let sides = |all: &[f64]| all.windows(2).map(|w| (w[0], w[1] - w[0])).collect::<Vec<_>>();
        let (across, down) = (sides(&xs), sides(&ys));
        let taken = |r: &Rect| sheet.rooms.iter().any(|room| room.outline.contains(r.center()));
        let holds = |r: &Rect| sheet.spots.iter().any(|s| r.contains(Place { x: s.x, y: s.y }));
        let parts = across
            .iter()
            .flat_map(|&(x, width)| down.iter().map(move |&(y, height)| Rect { x, y, width, height }))
            .filter(|r| !taken(r));
        let size = |r: &Rect| (holds(r), r.width * r.height);
        let best = parts.max_by(|a, b| {
            let (a, b) = (size(a), size(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        let (wide, high) = self.open_plan().map_or((1., 1.), |p| (p.width, p.height));
        best.unwrap_or(Rect { x: wide * 0.4, y: high * 0.4, width: wide * 0.2, height: high * 0.2 })
    }

    /// Looks for something, and goes to the first that is found.
    pub(crate) fn tour_find(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_finding(window, cx);
        self.find.update(cx, |find, cx| find.set_value(typed.to_owned(), window, cx));
        self.sift(cx);
        self.take_line(window, cx);
        cx.notify();
    }

    /// Chooses something that a cable leads on from, to where one can go.
    pub(crate) fn tour_joined(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_step(false, window, cx);
        let leads =
            |s: &&Spot| Some(&s.floor_plan_id) == self.plan.as_ref() && self.far_end(&s.what).is_some();
        let by_cable = |s: &&Spot| {
            let device = self.doc.devices.get(s.what.id.as_str());
            device.is_some_and(|d| joined::joined(&self.doc, d).first().is_some_and(|j| j.how == How::Cable))
        };
        let all = || self.doc.spots.iter().filter(leads);
        let first = all().find(by_cable).or_else(|| all().next()).map(|s| s.id.clone());
        self.choose(first.into_iter().collect(), cx);
    }

    /// Goes to the other end of the first of its cables.
    pub(crate) fn tour_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let what = self.picked.first().and_then(|id| self.spot(id)).map(|s| s.what.clone());
        if let Some(far) = what.and_then(|what| self.far_end(&what)) {
            self.reveal(&Target::Thing(far), window, cx);
        }
    }

    fn far_end(&self, what: &SpotThing) -> Option<SpotThing> {
        let device = self.doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device)?;
        let stands = |id: &Id| {
            let thing = SpotThing::device(id.clone());
            placing::whereabouts(&self.doc, &thing).map(|_| thing)
        };
        joined::joined(&self.doc, device).iter().find_map(|j| stands(&j.far))
    }

    /// What is chosen, for telling whether it is still the same.
    pub(crate) fn tour_chosen(&self) -> Option<u64> {
        let id = self.picked.first()?;
        let mut hash = DefaultHasher::new();
        id.as_str().hash(&mut hash);
        Some(hash.finish())
    }

    /// Something was looked for, and is shown.
    pub(crate) fn tour_found(&self, cx: &App) -> bool {
        self.is_finding(cx) && (!self.picked.is_empty() || self.room.is_some())
    }

    /// Something is drawn, dragged or asked right now. What is only in the hand is not.
    pub(crate) fn is_drawing(&self) -> bool {
        self.has_hands_full() && !(self.hand.is_some() && self.drag.is_none())
    }
}
