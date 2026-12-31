//! The gear library, with whatever waits for a rack on top.

use std::{collections::HashSet, rc::Rc};

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, input::Input, scroll::ScrollableElement as _},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::topology::display_name;
use nexmap_model::{DeviceType, Document, Id};
use nexmap_rack::{
    Side,
    catalogue::{GEAR, Gear, Group},
    faceplate::{Detail, face},
    placement::{Slot, unplaced},
};

use super::{
    bits::{key, row, tool},
    floor::Plan,
    paint,
    view::{Gesture, RackDesigner, What},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::MONO,
    transfer::save,
    ui::eyebrow,
};

thread_local! {
    /// One picture of each kind of gear. They never change.
    static PICTURES: std::cell::RefCell<std::collections::HashMap<&'static str, Rc<Plan>>> = Default::default();
}

fn picture(gear: &'static Gear) -> Rc<Plan> {
    PICTURES.with_borrow_mut(|known| {
        known
            .entry(gear.key)
            .or_insert_with(|| {
                Rc::new(Plan::from(face(
                    &gear.device(gear.base_name(), Id::from("")),
                    Side::Front,
                    Detail::Full,
                )))
            })
            .clone()
    })
}

/// Words that find a kind of gear, in small letters.
pub fn words(gear: &Gear) -> String {
    let look = gear.look.and_then(|key| gear.device_type.look(key)).map_or("", |look| look.label);
    // What most people call one, flat in the rack or upright on its rail.
    let is_strip = *gear.device_type == DeviceType::Ups && gear.label.contains("PDU");
    let also = match (is_strip, gear.rail) {
        (true, true) => "upright power strip",
        (true, false) => "power strip",
        _ => "",
    };
    format!("{} {} {} {look} {also}", gear.label, gear.group.label(), gear.device_type.label()).to_lowercase()
}

fn matches(gear: &Gear, wanted: &str) -> bool {
    let text = words(gear);
    wanted.split_whitespace().all(|word| text.contains(word))
}

/// What a design loses with these devices: "CORE-1 and its 6 links".
pub(super) fn with_its_links(document: &Document, gone: &HashSet<Id>) -> String {
    let devices: Vec<_> = gone.iter().filter_map(|id| document.devices.get(id.as_str())).collect();
    let (what, its) = match devices.as_slice() {
        [one] => (display_name(one).to_owned(), "its"),
        many => (save::count(many.len(), "device", "devices"), "their"),
    };
    let links = document.links.iter().filter(|l| gone.contains(&l.source_id) || gone.contains(&l.target_id));
    let cables = (document.rack_cables.iter())
        .filter(|c| gone.contains(&c.a_end.device_id) || gone.contains(&c.b_end.device_id));
    let lost: Vec<String> = [(links.count(), "link", "links"), (cables.count(), "cable", "cables")]
        .into_iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, one, many)| save::count(n, one, many))
        .collect();
    if lost.is_empty() { what } else { format!("{what} and {its} {}", lost.join(" and ")) }
}

impl RackDesigner {
    /// Deletes a device from the list of those without a place. One that is on the diagram is
    /// asked about first, as it goes from there too.
    fn delete_waiting(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.disarm(cx);
        let document = self.document();
        let Some(device) = document.devices.get(id.as_str()) else { return };
        let (name, drawn) = (display_name(device).to_owned(), !device.is_parked());
        let gone = HashSet::from([id]);
        let what = with_its_links(document, &gone);
        let runs = document.goes_with(&gone, &HashSet::new()).words(document);
        let drawn = drawn.then(|| match what == name {
            true => "It is on the diagram too, and goes from there.".to_owned(),
            false => format!("It is on the diagram too. {what} go from there."),
        });
        let words: Vec<String> = drawn
            .map(|words| format!("{words} If it is only not for a rack, leave it in this list."))
            .into_iter()
            .chain(runs)
            .collect();
        let go = move |this: &mut Self, cx: &mut Context<Self>| {
            if this.edit("Delete", cx, |d: &mut Document| d.remove_devices(&gone)) {
                audio::play(Sound::Delete, cx);
                this.say_done(format!("Deleted {what}."), cx);
            }
        };
        if words.is_empty() {
            return go(self, cx);
        }
        crate::running::plan::confirm(format!("Delete {name}?"), words.join(" "), "Delete", go, window, cx);
    }

    pub(super) fn render_library(&mut self, cx: &mut Context<Self>) -> Div {
        let wanted = self.search.read(cx).value().trim().to_lowercase();
        let waiting: Vec<(Id, String, String)> = unplaced(self.document())
            .into_iter()
            .filter(|d| wanted.is_empty() || d.name.to_lowercase().contains(&wanted))
            .take(200)
            .map(|d| {
                let slot = Slot::of(d);
                (
                    d.id.clone(),
                    d.name.clone(),
                    format!("{} · {}U", nexmap_rack::gear::kind_label(d), slot.span),
                )
            })
            .collect();
        let gear: Vec<&'static Gear> =
            GEAR.iter().filter(|g| wanted.is_empty() || matches(g, &wanted)).collect();
        let nothing = gear.is_empty() && waiting.is_empty();
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);

