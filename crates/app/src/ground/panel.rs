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
use nexmap_ground::{
    lay,
    order::{Edge, Way},
    placing::{self, Offer},
    plans, units,
    written::{self, Homes},
};
use nexmap_model::{Id, Rack, RoomOutline, Spot, SpotKind, SpotThing};
use nexmap_plan::text::plural;

use super::view::{Floors, FloorsEvent, offer_of};
use crate::{
    assets::icon,
    editor::fields::{self, Field, Pick, chooser},
    home::pieces::{icon_button, quiet},
    settings,
    shell::Side,
    ui::{eyebrow, figures},
};

pub(super) const WIDE: f32 = 292.;
/// So many of what a rack holds are named.
const HELD: usize = 12;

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

/// "4 rooms, 149 m²". Two figures side by side would be read as one.
fn drawn_rooms(count: usize, area: &str) -> String {
    format!("{}, {area}", plural(count, "room"))
}

fn button(id: &'static str, glyph: Icon, words: impl Into<SharedString>) -> Button {
    plain(id, glyph, words).outline()
}

fn plain(id: &'static str, glyph: Icon, words: impl Into<SharedString>) -> Button {
    Button::new(id).debug_selector(move || id.into()).small().w_full().icon(icon(glyph)).label(words)
}

fn title(text: impl Into<SharedString>, about: impl Into<SharedString>, cx: &App) -> Div {
    let (text, about) = (text.into(), about.into());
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
        .when(!about.is_empty(), |el| el.child(quiet(about, cx)))
}

