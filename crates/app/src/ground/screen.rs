//! The parts of the screen round the drawing, and how they are put together.

use gpui_kit::{
    component::{
        self, ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenu},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::{
    order::{Edge, Way},
    plans, units,
};
use nexmap_model::{Id, LocationKind, SpotKind};
use nexmap_plan::text::plural;

use super::{
    self as act,
    adding::Goal,
    view::{Floors, FloorsEvent, Then, Tool},
};
use crate::{
    assets::icon,
    editor::fields::{Pick, chooser},
    home::pieces::{dot, icon_button, quiet, tip},
    keys, overlay,
    running::plan::afloat,
    tour::marked,
    transfer::{SafeCopy, SetPassword},
    ui::Tone,
};

/// Below this a window has room for one side panel at a time.
pub(super) const ROOMY: f32 = 1080.;

impl Floors {
    /// Whether the list and the details are shown in a window so wide.
    pub(super) fn sides(&self, width: f32) -> (bool, bool) {
        let roomy = width >= ROOMY;
        let list = self.library_open.unwrap_or(true);
        // Before there is a floor nothing can be known about one.
        let panel = self.panel_open.unwrap_or(roomy) && self.open_plan().is_some();
        if roomy { (list, panel) } else { (list && !(panel && self.panel_open == Some(true)), panel) }
    }

    fn header(&self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let title = crate::editor::project_name(&self.session, window, cx);
        let scale = crate::settings::with(cx, |s| s.text.scale());
        let (roomy, tight) = (width >= 1240., width / scale < 900.);
        let border = cx.theme().border;
        let line = || div().w(px(1.)).h(px(20.)).mx_1().flex_none().bg(border);
        let (list, panel) = self.sides(width);
        let session = self.session.read(cx);
        let undo = session.editor().undo_label().is_some() || !self.draft.is_empty();
        let redo = session.editor().redo_label().is_some();
        let letters = session.document().project.name.chars().count() as f32;
        let name = (letters * 7.6 + 20.).clamp(76., if tight { 130. } else { 240. });
        let (tone, saved) = self.save_state(cx);
        let floors: Vec<Pick> = plans::in_order(&self.doc)
            .into_iter()
            .map(|p| Pick::new(p.id.to_string(), plans::in_full(&self.doc, p)))
            .collect();
        let this = cx.entity().downgrade();
        let open = self.plan.as_ref().map(|id| SharedString::from(id.to_string()));
        let focus = self.focus.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .map(|el| if tight { el.gap_1().px_2() } else { el.gap_2().px_3() })
            .h(px(48.))
            .border_b_1()
            .border_color(border)
            .child(
                icon_button("floors-back", Icon::ArrowLeft, "Back to home")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FloorsEvent::GoHome))),
            )
            .child(
                div()
                    .w(px(name))
                    .min_w(px(if tight { 36. } else { 60. }))
                    .flex_shrink(1.)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("floors-saved")
                    .w(px(8.))
                    .flex_none()
                    .tooltip(tip(saved))
                    .when(tone != Tone::Good, |el| el.child(dot(tone.colour(cx), 6.))),
            )
            .when(open.is_some(), |el| {
                el.child(line()).child(
                    div()
                        .debug_selector(|| "floors-open".into())
                        .w(px(if tight { 170. } else { 230. }))
                        .flex_shrink(1.)
                        .min_w(px(96.))
                        .child(chooser("floors-open", "Floor", open, floors, move |id, _, cx| {
                            let id = id.as_ref().into();
                            let _ = this.update(cx, |this, cx| this.show_floor(&id, cx));
                        })),
                )
            })
            .child(div().flex_1())
            .child(
                icon_button("floors-undo", Icon::Undo, "Undo")
                    .disabled(!undo)
                    .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
            )
            .child(
                icon_button("floors-redo", Icon::Redo, "Redo")
                    .disabled(!redo)
                    .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
            )
            .child(
                icon_button("floors-more", Icon::More, "More")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        more(menu.action_context(focus.clone()))
                    }),
            )
            .when(!tight && self.open_plan().is_some(), |el| {
                el.child(
                    icon_button("floors-present", Icon::Fullscreen, "Present the floors (F5)")
                        .debug_selector(|| "floors-present".into())
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(keys::Present), cx)),
                )
            })
            .child(marked(
                "tour-export",
                Button::new("floors-export")
                    .outline()
                    .small()
                    .icon(icon(Icon::Export))
                    .accessibility_label("Export")
                    .when(roomy, |b| b.label("Export"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FloorsEvent::Export))),
            ))
            .child(
                Button::new("floors-save")
                    .primary()
                    .small()
                    .label("Save")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FloorsEvent::Save))),
            )
            .child(line())
            .child(
                icon_button("floors-left", Icon::SidebarLeft, "Floors, and what is not placed")
                    .debug_selector(|| "floors-left".into())
                    .toggled(list)
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle_list(window, cx))),
            )
            .child(
                icon_button("floors-right", Icon::SidebarRight, "Details")
                    .debug_selector(|| "floors-right".into())
                    .toggled(panel)
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle_panel(window, cx))),
            )
    }

    fn toggle_list(&mut self, window: &Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        let (list, _) = self.sides(width);
        self.library_open = Some(!list);
        if !list && width < ROOMY {
            self.panel_open = Some(false);
        }
        cx.notify();
    }

    /// Puts the keyboard in the name of the chosen device, among its details.
    fn toggle_panel(&mut self, window: &Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        let (_, panel) = self.sides(width);
        self.panel_open = Some(!panel);
        cx.notify();
    }

    fn save_state(&self, cx: &App) -> (Tone, SharedString) {
        let unsaved = self.session.read(cx).has_unsaved_changes();
        self.save_note.clone().unwrap_or(if unsaved {
            (Tone::Warning, "Not saved yet".into())
        } else {
            (Tone::Good, "Saved".into())
        })
    }

    pub(super) fn tools(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let scaled = self.has_scale();
        let words = self.size.0 >= 420. || f32::from(window.viewport_size().width) >= ROOMY;
        let tool = |id: &'static str,
                    glyph: Icon,
                    name: &'static str,
                    tip: &'static str,
                    tool: Tool,
                    cx: &mut Context<Self>| {
            let on = self.tool == tool;
            Button::new(id)
                .debug_selector(move || id.into())
                .ghost()
                .small()
                .icon(icon(glyph))
                .tooltip(tip)
                .accessibility_label(name)
                .toggled(on)
                .when(on, |b| b.primary())
                .when(words, |b| b.label(name))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.use_tool(tool, cx);
                }))
        };
        let strip = afloat(cx)
            .id("floor-tools")
            .role(Role::Toolbar)
            .aria_label("Tools")
            .flex()
            .items_center()
            .gap_0p5()
            .p(px(4.))
            .debug_selector(|| "floor-tools".into())
            .child(tool(
                "floor-select",
                Icon::Select,
                "Select",
                "Choose and move things (V)",
                Tool::Select,
                cx,
            ))
            .child(marked(
                "tour-room-tool",
                tool("floor-room", Icon::Shape, "Room", "Draw a room (R)", Tool::Room, cx),
            ))
            .child(
                tool(
                    "floor-measure",
                    Icon::Measure,
                    "Measure",
                    if scaled {
                        "Measure between two points (M)"
                    } else {
                        "Without a scale nothing has a length"
                    },
                    Tool::Measure,
                    cx,
                )
                .disabled(!scaled),
            );
        div().absolute().top(px(12.)).left_0().right_0().flex().justify_center().child(strip)
    }

    /// What was just done with a way to undo it, and what is offered about it.
    pub(super) fn foot(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme();
        // Between the ruler and the zoom, or over them where there is no room.
        let narrow = self.size.0 < 860.;
        let room = if narrow { self.size.0 - 40. } else { self.size.0 - 330. }.clamp(200., 700.);
        let bar = || {
            div()
                .max_w(px(room))
                .flex()
                .items_center()
                .gap_2p5()
                .pl_3()
                .pr_1p5()
                .py_1p5()
                .rounded(px(5.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .text_sm()
                .occlude()
        };
        let now = self.session.read(cx).editor().revision();
        let refused = self.session.read(cx).has_refused();
        let said = self.said.as_ref().map(|said| {
            let undo = said.undo == Some(now);
            bar()
                .debug_selector(|| "floor-foot".into())
                .child(dot(said.tone.colour(cx), 7.))
                .child(component::live_region::LiveRegion::new("floor-said", said.text.clone()).min_w_0())
                .when(undo, |el| {
                    el.child(
                        Button::new("floor-said-undo")
                            .debug_selector(|| "floor-said-undo".into())
                            .outline()
                            .xsmall()
                            .label("Undo")
                            .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
                    )
                })
                .children(said.then.clone().filter(|_| undo).map(|then| {
                    let words = match then {
                        Then::Another(_) | Then::Mount(..) => "Another",
                        Then::PutAll => "Put into it",
                        Then::Straighten(..) => "Straighten",
                    };
                    Button::new("floor-said-then")
                        .debug_selector(|| "floor-said-then".into())
                        .outline()
                        .xsmall()
                        .label(words)
                        .on_click(cx.listener(move |this, _, window, cx| match &then {
                            Then::Another(sort) => this.begin_another(sort.clone(), window, cx),
                            Then::PutAll => {
                                this.focus.focus(window, cx);
                                this.put_all(cx);
                            }
                            Then::Mount(rack, gear) => this.mount(rack, gear, cx),
                            Then::Straighten(a, b) => {
                                this.focus.focus(window, cx);
                                this.straighten(*a, *b, cx);
                            }
                        }))
                }))
                .when(refused && !undo, |el| {
                    el.child(
                        Button::new("floor-said-allow").outline().xsmall().label("Do it anyway").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.session.update(cx, |session, cx| session.allow_refused(cx));
                            }),
                        ),
                    )
                })
                .child(icon_button("floor-said-close", Icon::Close, "Close").size(px(20.)).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.said = None;
                        cx.notify();
                    }),
                ))
        });
        let offer = self.offered().map(|(words, verb)| {
            bar()
                .debug_selector(|| "floor-offer".into())
                .child(icon(Icon::Location).size(px(14.)))
                .child(component::live_region::LiveRegion::new("floor-offered", words).min_w_0())
                .child(
                    Button::new("offer-take")
                        .debug_selector(|| "offer-take".into())
                        .primary()
                        .xsmall()
                        .label(verb)
                        .on_click(cx.listener(|this, _, _, cx| this.take_offer(cx))),
                )
                .child(
                    Button::new("offer-leave")
                        .debug_selector(|| "offer-leave".into())
                        .outline()
                        .xsmall()
                        .label("Leave it")
                        .on_click(cx.listener(|this, _, _, cx| this.leave_offer(cx))),
                )
        });
        let others: Vec<String> =
            self.others_to_replace().into_iter().map(|p| plans::told_apart(&self.doc, p)).collect();
        let others = (!others.is_empty()).then(|| {
            let still = if others.len() == 1 { "still shows" } else { "still show" };
            let words = format!("{} {still} the old drawing.", others.join(" and "));
            bar()
                .debug_selector(|| "floor-also".into())
                .child(icon(Icon::Layers).size(px(14.)))
                .child(component::live_region::LiveRegion::new("floor-also-said", words).min_w_0())
                .child(
                    Button::new("also-take")
                        .debug_selector(|| "also-take".into())
                        .primary()
                        .xsmall()
                        .label("Replace it there too")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.focus.focus(window, cx);
                            this.replace_too(cx);
                        })),
                )
                .child(
                    Button::new("also-leave")
                        .debug_selector(|| "also-leave".into())
                        .outline()
                        .xsmall()
                        .label("Leave it")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.also = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                )
        });
        if said.is_none() && offer.is_none() && others.is_none() {
            return None;
        }
        let all =
            div().flex().flex_col().items_center().gap_2().children(said).children(others).children(offer);
        // In a narrow drawing the zoom stands where this would.
        let up = if narrow { 62. } else { 14. };
        Some(div().absolute().left_0().right_0().bottom(px(up)).flex().justify_center().child(all))
    }

    fn status(&self, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let mark = |tone: Tone, text: SharedString| {
            div().flex().items_center().gap_1p5().child(dot(tone.colour(cx), 6.)).child(text)
        };
        let (saved, words) = self.save_state(cx);
        let waiting = self.to_place();
        let (tone, placed) = match (waiting, self.open_plan().is_some()) {
            (_, false) => (Tone::Neutral, "No floor yet".to_owned()),
            (0, _) if self.doc.spots.is_empty() => (Tone::Neutral, "Nothing to place yet".into()),
            (0, _) => (Tone::Good, "Everything is placed".into()),
            (n, _) => (Tone::Neutral, format!("{n} not placed yet")),
        };
        let counted = self.open_plan().map(|_| format!("On this floor: {}", self.held(None)));
        let size = self.open_plan().and_then(plans::size_of).map(|(wide, deep)| {
            let unit = Self::unit(cx);
            format!("{} \u{d7} {}", units::show(wide, unit), units::show(deep, unit))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(px(26.))
            .px_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(muted)
            .child(mark(saved, words))
            .child(mark(tone, placed.into()))
            .child(div().flex_1())
            .children(size.map(|size| div().font_family(crate::theme::MONO).child(size)))
            .children(counted.map(|counted| div().child(counted)))
    }

    /// What stands on the open floor, or in one room of it: "9 devices, 2 racks".
    pub(super) fn held(&self, room: Option<usize>) -> String {
        let Some(sheet) = self.sheet() else { return String::new() };
        let here = sheet.spots.iter().zip(&self.crowd.inside).filter(|(_, r)| room.is_none() || **r == room);
        let (racks, devices): (Vec<_>, Vec<_>) = here.partition(|(s, _)| s.what.kind == SpotKind::Rack);
        let all = [(devices.len(), "device"), (racks.len(), "rack")];
        let words: Vec<String> = all.into_iter().filter(|(n, _)| *n > 0).map(|(n, w)| plural(n, w)).collect();
        if words.is_empty() { "nothing yet".into() } else { words.join(", ") }
    }

    /// How many there are that somebody would look for on a plan.
    pub(super) fn to_place(&self) -> usize {
        self.waiting.iter().filter(|w| !w.nowhere).count()
    }

    /// How to begin, while there is no floor.
    pub(super) fn first_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.open_plan().is_some() || self.adding.is_some() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let rooms = self.doc.locations.iter().filter(|l| l.kind == LocationKind::Room).count();
        let racks = self.waiting.iter().filter(|w| w.what.kind == SpotKind::Rack).count();
        let devices = self.to_place() - racks;
        let has: Vec<String> = [(rooms, "room"), (racks, "rack"), (devices, "device")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, one)| plural(n, one))
            .collect();
        let has = match has.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            [all @ .., last] => Some(format!("{} and {last}", all.join(", "))),
        };
        let card = afloat(cx)
            .debug_selector(|| "floor-first".into())
            .on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                cx.emit(FloorsEvent::Dropped(paths.clone()));
            }))
            .w(px(430.))
            .max_w(px((self.size.0 - 24.).max(200.)))
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Add a floor plan, and see where everything is."),
            )
            .child(div().text_sm().text_color(muted).child(match has {
                Some(has) => format!("Your {has}, each at its place, on the plan of your building."),
                None => "Every room, rack and device at its place, on the plan of your building.".into(),
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("floor-plan")
                            .debug_selector(|| "floor-plan".into())
                            .primary()
                            .icon(icon(Icon::Image))
                            .label("Add a floor plan")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_plan(Goal::New, window, cx);
                            })),
                    )
                    .child(
                        Button::new("floor-begin")
                            .debug_selector(|| "floor-begin".into())
                            .outline()
                            .label("Start with an empty floor")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.begin_floor(cx);
                                this.focus.focus(window, cx);
                            })),
                    ),
            )
            .child(quiet("A PDF or a picture. You can also drop the file here.", cx));
        Some(div().absolute().inset_0().flex().items_center().justify_center().child(card))
    }

    // ---- the menu of what is chosen ---------------------------------------------------

    pub(super) fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_plan().is_none() {
            return;
        }
        let focus = self.focus.clone();
        self.asked_at = Some(self.place_at(at));
        let (spots, room) = (self.picked.len(), self.room.is_some());
        let rack =
            self.picked.last().and_then(|id| self.spot(id)).is_some_and(|s| s.what.kind == SpotKind::Rack);
        let connect = self.to_connect().is_some();
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = menu.action_context(focus).min_w(px(230.));
            if room {
                return menu
                    .menu_with_icon(
                        "Put all of this room here",
                        icon(Icon::Location),
                        Box::new(act::PutAllHere),
                    )
                    .menu_with_icon("Add a device here", icon(Icon::Plus), Box::new(act::AddDeviceHere))
                    .menu_with_icon("Say which room it is", icon(Icon::Edit), Box::new(act::SayRoom))
                    .menu_with_icon("Choose all in it", icon(Icon::Select), Box::new(act::ChooseAll))
                    .separator()
                    .menu_with_icon("Delete the drawn walls", icon(Icon::Trash), Box::new(act::Delete));
            }
            if spots > 0 {
                let menu = if spots == 1 {
                    menu.menu_with_icon("Rename", icon(Icon::Edit), Box::new(act::SayRoom))
                } else {
                    menu
                };
                let menu = menu
                    .menu_with_icon("Turn to the right", icon(Icon::Rotate), Box::new(act::TurnRight))
                    .menu_with_icon("Turn to the left", icon(Icon::RotateLeft), Box::new(act::TurnLeft))
                    .separator();
                let menu = if spots > 1 { lined_up(menu, spots, window, cx) } else { menu };
                let show = if rack {
                    ("Open in Racks", Icon::Rack)
                } else {
                    ("Show where it is drawn", Icon::Topology)
                };
                let menu = if spots == 1 {
                    menu.menu_with_icon(show.0, icon(show.1), Box::new(act::ShowDrawn))
                } else {
                    menu
                };
                let menu = if connect {
                    menu.menu_with_icon("Connect it to a port", icon(Icon::Cable), Box::new(act::Connect))
                } else {
                    menu
                };
                return menu.menu_with_icon("Take off the plan", icon(Icon::Unpin), Box::new(act::Delete));
            }
            menu.menu_with_icon("Add a device here", icon(Icon::Plus), Box::new(act::AddDeviceHere))
                .menu_with_icon("Draw a room", icon(Icon::Shape), Box::new(act::RoomTool))
                .menu_with_icon("Measure", icon(Icon::Measure), Box::new(act::MeasureTool))
                .separator()
                .menu_with_icon("Choose everything", icon(Icon::Select), Box::new(act::ChooseAll))
                .menu_with_icon("Show all of it", icon(Icon::Fit), Box::new(act::Fit))
        });
        self.show_menu(at, menu, window, cx);
    }

    /// What can be done with a floor of the list.
    pub(super) fn open_floor_menu(
        &mut self,
        id: &Id,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_floor(id, cx);
        let focus = self.focus.clone();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            menu.action_context(focus)
                .min_w(px(210.))
                .menu_with_icon("Rename", icon(Icon::Edit), Box::new(act::RenameFloor))
                .menu_with_icon("Move up", icon(Icon::ChevronUp), Box::new(act::FloorUp))
                .menu_with_icon("Move down", icon(Icon::ChevronDown), Box::new(act::FloorDown))
                .separator()
                .menu_with_icon("Delete this plan", icon(Icon::Trash), Box::new(act::DeleteFloor))
        });
        self.show_menu(at, menu, window, cx);
    }

    fn show_menu(
        &mut self,
        at: Point<Pixels>,
        menu: Entity<PopupMenu>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let gone = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.popup = None;
            // The choice may have opened something that now has the keyboard.
            let typing = this.naming.is_some() || this.calling.is_some() || this.floor_naming.is_some();
            if !typing && this.picking.is_none() {
                this.focus.focus(window, cx);
            }
            cx.notify();
        });
        let key = overlay::closes_with_a_key(&menu, &self.focus, cx, |this| this.popup = None);
        menu.focus_handle(cx).focus(window, cx);
        self.popup = Some((at, menu, Subscription::join(gone, key)));
        self.hover = None;
        cx.notify();
    }

    /// Opens it beside what is chosen, for the keyboard.
    fn open_menu_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spot = self.picked.last().and_then(|id| self.spot(id)).map(|s| s.at());
        let room = || self.room.as_ref().and_then(|id| self.outline(id)).map(nexmap_ground::shape::middle);
        let at = spot.or_else(room).map(|p| self.window_at(p));
        let middle = self.origin + point(px(self.size.0 / 2.), px(self.size.1 / 2.));
        self.open_menu(at.unwrap_or(middle), window, cx);
    }

    pub(super) fn render_popup(&self) -> Option<AnyElement> {
        let (at, menu, _) = self.popup.as_ref()?;
        let floating = anchored().position(*at).snap_to_window_with_margin(px(8.));
        Some(
            deferred(
                floating.child(div().debug_selector(|| "floor-menu".into()).occlude().child(menu.clone())),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// Lining up what is chosen, as on the diagram.
fn lined_up(menu: PopupMenu, spots: usize, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let menu = menu.submenu_with_icon(Some(icon(Icon::AlignLeft)), "Align", window, cx, |menu, _, _| {
        menu.menu_with_icon("Left", icon(Icon::AlignLeft), Box::new(act::AlignLeft))
            .menu_with_icon("Centre", icon(Icon::AlignCentre), Box::new(act::AlignCentre))
            .menu_with_icon("Right", icon(Icon::AlignRight), Box::new(act::AlignRight))
            .separator()
            .menu_with_icon("Top", icon(Icon::AlignTop), Box::new(act::AlignTop))
            .menu_with_icon("Middle", icon(Icon::AlignMiddle), Box::new(act::AlignMiddle))
            .menu_with_icon("Bottom", icon(Icon::AlignBottom), Box::new(act::AlignBottom))
    });
    if spots < 3 {
        return menu.separator();
    }
    menu.menu_with_icon("Space evenly across", icon(Icon::DistributeHorizontal), Box::new(act::SpaceAcross))
        .menu_with_icon("Space evenly down", icon(Icon::DistributeVertical), Box::new(act::SpaceDown))
        .separator()
}

/// What can be done here that has no button of its own.
fn more(menu: PopupMenu) -> PopupMenu {
    menu.min_w(px(240.))
        .menu_with_icon("Import", icon(Icon::Import), Box::new(crate::editor::Import))
        .menu_with_icon("Export", icon(Icon::Export), Box::new(crate::editor::Export))
        .menu_with_icon("Present", icon(Icon::Fullscreen), Box::new(keys::Present))
        .menu_with_icon("Logo", icon(Icon::Image), Box::new(keys::EditLogo))
        .separator()
        .menu_with_icon("Protect with a password", icon(Icon::Lock), Box::new(SetPassword))
        .menu_with_icon("Save a safe copy", icon(Icon::Redact), Box::new(SafeCopy))
        .separator()
        .menu_with_icon("Version history", icon(Icon::History), Box::new(keys::ShowHistory))
        .separator()
        .menu_with_icon("Commands", icon(Icon::Search), Box::new(keys::OpenPalette))
        .menu_with_icon("Settings", icon(Icon::Settings), Box::new(keys::OpenSettings))
        .menu_with_icon("Read the guide", icon(Icon::External), Box::new(keys::ReadGuide))
        .menu_with_icon("Keyboard shortcuts", icon(Icon::Keyboard), Box::new(keys::ShowShortcuts))
        .menu_with_icon("Report a problem", icon(Icon::Warning), Box::new(keys::ReportProblem))
}

impl Render for Floors {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.bare {
            return div().size_full().child(Self::painted(cx.entity())).into_any_element();
        }
        let width = f32::from(window.viewport_size().width);
        let (list, panel) = self.sides(width);
        let list = list.then(|| self.shelf(window, cx));
        let panel = panel.then(|| self.panel(window, cx));
        let header = self.header(width, window, cx);
        let stage = self.stage(window, cx);
        let root = div()
            .id("floors")
            .key_context(act::FLOORS)
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        self.hears(root, cx)
            // In its field these belong to the list under it.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let down = match event.keystroke.key.as_str() {
                    "down" => true,
                    "up" => false,
                    _ => return,
                };
                if this.naming_step(down, cx) || this.finding_step(down, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(header)
            .child(div().flex_1().min_h_0().flex().children(list).child(stage).children(panel))
            .child(self.status(cx))
            .into_any_element()
    }
}

impl Floors {
    fn hears(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        macro_rules! on {
            ($el:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $does:expr;)*) => {
                $el$(.on_action(cx.listener(|$this: &mut Self, _: &act::$action, $window, $cx| {
                    let _ = &$window;
                    $does
                })))*
            };
        }
        on!(root,
            PutBack => |this, window, cx| this.escape(window, cx);
            Fit => |this, window, cx| this.fit(cx);
            ZoomIn => |this, window, cx| this.zoom(1.25, None, cx);
            ZoomOut => |this, window, cx| this.zoom(1. / 1.25, None, cx);
            Undo => |this, window, cx| this.undo(cx);
            Redo => |this, window, cx| this.redo(cx);
            Delete => |this, window, cx| this.delete(cx);
            Back => |this, window, cx| this.back(cx);
            SelectTool => |this, window, cx| this.use_tool(Tool::Select, cx);
            RoomTool => |this, window, cx| this.use_tool(Tool::Room, cx);
            MeasureTool => |this, window, cx| this.use_tool(Tool::Measure, cx);
            AddDevice => |this, window, cx| this.begin_device(None, window, cx);
            AddDeviceHere => |this, window, cx| {
                let at = this.asked_at.take();
                this.begin_device(at, window, cx);
            };
            AddFloor => |this, window, cx| this.begin_floor(cx);
            AddPlan => |this, window, cx| this.choose_plan(Goal::New, window, cx);
            AddPage => |this, window, cx| this.another_page(window, cx);
            SetScale => |this, window, cx| this.use_tool(Tool::Scale, cx);
            TurnFloor => |this, window, cx| this.turn_floor(cx);
            Straighten => |this, window, cx| this.use_tool(Tool::Straighten, cx);
            Crop => |this, window, cx| this.use_tool(Tool::Crop, cx);
            LineUp => |this, window, cx| {
                // After a new picture it is asked for by what stands there as well.
                if !this.has_rooms() && !this.open_plan().is_some_and(plans::is_unsure) {
                    return this.refuse("This floor has no rooms yet to line a picture up with.", cx);
                }
                this.use_tool(Tool::LineUp, cx);
            };
            NextFloor => |this, window, cx| this.step_floor(false, cx);
            PreviousFloor => |this, window, cx| this.step_floor(true, cx);
            RenameFloor => |this, window, cx| this.rename_floor(None, window, cx);
            FloorUp => |this, window, cx| this.shift_floor(None, true, cx);
            FloorDown => |this, window, cx| this.shift_floor(None, false, cx);
            DeleteFloor => |this, window, cx| this.remove_floor(cx);
            PutAllHere => |this, window, cx| this.put_all(cx);
            SayRoom => |this, window, cx| {
                // With nothing chosen it is about the floor, as the details are.
                match (&this.room, this.picked.is_empty()) {
                    (None, true) => this.rename_floor(None, window, cx),
                    (None, false) => this.rename_picked(window, cx),
                    _ => this.rename_room(window, cx),
                }
            };
            Connect => |this, window, cx| this.connect(cx);
            TurnRight => |this, window, cx| this.turn_picked(45., cx);
            TurnLeft => |this, window, cx| this.turn_picked(-45., cx);
            ChooseAll => |this, window, cx| this.choose_all(cx);
            AlignLeft => |this, window, cx| this.align_picked(Edge::Left, cx);
            AlignCentre => |this, window, cx| this.align_picked(Edge::Centre, cx);
            AlignRight => |this, window, cx| this.align_picked(Edge::Right, cx);
            AlignTop => |this, window, cx| this.align_picked(Edge::Top, cx);
            AlignMiddle => |this, window, cx| this.align_picked(Edge::Middle, cx);
            AlignBottom => |this, window, cx| this.align_picked(Edge::Bottom, cx);
            SpaceAcross => |this, window, cx| this.space_out(Way::Across, cx);
            SpaceDown => |this, window, cx| this.space_out(Way::Down, cx);
            Find => |this, window, cx| this.begin_finding(window, cx);
            ShowDrawn => |this, window, cx| this.show_drawn(cx);
            OpenMenu => |this, window, cx| this.open_menu_here(window, cx);
            ToggleList => |this, window, cx| this.toggle_list(window, cx);
            TogglePanel => |this, window, cx| this.toggle_panel(window, cx);
            NextThing => |this, window, cx| this.step(false, window, cx);
            PreviousThing => |this, window, cx| this.step(true, window, cx);
            Enter => |this, window, cx| this.enter(window, cx);
            Up => |this, window, cx| this.arrow(0., -1., false, cx);
            Down => |this, window, cx| this.arrow(0., 1., false, cx);
            Left => |this, window, cx| this.arrow(-1., 0., false, cx);
            Right => |this, window, cx| this.arrow(1., 0., false, cx);
            FurtherUp => |this, window, cx| this.arrow(0., -1., true, cx);
            FurtherDown => |this, window, cx| this.arrow(0., 1., true, cx);
            FurtherLeft => |this, window, cx| this.arrow(-1., 0., true, cx);
            FurtherRight => |this, window, cx| this.arrow(1., 0., true, cx);
        )
    }
}
