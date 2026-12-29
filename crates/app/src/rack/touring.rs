//! What a tour needs of the rack designer: where things are, and a few things to open.

use gpui_kit::{App, Bounds, Context, Div, point, px, size};
use nexmap_model::{DeviceType, Id, PortRef, Rect};
use nexmap_rack::{catalogue::gear, placement::Space};

use super::view::{Gesture, RackDesigner};
use crate::tour::{mark_at, unlike_ports};

impl RackDesigner {
    /// Something is being carried or drawn, so nothing should be in the way.
    pub(crate) fn has_hands_full(&self) -> bool {
        self.placing.is_some() || !matches!(self.gesture, Gesture::None | Gesture::Press { .. })
    }

    /// A question, a list or a menu of this side stands over the racks.
    /// A window of its own is open over the racks.
    pub fn has_a_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub(crate) fn has_a_window(&self) -> bool {
        self.dialog.is_some()
            || self.popup.is_some()
            || self.schedule.is_some()
            || self.asking.is_some()
            || self.renaming.is_some()
            || self.writing.is_some()
    }

    pub(crate) fn key_is_open(&self) -> bool {
        self.key_shows()
    }

    /// The switch, as it has the most to show, or whatever there is.
    pub(crate) fn gear_to_show(&self) -> Option<Id> {
        let racked =
            || self.document().devices.iter().filter(|d| d.rack_id.is_some() && d.rack_id == self.rack);
        let switch = racked().find(|d| d.device_type == DeviceType::Switch);
        switch.or_else(|| racked().next()).map(|d| d.id.clone())
    }

    /// The rack that is shown has no room for one more unit at its front.
    pub(crate) fn is_full(&self) -> bool {
        let rack = self.rack.as_ref().and_then(|id| Space::in_document(self.document(), id.as_str()));
        let one = gear("sw-8").map(|gear| gear.slot(1, 1));
        rack.zip(one).is_some_and(|(space, slot)| space.lowest_free(&slot).is_none())
    }

    pub(crate) fn open_library(&mut self, cx: &mut Context<Self>) {
        self.library_open = Some(true);
        cx.notify();
    }

    pub(crate) fn open_details(&mut self, cx: &mut Context<Self>) {
        self.inspector_open = Some(true);
        if f32::from(self.root.get().size.width) < super::screen::WIDE {
            self.library_open = Some(false);
        }
        self.tab = super::view::Tab::Details;
        cx.notify();
    }

    /// Marks on the drawing, in the coordinates of the stage.
    pub(super) fn tour_marks(&self, cx: &App) -> Vec<Div> {
        if self.space.on {
            return Vec::new();
        }
        let view = self.camera.borrow().view;
        let on_stage = |r: Rect| {
            let at = view.to_screen(nexmap_model::Point { x: r.x, y: r.y });
            let (w, h) = (r.width * view.scale, r.height * view.scale);
            Bounds { origin: point(px(at.x as f32), px(at.y as f32)), size: size(px(w as f32), px(h as f32)) }
        };
        let seen = |id: &Id| {
            let device = self.floor.device(id)?;
            let index = self.floor.place_of(device.rack_id.as_ref()?)?;
            self.floor.seen_at(index, device, self.side)
        };
        let gear = self.gear_to_show().and_then(|id| seen(&id));
        let chosen = self.chosen(cx).first().and_then(|d| seen(&d.id));
        let port =
            |at: &PortRef| super::paint::find_port(&self.floor, self.side, (self.only(), self.focused()), at);
        let unlike = unlike_ports(self.document()).and_then(|(cage, _)| port(&cage));
        vec![
            mark_at("tour-gear", gear.map(on_stage)),
            mark_at("tour-chosen", chosen.map(on_stage)),
            mark_at("tour-port", unlike.map(on_stage)),
        ]
    }
}