        let mut list = div().flex().flex_col().pb_4().px_2();
        if !waiting.is_empty() {
            let block = div().relative().flex().flex_col().child(crate::tour::mark("rack-unplaced"));
            let block = block.child(heading(format!("Unplaced gear · {}", waiting.len()), cx));
            list = list.child(block.children(waiting.into_iter().map(|(id, name, about)| {
                let what = What::Device(id.clone());
                let on = self.placing.as_ref().is_some_and(|p| p.what == what);
                let gone = id.clone();
                self.library_row(key("rack-waiting", element_name(&id)), what, name.clone(), on, cx)
                    .child(
                        div().flex_1().min_w_0().child(div().truncate().text_sm().child(name.clone())).child(
                            div().text_size(px(10.5)).font_family(MONO).text_color(muted).child(about),
                        ),
                    )
                    .child(
                        tool(
                            key("rack-waiting-delete", element_name(&id)),
                            Icon::Trash,
                            format!("Delete {name}"),
                            false,
                        )
                        .xsmall()
                        .debug_selector({
                            let id = id.clone();
                            move || format!("rack-waiting-delete-{id}")
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.delete_waiting(gone.clone(), window, cx);
                        })),
                    )
                    .into_any_element()
            })));
        }
        for group in Group::ALL {
            let here: Vec<&'static Gear> = gear.iter().copied().filter(|g| g.group == group).collect();
            if here.is_empty() {
                continue;
            }
            // What was searched for is always shown.
            let folded = wanted.is_empty() && self.folded.contains(&group);
            let ring = cx.theme().ring;
            list = list.child(
                heading(group.label(), cx)
                    .id(key("rack-group", group.label()))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(group.label())
                    .aria_expanded(!folded)
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_1()
                    .border_color(transparent_black())
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .focus_visible(move |el| el.border_color(ring))
                    .child(
                        div()
                            .ml_auto()
                            .pr_1()
                            .text_size(px(10.5))
                            .text_color(muted)
                            .when(folded, |el| el.child(here.len().to_string())),
                    )
                    .child(
                        icon(if folded { Icon::ChevronRight } else { Icon::ChevronDown })
                            .xsmall()
                            .text_color(muted),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match this.folded.iter().position(|g| *g == group) {
                            Some(i) => drop(this.folded.remove(i)),
                            None => this.folded.push(group),
                        }
                        cx.notify();
                    })),
            );
            for gear in here.into_iter().filter(|_| !folded) {
                let on = self.placing.as_ref().is_some_and(|p| p.what == What::Gear(gear));
                let plan = picture(gear);
                let tall = if gear.rail { 34. } else { (15. * gear.span as f32).min(46.) };
                let about = gear.summary();
                let (first, _) = about.split_once(" · ").unwrap_or((&about, ""));
                let first = first.to_owned();
                list = list.child(
                    self.library_row(key("rack-gear", gear.key), What::Gear(gear), gear.label.into(), on, cx)
                        .items_center()
                        .child(
                            div().w(px(74.)).flex_none().child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, (), window, cx| paint::portrait(&plan, bounds, window, cx),
                                )
                                .w_full()
                                .h(px(tall)),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(gear.label))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.5))
                                        .font_family(MONO)
                                        .text_color(muted)
                                        .child(if gear.ports > 0 {
                                            format!("{first} · {}p", gear.ports)
                                        } else {
                                            first
                                        }),
                                ),
                        )
                        .tooltip(move |window, cx| {
                            component::tooltip::Tooltip::new(about.clone()).build(window, cx)
                        }),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        Input::new(&self.search)
                            .small()
                            .aria_label("Search gear")
                            .cleanable(true)
                            .prefix(div().text_color(muted).child(icon(Icon::Search).xsmall())),
                    )
                    .child(
                        component::button::Button::new("rack-parts-list")
                            .small()
                            .icon(icon(Icon::Paste))
                            .label("Paste a parts list")
                            .on_click(cx.listener(|this, _, window, cx| this.open_parts_list(window, cx))),
                    ),
            )
            .child(div().flex_1().min_h_0().child(
                div().id("rack-library-list").size_full().overflow_y_scrollbar().child(list).when(
                    nothing,
                    |el| {
                        el.child(
                            div()
                                .p_4()
                                .text_sm()
                                .text_color(muted)
                                .child("No gear matches. Try a kind, such as switch or patch."),
                        )
                    },
                ),
            ))
    }

    fn library_row(
        &self,
        id: impl Into<ElementId>,
        what: What,
        label: String,
        on: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (pressed, chosen) = (what.clone(), what);
        let id = id.into();
        let selector = id.to_string();
        row(id, format!("{label}. Press to place it in a rack."), on, cx)
            .relative()
            .child(crate::tour::mark(selector))
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.placing.as_ref().is_some_and(|p| p.what == pressed) {
                        this.disarm(cx);
                        return;
                    }
                    this.pointer = event.position;
                    this.carried.clear();
                    this.arm(pressed.clone(), 0, cx);
                    this.gesture = Gesture::Library { from: event.position };
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // The pointer has done its part on the way down.
                if matches!(event, ClickEvent::Keyboard(_)) {
                    this.carried.clear();
                    this.arm(chosen.clone(), 0, cx);
                    this.move_aim(0, 0, cx);
                    this.focus.focus(window, cx);
                }
            }))
    }
}

fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div().px_2().pt_4().pb_1p5().child(eyebrow(text, cx))
}

pub(super) fn element_name(id: &Id) -> SharedString {
    id.as_str().to_owned().into()
}

#[cfg(test)]
mod tests {
    use super::{GEAR, matches};

    #[test]
    fn a_strip_is_found_by_that_name_upright_or_flat() {
        let found = |wanted: &str| -> Vec<&str> {
            GEAR.iter().filter(|g| matches(g, wanted)).map(|g| g.label).collect()
        };
        for wanted in ["strip", "power strip", "pdu"] {
            let all = found(wanted);
            assert!(all.contains(&"PDU (0U rail)") && all.contains(&"PDU, full height (0U)"), "{all:?}");
            assert!(all.iter().any(|label| !label.contains("0U")), "{all:?}");
        }
        let upright = found("upright strip");
        assert!(!upright.is_empty() && upright.iter().all(|label| label.contains("0U")), "{upright:?}");
    }
}
