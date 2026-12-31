//! The left side: the floors, and what is on none of them yet.

use std::ops::Range;

use gpui_kit::{
    component::{
        self, ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState, SelectAll},
        menu::DropdownMenu as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::{placing, plans};
use nexmap_model::Id;
use nexmap_plan::text::plural;

use super::{
    self as act,
    stage::{Carried, CarriedFloor, Ghost},
    view::{Floors, Line},
};
use crate::{
    assets::icon,
    home::pieces::{dot, icon_button, quiet, scrolls, tip},
    motion,
    theme::Signal,
    tour::{mark, marked},
    ui::{Held, Tone, eyebrow},
};

/// A floor that is getting another name, and the field for it.
pub(super) struct FloorNaming {
    id: Id,
    input: Entity<InputState>,
    shown: Held,
    _heard: Subscription,
}

pub(super) const WIDE: f32 = 236.;
pub(super) const ROW: f32 = 42.;

impl Floors {
    /// Lets one write another name for a floor where its name is.
    pub fn rename_floor(&mut self, id: Option<Id>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = id.or_else(|| self.plan.clone()) else { return };
        let Some(plan) = self.doc.floor_plans.get(id.as_str()) else { return };
        let name = plans::floor(&self.doc, plan).map(|l| l.name.trim().to_owned()).unwrap_or_default();
        let width = f32::from(window.viewport_size().width);
        if !self.sides(width).0 {
            self.library_open = Some(true);
            if width < super::screen::ROOMY {
                self.panel_open = Some(false);
            }
        }
        let input =
            cx.new(|cx| InputState::new(window, cx).default_value(name).placeholder("Name of the floor"));
        let heard = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                this.focus.focus(window, cx);
                this.take_floor_name(cx);
            }
            InputEvent::Blur => this.take_floor_name(cx),
            _ => {}
        });
        let shown = Held::in_field(&input, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
        motion::next_frame(window, |window, cx| window.dispatch_action(Box::new(SelectAll), cx));
        self.floor_naming = Some(FloorNaming { id, input, shown, _heard: heard });
        cx.notify();
    }

    fn take_floor_name(&mut self, cx: &mut Context<Self>) {
        let Some(FloorNaming { id, input, shown, .. }) = self.floor_naming.take() else { return };
        cx.notify();
        let Some(name) = shown.typed(&input, cx).map(|name| name.trim().to_owned()) else { return };
        let was = self.doc.floor_plans.get(id.as_str()).map(|p| plans::name(&self.doc, p));
        if !name.is_empty() && was.is_some_and(|was| was != name) {
            self.change("Rename the floor", cx, |doc| plans::rename(doc, &id, &name));
        }
    }

    pub(super) fn shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let count = self.to_place();
        let floors = self.floor_rows(window, cx);
        let (focus, last) = (self.focus.clone(), self.last_name());
        let lines = self.lines.len();
        let finding = self.is_finding(cx);
        let anything =
            !self.waiting.is_empty() || !self.doc.spots.is_empty() || !self.doc.locations.is_empty();
        let list = uniform_list(
            "waiting",
            lines,
            cx.processor(|this, range: Range<usize>, window, cx| {
                range.filter_map(|i| this.waiting_line(i, window, cx)).collect::<Vec<_>>()
            }),
        );
        let has_floor = self.open_plan().is_some();
        let words = match (self.waiting.len(), lines) {
            (_, 0) if finding => Some("Nothing is called that, on any floor or in the list."),
            (_, 1..) if finding => None,
            (0, _) if self.doc.spots.is_empty() && !has_floor => Some(
                "There are no devices or racks in this project yet. Once there is a floor, you can add them right on it.",
            ),
            (0, _) if self.doc.spots.is_empty() => Some(
                "There are no devices or racks in this project yet. Add the first one here, or double-click on the plan where it stands.",
            ),
            (0, _) => Some("Everything is placed."),
            _ => None,
        };
        let first = self.waiting.is_empty() && self.doc.spots.is_empty();
        let add = (has_floor && !finding).then(|| self.add_button(first, cx));
        // Under its words where there is nothing else, and else always in sight under the list.
        let import = (!finding).then(|| self.import_button()).flatten();
        let add = (add.is_some() || import.is_some())
            .then(|| div().flex().flex_col().gap_1().children(add).children(import));
        let (add_first, add) = if first { (add, None) } else { (None, add) };
        div()
            .w(px(WIDE))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(border)
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .pl_3()
                    .pr_1p5()
                    .pt_2()
                    .pb_1()
                    .child(eyebrow("Floors", cx))
                    .child(div().flex_1())
                    .child(marked(
                        "tour-add",
                        icon_button("floor-add", Icon::Plus, "Add a floor")
                            .debug_selector(|| "floor-add".into())
                            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                                let last = last.clone();
                                let menu = menu.action_context(focus.clone()).min_w(px(230.)).menu_with_icon(
                                    "Add a floor plan",
                                    icon(Icon::Image),
                                    Box::new(act::AddPlan),
                                );
                                let menu = match last {
                                    Some(name) => menu.menu_with_icon(
                                        format!("Another page of {name}"),
                                        icon(Icon::Docs),
                                        Box::new(act::AddPage),
                                    ),
                                    None => menu,
                                };
                                menu.menu_with_icon(
                                    "Add an empty floor",
                                    icon(Icon::Plus),
                                    Box::new(act::AddFloor),
                                )
                            }),
                    )),
            )
            .child(
                div()
                    .id("floor-list")
                    .role(Role::List)
                    .aria_label("Floors")
                    .flex_none()
                    .max_h(relative(0.42))
                    .overflow_y_scroll()
                    .px_2()
                    .pb_2()
                    .children(floors)
                    .when(!has_floor, |el| el.child(quiet("None yet", cx).px_1())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap_1p5()
                    .border_t_1()
                    .border_color(border)
                    .px_2()
                    .pt_2p5()
                    .pb_2()
                    .when(anything, |el| {
                        el.child(
                            div().relative().child(mark("tour-find")).child(
                                Input::new(&self.find)
                                    .small()
                                    .cleanable(true)
                                    .aria_label("Search all floors")
                                    .prefix(icon(Icon::Search).small().text_color(muted)),
                            ),
                        )
                    })
                    .map(|el| {
                        // What is found has its own headings.
                        let answers = self.counted();
                        match (finding, answers) {
                            (true, Some(answers)) => el.child(
                                component::live_region::LiveRegion::new("found-count", answers)
                                    .px_1()
                                    .text_xs()
                                    .text_color(muted),
                            ),
                            (true, None) => el,
                            _ => el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .px_1()
                                    .pt_1()
                                    .child(eyebrow("Not placed yet", cx))
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .debug_selector(move || format!("waiting-count-{count}"))
                                            .text_size(px(10.5))
                                            .text_color(muted)
                                            .child(count.to_string()),
                                    ),
                            ),
                        }
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .pl_1p5()
                    .child(mark("tour-waiting"))
                    .when(lines > 0, |el| el.child(scrolls(list, &self.list_scroll)))
                    .children(words.map(|words| quiet(words, cx).px_2()))
                    .children(add_first.map(|add| div().pt_3().px_2().child(add))),
            )
            .children(add.map(|add| div().flex_none().px_2().py_1p5().child(add)))
            .when(lines > 0 && has_floor, |el| {
                let words = if finding {
                    "Enter goes there. The arrow keys choose another."
                } else {
                    "Drag one onto the plan, or choose it and click there."
                };
                el.child(quiet(words, cx).flex_none().border_t_1().border_color(border).px_3().py_2())
            })
    }

    fn floor_rows(&self, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let (hover, ring, muted, spark) =
            (theme.accent, theme.ring, theme.muted_foreground, Signal::of(cx).spark);
        let mut out: Vec<AnyElement> = Vec::new();
        let mut under: Option<Option<Id>> = None;
        let all = plans::in_order(&self.doc);
        let buildings = all.iter().map(|p| plans::building(&self.doc, p).map(|l| &l.id)).collect::<Vec<_>>();
        let several = buildings.iter().any(|b| *b != buildings[0]);
        for plan in &all {
            let building = plans::building(&self.doc, plan);
            let own = building.map(|l| l.id.clone());
            // The name of the building stands over its floors, where there is more than one.
            if several && under.as_ref() != Some(&own) {
                let name = building.map_or_else(|| "Elsewhere".into(), |l| l.name.clone());
                out.push(
                    div().px_1().pt_1p5().pb_0p5().text_xs().text_color(muted).child(name).into_any_element(),
                );
                under = Some(own);
            }
            let (id, open) = (plan.id.clone(), self.plan.as_ref() == Some(&plan.id));
            if let Some(naming) = self.floor_naming.as_ref().filter(|n| n.id == id) {
                out.push(
                    div()
                        .debug_selector(|| "floor-name".into())
                        .py_0p5()
                        .child(Input::new(&naming.input).small().aria_label("Name of the floor"))
                        .into_any_element(),
                );
                continue;
            }
            let name = if several {
                plans::beside_others(&self.doc, plan)
            } else {
                plans::told_apart(&self.doc, plan)
            };
            let name = SharedString::from(name);
            let unsure = plans::is_unsure(plan);
            let things =
                self.doc.spots.iter().filter(|s| s.floor_plan_id == id && self.doc.is_standing(s)).count();
            let (to, dropped, selector) = (id.clone(), id.clone(), id.to_string());
            let [named, up, down, asked] = [(); 4].map(|()| id.clone());
            out.push(
                div()
                    .id(SharedString::from(format!("floor-{id}")))
                    .debug_selector(move || format!("floor-{selector}"))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{name}, {}{}",
                        plural(things, "thing"),
                        if unsure { ", its drawing is not lined up yet" } else { "" }
                    ))
                    .aria_selected(open)
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px_2()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .text_sm()
                    .when(open, |el| el.bg(hover).font_weight(FontWeight::MEDIUM))
                    .hover(move |el| el.bg(hover))
                    .focus_visible(move |el| el.border_color(ring))
                    .child(icon(Icon::Layers).size(px(14.)).text_color(if open { spark } else { muted }))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .when(unsure, |el| {
                        el.child(
                            div()
                                .id("floor-unsure")
                                .debug_selector(|| "floor-unsure".into())
                                .flex_none()
                                .tooltip(tip("Its drawing is not lined up yet"))
                                .child(dot(Tone::Warning.colour(cx), 7.)),
                        )
                    })
                    .child(div().text_size(px(10.5)).text_color(muted).child(things.to_string()))
                    .on_drag(CarriedFloor(id, name), |carried, grabbed, _, cx| {
                        let name = carried.1.clone();
                        cx.new(|_| Ghost(name, grabbed))
                    })
                    .drag_over::<CarriedFloor>(move |style, _, _, _| style.border_color(spark))
                    .on_drop(cx.listener(move |this, carried: &CarriedFloor, _, cx| {
                        this.drop_floor(&carried.0, &dropped, cx);
                    }))
                    // While the keyboard is on one of them, these are for that one.
                    .on_action(cx.listener(move |this, _: &act::SayRoom, window, cx| {
                        this.rename_floor(Some(named.clone()), window, cx);
                    }))
                    .on_action(cx.listener(move |this, _: &act::FloorUp, _, cx| {
                        this.shift_floor(Some(&up), true, cx);
                    }))
                    .on_action(cx.listener(move |this, _: &act::FloorDown, _, cx| {
                        this.shift_floor(Some(&down), false, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            this.open_floor_menu(&asked, event.position, window, cx);
                        }),
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        // The keys are for the drawing again, unless somebody came here with them.
                        if !matches!(event, ClickEvent::Keyboard(_)) {
                            this.focus.focus(window, cx);
                        }
                        this.show_floor(&to, cx);
                        if event.click_count() > 1 && !matches!(event, ClickEvent::Keyboard(_)) {
                            this.rename_floor(Some(to.clone()), window, cx);
                        }
                    }))
                    .into_any_element(),
            );
        }
        out
    }

    /// A floor that is let go on another takes its place, and that one gives way.
    fn drop_floor(&mut self, moved: &Id, on: &Id, cx: &mut Context<Self>) {
        let order: Vec<Id> = plans::in_order(&self.doc).into_iter().map(|p| p.id.clone()).collect();
        let at = |id: &Id| order.iter().position(|o| o == id);
        let (Some(from), Some(to)) = (at(moved), at(on)) else { return };
        // Down the list it goes behind that one.
        let before = if from < to { order.get(to + 1).cloned() } else { Some(on.clone()) };
        if from != to {
            self.move_floor(moved, before.as_ref(), cx);
        }
    }

    fn waiting_line(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        match *self.lines.get(i)? {
            Line::Thing(at) => self.waiting_row(at, window, cx),
            Line::Found(at) => self.found_row(i, at, window, cx),
            Line::Nowhere => Some(self.heading("waiting-nowhere", placing::NOWHERE.into(), cx)),
            Line::OnFloors(n) => Some(self.heading("found-placed", format!("On a floor ({n})"), cx)),
            Line::NotPlaced(n) => Some(self.heading("found-waiting", format!("Not placed yet ({n})"), cx)),
        }
    }

    fn heading(&self, id: &'static str, words: String, cx: &App) -> AnyElement {
        div()
            .debug_selector(move || id.into())
            .h(px(ROW))
            .flex()
            .flex_col()
            .justify_end()
            .px_1p5()
            .pb_1p5()
            .child(eyebrow(words, cx))
            .into_any_element()
    }

    fn waiting_row(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let waiting = self.waiting.get(at)?.clone();
        let held = self.hand.as_ref().is_some_and(|h| h.what.is(&waiting.what));
        let picture = self.picture_of(&waiting.what, window, cx);
        let chosen = self.is_finding(cx) && self.lines.get(self.found_at) == Some(&Line::Thing(at));
        let theme = cx.theme();
        let (hover, ring, muted, spark) =
            (theme.accent, theme.ring, theme.muted_foreground, Signal::of(cx).spark);
        let about = if waiting.nowhere && waiting.path.is_empty() {
            waiting.kind.clone()
        } else {
            format!("{} · {}", waiting.kind, waiting.reason)
        };
        let (what, name) = (waiting.what.clone(), SharedString::from(waiting.name.clone()));
        let selector = waiting.what.id.to_string();
        Some(
            div()
                .id(SharedString::from(format!("waiting-{selector}")))
                .relative()
                .child(crate::tour::mark(format!("waiting-{selector}")))
                .role(Role::ListItem)
                .aria_label(format!("{name}. {about}. Not placed yet"))
                .aria_selected(held)
                .tab_index(0)
                .h(px(ROW))
                .w(px(WIDE - 15.))
                .flex()
                .items_center()
                .gap_2()
                .px_1p5()
                .rounded(px(4.))
                .border_1()
                .border_color(match () {
                    () if held => spark,
                    () if chosen => spark.opacity(0.6),
                    () => transparent_black(),
                })
                .when(held || chosen, |el| el.bg(spark.opacity(0.1)))
                .cursor_grab()
                .hover(move |el| el.bg(hover))
                .focus_visible(move |el| el.border_color(ring))
                .tooltip(tip(if waiting.path.is_empty() {
                    about.clone()
                } else {
                    format!("{} · {}", waiting.kind, waiting.path)
                }))
                .child(picture)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().line_height(px(17.)).truncate().child(name.clone()))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .line_height(px(14.))
                                .text_color(muted)
                                .truncate()
                                .child(about),
                        ),
                )
                .on_drag(Carried(what.clone(), name), |carried, grabbed, _, cx| {
                    let name = carried.1.clone();
                    cx.new(|_| Ghost(name, grabbed))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    let held = this.hand.as_ref().is_some_and(|h| h.what.is(&what));
                    if held {
                        this.hand = None;
                        return cx.notify();
                    }
                    this.take_up(what.clone(), window, cx);
                }))
                .into_any_element(),
        )
    }
}
