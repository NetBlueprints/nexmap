//! The right side: what is known about what is chosen. For a device that is the same as beside
//! the diagram, with where it stands over it. With nothing chosen it is about the floor.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::LengthUnit;
use nexmap_ground::{placing, plans, units};
use nexmap_model::{Id, Rack, RoomOutline, Spot, SpotKind};
use nexmap_plan::text::plural;

use super::view::{Floors, offer_of};
use crate::{
    assets::icon,
    editor::fields::{self, Field, Pick, choice},
    home::pieces::{icon_button, quiet},
    ui::{eyebrow, figures},
};

pub(super) const WIDE: f32 = 292.;

fn section() -> Div {
    div().flex().flex_col().gap_2p5().px_3().py_3()
}

/// A name for something and what it is.
fn fact(name: &'static str, value: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .text_sm()
        .child(div().text_color(cx.theme().muted_foreground).child(name))
        .child(div().min_w_0().truncate().child(value.into()))
}

fn button(id: &'static str, glyph: Icon, words: impl Into<SharedString>) -> Button {
    plain(id, glyph, words).outline()
}

fn plain(id: &'static str, glyph: Icon, words: impl Into<SharedString>) -> Button {
    Button::new(id).debug_selector(move || id.into()).small().w_full().icon(icon(glyph)).label(words)
}

fn title(text: impl Into<SharedString>, about: impl Into<SharedString>, cx: &App) -> Div {
    let text = text.into();
    div()
        .child(
            div()
                .id("floor-panel-title")
                .role(Role::Heading)
                .aria_label(text.clone())
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(text),
        )
        .child(quiet(about, cx))
}

/// Which way a front looks, in words. North of the sheet is up.
fn faces(turn: f64) -> &'static str {
    const WAYS: [&str; 8] =
        ["Down", "Down and left", "Left", "Up and left", "Up", "Up and right", "Right", "Down and right"];
    WAYS[(turn / 45.).round() as usize % 8]
}