/// "0.4 m inside", for a rack of 9 units, as not everybody knows what a U is.
pub(super) fn tall(height: i32, unit: LengthUnit) -> String {
    // What one of them is, in metres.
    const UNIT: f64 = 0.04445;
    format!("{} inside", units::show(f64::from(height) * UNIT, unit))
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
        self.follow_strength(window, cx);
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
        if self.picked.len() > 1 && !self.session.read(cx).selection().is_empty() {
            // What the diagram lets one change for several devices, under what is done here. For a
            // single one among racks these are its own details.
            return frame
                .child(self.about_several(cx).flex_none().border_b_1().border_color(cx.theme().border))
                .child(div().flex_1().min_h_0().child(self.inspector.clone()));
        }
        let rack = one.and_then(|s| Some((self.doc.racks.get(s.what.id.as_str())?.clone(), s)));
        let room = self.room.as_ref().and_then(|id| self.outline(id)).cloned();
        let body = match (rack, room) {
            (Some((rack, spot)), _) => self.about_rack(&rack, &spot, window, cx),
            (_, Some(room)) => self.about_room(&room, window, cx),
            _ if !self.picked.is_empty() => self.about_several(cx),
            _ if self.open_plan().is_some() => self.about_floor(window, cx),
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
    fn standing(&mut self, spot: &Spot, cx: &mut Context<Self>) -> Div {
        let room = self.doc.outline_at(&spot.floor_plan_id, spot.at()).map(|o| self.room_name(o));
        let room = room.or_else(|| written::undrawn(&self.doc, &Homes::new(&self.doc), &spot.what));
        let offer = offer_of(&self.doc, &spot.what).filter(|_| self.offers.is_empty());
        // What Racks and the lists say, where that is not the room it stands in.
        let written = offer.as_ref().and_then(|offer| match offer {
            Offer::Narrow { from, .. } | Offer::Change { from, .. } => Some(self.place_name(from)),
            Offer::Said { words, .. } => Some(words.clone()),
            Offer::Set(_) => Some("No room yet".into()),
            Offer::Nothing => None,
        });
        let offer = offer.is_some();
        let (what, rack) = (spot.what.clone(), spot.what.kind == SpotKind::Rack);
        let device = self.doc.devices.get(what.id.as_str()).filter(|_| !rack).cloned();
        // Something runs on it, or somebody works at it.
        let runs = device.as_ref().is_some_and(|device| {
            let on = |target: &nexmap_model::Target| target.id.as_ref() == Some(&device.id);
            self.doc.services.iter().any(|s| s.runs_on.iter().any(on))
                || self.doc.people.iter().any(|p| p.devices.contains(&device.id))
        });
        let joined = device.map(|device| self.joined_to(&device, cx));
        let back = self.led.as_ref().filter(|led| led.to == spot.id).map(|led| {
            button("floor-led-back", Icon::ArrowLeft, format!("Back to {}", led.name))
                .on_click(cx.listener(|this, _, _, cx| this.go_back(cx)))
        });
        section()
            .gap_2()
            .children(back)
            .child(div().flex().items_center().gap_1().child(eyebrow("On the plan", cx)))
            .child(fact("Stands in", room.unwrap_or_else(|| "No drawn room".into()), cx))
            .children(written.map(|room| fact("Written down for", room, cx)))
            .child(self.turning(spot, cx))
            .when(self.points(spot), |el| {
                el.child(quiet("The blue shape shows which way it looks, not what it sees.", cx))
            })
            .when(offer, |el| {
                el.child(button("spot-offer", Icon::Location, "Set its room to where it stands").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.ask_about(std::slice::from_ref(&what));
                        this.take_offer(cx);
                    }),
                ))
            })
            .children(joined)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .child(
                        if rack {
                            button("spot-show", Icon::Rack, "Open in Racks")
                        } else {
                            button("spot-show", Icon::Topology, "On the diagram")
                                .tooltip("Show it where it is drawn")
                        }
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| this.show_drawn(cx))),
                    )
                    .when(runs, |el| {
                        let words = format!("In {}", crate::running::name());
                        el.child(
                            button("spot-runs", Icon::Isometric, words)
                                .tooltip("Show what runs on it, and who works at it")
                                .flex_1()
                                .min_w(px(110.))
                                .on_click(cx.listener(|this, _, _, cx| this.show_running(cx))),
                        )
                    })
                    .child(
                        button("spot-off", Icon::Unpin, "Take off")
                            .tooltip("Take it off the plan. It stays in the project.")
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                    ),
            )
    }

    /// Whether a cone is drawn before it.
    pub(super) fn points(&self, spot: &Spot) -> bool {
        let device =
            self.doc.devices.get(spot.what.id.as_str()).filter(|_| spot.what.kind == SpotKind::Device);
        let front = device.zip(spot.turn).and_then(|(d, turn)| lay::front(d, turn, 1.));
        matches!(front, Some(lay::Front::Cone { .. }))
    }

    fn turning(&self, spot: &Spot, cx: &mut Context<Self>) -> Div {
        let rack = spot.what.kind == SpotKind::Rack;
        let device = self.doc.devices.get(spot.what.id.as_str()).filter(|_| !rack);
        // What hangs on a ceiling looks nowhere. Whoever turns it all the same is told how it is.
        let round = spot.turn.is_none() && device.is_some_and(|d| lay::front(d, 0., 1.).is_none());
        let label = if round { "No direction" } else { "Its front looks" };
        let now = match spot.turn.or(rack.then_some(0.)) {
            Some(turn) => faces(turn),
            None if round => "",
            None => "Not said",
        };
        div()
            .flex()
            .items_center()
            .gap_1()
            .text_sm()
            .child(div().flex_1().text_color(cx.theme().muted_foreground).child(label))
            .child(now)
            .child(
                icon_button("turn-left", Icon::RotateLeft, "Turn to the left (Shift T)")
                    .debug_selector(|| "turn-left".into())
                    .on_click(cx.listener(|this, _, _, cx| this.turn_picked(-45., cx))),
            )
            .child(
                icon_button("turn-right", Icon::Rotate, "Turn to the right (T)")
                    .debug_selector(|| "turn-right".into())
                    .on_click(cx.listener(|this, _, _, cx| this.turn_picked(45., cx))),
            )
    }

    fn about_rack(&mut self, rack: &Rack, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut gear: Vec<_> =
            self.doc.devices.iter().filter(|d| d.rack_id.as_ref() == Some(&rack.id)).collect();
        // From the top, as one stands before it.
        gear.sort_by(|a, b| b.ru.partial_cmp(&a.ru).unwrap_or(std::cmp::Ordering::Equal));
        let (count, rest) = (gear.len(), gear.len().saturating_sub(HELD));
        let mut names: Vec<String> = (gear.iter().take(HELD))
            .map(|d| placing::name(&self.doc, &SpotThing::device(d.id.clone())))
            .collect();
        if rest > 0 {
            names.push(format!("and {rest} more"));
        }
        section()
            .child(title(placing::name(&self.doc, &spot.what), "Rack", cx))
            .child(fields::field(&self.session, Field::RackName, std::slice::from_ref(&rack.id), window, cx))
            .child(fact(
                "Height",
                format!("{}U, {}", rack.ru_height, tall(rack.ru_height, Self::unit(cx))),
                cx,
            ))
            .child(fact("Holds", plural(count, "device"), cx))
            .when(count > 0, |el| {
                el.child(quiet(names.join(", "), cx).debug_selector(|| "rack-holds".into()))
            })
            .child({
                let id = rack.id.clone();
                button("rack-fill", Icon::Plus, "Put something in it")
                    .on_click(cx.listener(move |this, _, window, cx| this.begin_gear(id.clone(), window, cx)))
            })
            .child(div().h(px(1.)).bg(cx.theme().border))
            .child(self.standing(spot, cx).p_0())
    }

    fn about_several(&mut self, cx: &mut Context<Self>) -> Div {
        let racks = self.picked.iter().filter_map(|id| self.spot(id));
        let racks = racks.filter(|s| s.what.kind == SpotKind::Rack).count();
        let devices = self.picked.len() - racks;
        let kinds = [(devices, "device"), (racks, "rack")];
        let kinds: Vec<String> =
            kinds.into_iter().filter(|(n, _)| *n > 0).map(|(n, kind)| plural(n, kind)).collect();
        let line = |id: &'static str, glyph, name, line| {
            icon_button(id, glyph, name)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |this, _, _, cx| this.align_picked(line, cx)))
        };
        let few = self.picked.len() < 3;
        let space = |id: &'static str, glyph, name, way| {
            icon_button(id, glyph, name)
                .debug_selector(move || id.into())
                .disabled(few)
                .on_click(cx.listener(move |this, _, _, cx| this.space_out(way, cx)))
        };
        let order = div()
            .flex()
            .flex_wrap()
            .gap_0p5()
            .child(line("align-left", Icon::AlignLeft, "Align left", Edge::Left))
            .child(line("align-centre", Icon::AlignCentre, "Align centres", Edge::Centre))
            .child(line("align-right", Icon::AlignRight, "Align right", Edge::Right))
            .child(line("align-top", Icon::AlignTop, "Align tops", Edge::Top))
            .child(line("align-middle", Icon::AlignMiddle, "Align middles", Edge::Middle))
            .child(line("align-bottom", Icon::AlignBottom, "Align bottoms", Edge::Bottom))
            .child(space("space-across", Icon::DistributeHorizontal, "Space evenly across", Way::Across))
            .child(space("space-down", Icon::DistributeVertical, "Space evenly down", Way::Down));
        section()
            .child(title(format!("{} chosen", plural(self.picked.len(), "thing")), kinds.join(", "), cx))
            .child(order)
            .child(
                div()
                    .flex()
                    .gap_1p5()
                    .child(
                        button("several-left", Icon::RotateLeft, "Turn left")
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| this.turn_picked(-45., cx))),
                    )
                    .child(
                        button("several-right", Icon::Rotate, "Turn right")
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
        let own = sheet.as_ref().and_then(|s| s.rooms.iter().position(|r| r.outline.id == room.id));
        let here = own.map_or_else(String::new, |own| self.held(Some(own)));
        let place = room.location_id.clone().filter(|id| self.doc.locations.contains(id.as_str()));
        let waits = self.waiting_for(&room.id);
        let homes = Homes::new(&self.doc);
        let racks = place.as_ref().is_some_and(|id| {
            self.doc.racks.iter().any(|r| homes.belongs(&SpotThing::rack(r.id.clone()), id))
        });
        let lifelines = settings::with(cx, |s| s.services) || !self.doc.services.is_empty();
        let devices =
            lifelines && place.as_ref().is_some_and(|id| !placing::devices_in(&self.doc, id).is_empty());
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
            .child(fact("In this room", here, cx))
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
            .when(racks || devices, |el| {
                let to = |id: &'static str, glyph: Icon, words: String, side: Side| {
                    let room = place.clone();
                    button(id, glyph, words).flex_1().on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(room) = room.clone() {
                            cx.emit(FloorsEvent::ShowRoom(room, side));
                        }
                    }))
                };
                let lifelines = format!("In {}", crate::running::name());
                el.child(
                    div()
                        .flex()
                        .gap_1p5()
                        .when(racks, |el| {
                            el.child(to("room-racks", Icon::Rack, "Open in Racks".into(), Side::Racks))
                        })
                        .when(devices, |el| {
                            el.child(to("room-lifelines", Icon::Isometric, lifelines, Side::Services))
                        }),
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

    fn about_floor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(plan) = self.open_plan().cloned() else { return div() };
        let name = plans::name(&self.doc, &plan);
        let round = plan.location_id.as_ref().map(|id| plans::round(&self.doc, id)).unwrap_or_default();
        // Where it is not said yet, or not right, as with a room.
        let mut picks: Vec<Pick> = plans::floors_to_choose(&self.doc)
            .into_iter()
            .filter(|c| plan.location_id.as_ref() != Some(&c.id))
            .map(|c| Pick::new(c.id.to_string(), c.name))
            .collect();
        let known = plans::floor(&self.doc, &plan).is_some();
        picks.push(Pick::new("new", "A new floor"));
        if known {
            picks.push(Pick::new("", "No floor in particular"));
        }
        let words = if known { "This plan shows another floor" } else { "Say which floor it is" };
        let this = cx.entity().downgrade();
        let floor =
            chooser("floor-of", "Which floor this is", Some(words.into()), picks, move |key, _, cx| {
                let key = key.clone();
                let _ = this.update(cx, |this, cx| this.take_floor(&key, cx));
            });
        // Two plans of one floor belong together, and two floors of one name mostly do not.
        let twins = plans::twins(&self.doc, &plan);
        let twin = twins.first().map(|twin| {
            if twin.location_id == plan.location_id && known {
                "This floor has another plan as well."
            } else {
                "Another floor has the same name. Give one of them another, and lists and exports are clearer."
            }
        });
        // The sheet is larger than the building, so this is what somebody lays a carpet by.
        let rooms: Vec<f64> = (self.doc.room_outlines.iter())
            .filter(|o| o.floor_plan_id == plan.id)
            .map(RoomOutline::area)
            .collect();
        let rooms = match plan.metres_per_unit.filter(|m| *m > 0. && !rooms.is_empty()) {
            Some(m) => {
                let all = units::show_area(rooms.iter().sum::<f64>() * m * m, Self::unit(cx));
                drawn_rooms(rooms.len(), &all)
            }
            None => rooms.len().to_string(),
        };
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
        let called = plan.location_id.clone().filter(|id| self.doc.locations.contains(id.as_str()));
        let called = called
            .map(|id| fields::field(&self.session, Field::PlaceName, std::slice::from_ref(&id), window, cx));
        section()
            .child(title(name, round, cx))
            .children(called)
            .children(twin.map(|words| quiet(words, cx).debug_selector(|| "floor-twin".into())))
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
                el.child(fact("Area of the sheet", units::show_area(wide * deep, Self::unit(cx)), cx))
            })
            .child(fact("Drawn rooms", rooms, cx))
            .child(fact("On this floor", self.held(None), cx))
            .child(self.about_scale(cx))
            .child(div().h(px(1.)).bg(cx.theme().border))
            .child(self.about_picture(cx))
            .child(div().h(px(1.)).bg(cx.theme().border))
            .child(floor)
            .child(
                button("floor-remove", Icon::Trash, "Delete this plan")
                    .tooltip("What stands on it loses its place there, and stays in the project")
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

#[cfg(test)]
mod tests {
    use super::drawn_rooms;

    #[test]
    fn the_count_of_rooms_and_their_area_are_no_one_figure() {
        assert_eq!(drawn_rooms(4, "149 m²"), "4 rooms, 149 m²");
        assert_eq!(drawn_rooms(1, "12 m²"), "1 room, 12 m²");
    }
}