impl Floors {
    pub(super) fn panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.follow_size(window, cx);
        let frame = div()
            .w(px(WIDE))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar);
        let one = if let [one] = self.picked.as_slice() { self.spot(one).cloned() } else { None };
        if let Some(spot) = one.as_ref().filter(|s| s.what.kind == SpotKind::Device) {
            // All that the diagram says of it, under where it stands.
            return frame
                .child(self.standing(spot, cx).flex_none().border_b_1().border_color(cx.theme().border))
                .child(div().flex_1().min_h_0().child(self.inspector.clone()));
        }
        let rack = one.and_then(|s| Some((self.doc.racks.get(s.what.id.as_str())?.clone(), s)));
        let room = self.room.as_ref().and_then(|id| self.outline(id)).cloned();
        let body = match (rack, room) {
            (Some((rack, spot)), _) => self.about_rack(&rack, &spot, cx),
            (_, Some(room)) => self.about_room(&room, window, cx),
            _ if !self.picked.is_empty() => self.about_several(cx),
            _ if self.open_plan().is_some() => self.about_floor(cx),
            _ => section().child(quiet("What is known about a floor, a room or a device stands here.", cx)),
        };
        frame.child(
            div()
                .id("floor-panel")
                .role(Role::Complementary)
                .aria_label("Details")
                .tab_group()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.panel_scroll)
                .child(body),
        )
    }

    /// Where a thing stands and which way it looks.
    fn standing(&self, spot: &Spot, cx: &mut Context<Self>) -> Div {
        let room = self.doc.outline_at(&spot.floor_plan_id, spot.at()).map(|o| self.room_name(o));
        let offer = offer_of(&self.doc, &spot.what).is_some() && self.offers.is_empty();
        let what = spot.what.clone();
        section()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(eyebrow("On the plan", cx))
                    .child(div().flex_1())
                    .child(
                        icon_button("spot-show", Icon::Topology, "Show where it is drawn")
                            .debug_selector(|| "spot-show".into())
                            .on_click(cx.listener(|this, _, _, cx| this.show_drawn(cx))),
                    )
                    .child(
                        icon_button("spot-off", Icon::Unpin, "Take it off the plan")
                            .debug_selector(|| "spot-off".into())
                            .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                    ),
            )
            .child(fact("Stands in", room.unwrap_or_else(|| "No drawn room".into()), cx))
            .child(self.turning(spot.turn.or((spot.what.kind == SpotKind::Rack).then_some(0.)), cx))
            .when(offer, |el| {
                el.child(button("spot-offer", Icon::Location, "Set its room to where it stands").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.ask_about(std::slice::from_ref(&what));
                        this.take_offer(cx);
                    }),
                ))
            })
    }

    fn turning(&self, turn: Option<f64>, cx: &mut Context<Self>) -> Div {
        let now = turn.map_or("Not said", faces);
        div()
            .flex()
            .items_center()
            .gap_1()
            .text_sm()
            .child(div().flex_1().text_color(cx.theme().muted_foreground).child("Its front looks"))
            .child(now)
            .child(
                icon_button("turn-left", Icon::Undo, "Turn to the left (Shift T)")
                    .debug_selector(|| "turn-left".into())
                    .on_click(cx.listener(|this, _, _, cx| this.turn_picked(-45., cx))),
            )
            .child(
                icon_button("turn-right", Icon::Redo, "Turn to the right (T)")
                    .debug_selector(|| "turn-right".into())
                    .on_click(cx.listener(|this, _, _, cx| this.turn_picked(45., cx))),
            )
    }

    fn about_rack(&mut self, rack: &Rack, spot: &Spot, cx: &mut Context<Self>) -> Div {
        let gear = self.doc.devices.iter().filter(|d| d.rack_id.as_ref() == Some(&rack.id)).count();
        section()
            .child(title(placing::name(&self.doc, &spot.what), "Rack", cx))
            .child(fact("Height", format!("{} U", rack.ru_height), cx))
            .child(fact("Holds", plural(gear, "device"), cx))
            .child(
                button("rack-open", Icon::Rack, "Open in Racks")
                    .on_click(cx.listener(|this, _, _, cx| this.show_drawn(cx))),
            )
            .child(div().h(px(1.)).bg(cx.theme().border))
            .child(self.standing(spot, cx).p_0())
    }

    fn about_several(&mut self, cx: &mut Context<Self>) -> Div {
        section()
            .child(title(plural(self.picked.len(), "thing"), "Chosen together", cx))
            .child(
                div()
                    .flex()
                    .gap_1p5()
                    .child(
                        button("several-left", Icon::Undo, "Turn left")
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| this.turn_picked(-45., cx))),
                    )
                    .child(
                        button("several-right", Icon::Redo, "Turn right")
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| this.turn_picked(45., cx))),
                    ),
            )
            .child(
                button("several-off", Icon::Unpin, "Take them off the plan")
                    .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
            )
            .child(quiet(
                match Self::unit(cx) {
                    LengthUnit::Metres => {
                        "The arrow keys move them by 10 centimetres, and with Shift by a metre."
                    }
                    LengthUnit::Feet => "The arrow keys move them by 3 inches, and with Shift by a foot.",
                },
                cx,
            ))
    }

    fn about_room(&mut self, room: &RoomOutline, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let sheet = self.sheet();
        let here = sheet.as_ref().map_or(0, |s| {
            let own = s.rooms.iter().position(|r| r.outline.id == room.id);
            self.crowd.inside.iter().filter(|i| own.is_some() && **i == own).count()
        });
        let place = room.location_id.clone().filter(|id| self.doc.locations.contains(id.as_str()));
        let waits = place.as_ref().map_or(0, |id| {
            let all = placing::not_placed(&self.doc, self.plan.as_ref(), Some(id));
            all.iter().filter(|w| placing::belongs(&self.doc, &w.what, id)).count()
        });
        let twice = self
            .doc
            .room_outlines
            .iter()
            .filter(|o| o.location_id.is_some() && o.location_id == room.location_id)
            .count();
        let name = place
            .as_ref()
            .map(|id| fields::field(&self.session, Field::PlaceName, std::slice::from_ref(id), window, cx));
        section()
            .child(title(self.room_name(room), "Room", cx))
            .children(name)
            .when_some(self.extent(room, cx), |el, area| el.child(fact("Floor space", area, cx)))
            .child(fact("Stands in it", plural(here, "thing"), cx))
            .when(twice > 1, |el| {
                el.child(quiet(format!("This room is drawn in {twice} parts. They belong together."), cx))
            })
            .when(waits > 0, |el| {
                let words = format!("Put all of this room here ({waits})");
                el.child(
                    plain("room-put-all", Icon::Location, words)
                        .primary()
                        .on_click(cx.listener(|this, _, _, cx| this.put_all(cx))),
                )
            })
            .child(
                button("room-which", Icon::Edit, if place.is_some() { "It is another room" } else { "Say which room it is" })
                    .on_click(cx.listener(|this, _, window, cx| this.rename_room(window, cx))),
            )
            .child(
                button("room-remove", Icon::Trash, "Delete the drawn walls")
                    .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
            )
            .child(quiet(
                "Drag a corner or a wall to change it. Click a wall twice for one more corner, and press Backspace on a corner to take it away.",
                cx,
            ))
    }

    fn about_floor(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(plan) = self.open_plan().cloned() else { return div() };
        let name = plans::title(&self.doc, &plan);
        let mut picks: Vec<Pick> = plans::floors_to_choose(&self.doc)
            .into_iter()
            .map(|c| Pick::new(c.id.to_string(), c.name))
            .collect();
        picks.push(Pick::new("", "No floor in particular"));
        picks.push(Pick::new("new", "A new floor"));
        let now = plan.location_id.as_ref().filter(|id| self.doc.locations.contains(id.as_str()));
        let now = now.map(ToString::to_string).unwrap_or_default();
        let this = cx.entity().downgrade();
        let floor = choice("floor-of", "Floor", Some(now.into()), picks, cx, move |key, _, cx| {
            let key = key.clone();
            let _ = this.update(cx, |this, cx| this.take_floor(&key, cx));
        });
        let rooms = self.doc.room_outlines.iter().filter(|o| o.floor_plan_id == plan.id).count();
        let things = self.crowd.inside.len();
        let size = plans::size_of(&plan);
        let side = |label: &'static str, input: &Entity<InputState>, cx: &App| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(eyebrow(label, cx))
                .child(Input::new(input).small().aria_label(label))
        };
        section()
            .child(title(name, "The floor that is open", cx))
            .child(floor)
            .when(size.is_some(), |el| {
                el.child(
                    div()
                        .debug_selector(|| "floor-size".into())
                        .flex()
                        .gap_2()
                        .child(side("Width", &self.wide, cx))
                        .child(side("Depth", &self.deep, cx)),
                )
            })
            .when_some(size, |el, (wide, deep)| {
                el.child(fact("All of it", units::show_area(wide * deep, Self::unit(cx)), cx))
            })
            .when(size.is_none(), |el| {
                el.child(quiet("This floor has no scale, so nothing on it has a length.", cx))
            })
            .child(fact("Drawn rooms", rooms.to_string(), cx))
            .child(fact("Stands here", plural(things, "thing"), cx))
            .child(
                button("floor-remove", Icon::Trash, "Delete this plan")
                    .tooltip("Its rooms, devices and racks stay in the project")
                    .on_click(cx.listener(|this, _, _, cx| this.remove_floor(cx))),
            )
    }

    fn take_floor(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.clone() else { return };
        self.change("Which floor it is", cx, |doc| {
            let floor: Option<Id> = match key {
                "" => None,
                "new" => Some(plans::new_floor(doc, None)),
                id => Some(id.into()),
            };
            plans::set_floor(doc, &plan, floor.as_ref())
        });
    }

    /// How close the drawing is and the way to all of it.
    pub(super) fn corner(&self, cx: &mut Context<Self>) -> Div {
        div().absolute().right(px(14.)).bottom(px(14.)).child(
            crate::running::plan::afloat(cx)
                .flex()
                .items_center()
                .p(px(3.))
                .gap_0p5()
                .debug_selector(|| "floor-corner".into())
                .child(
                    icon_button("floor-out", Icon::ZoomOut, "Smaller")
                        .on_click(cx.listener(|this, _, _, cx| this.zoom(1. / 1.25, None, cx))),
                )
                .child(div().w(px(42.)).flex().justify_center().child(figures(self.closeness())))
                .child(
                    icon_button("floor-in", Icon::ZoomIn, "Larger")
                        .on_click(cx.listener(|this, _, _, cx| this.zoom(1.25, None, cx))),
                )
                .child(
                    icon_button("floor-fit", Icon::Fit, "Show all of it")
                        .disabled(self.fits)
                        .on_click(cx.listener(|this, _, _, cx| this.fit(cx))),
                ),
        )
    }
}
