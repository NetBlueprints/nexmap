//! Puts the parts of the screen together.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::Input,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_rack::{Feed, Side};

use super::{
    bits::{key, segments, tool},
    view::{Lens, RackDesigner, RackEvent, Tab},
};
use crate::{
    assets::icon,
    keys::{self, AddRackGear},
    motion::{Mark, MarkLook},
    theme::MONO,
    tour::{mark, marked},
    transfer::{SafeCopy, SetPassword},
    ui::{Tone, eyebrow},
    watch,
};

/// Below this width there is room for one side panel at a time.
pub(super) const WIDE: f32 = 1160.;

/// Narrower than this, for the size of its text, the bar keeps only what is needed most.
const NARROW: f32 = 760.;

impl RackDesigner {
    fn panels(&self, width: f32) -> (bool, bool) {
        let wide = width >= WIDE;
        let inspector = self.inspector_open.unwrap_or(width >= 820.);
        let library = self.library_open.unwrap_or(wide);
        (library, inspector && (wide || !library))
    }

    fn render_header(&mut self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let title = crate::editor::project_name(&self.session, window, cx);
        let unsaved = self.session.read(cx).has_unsaved_changes();
        let (tone, saved) = self.save_note.clone().unwrap_or(if unsaved {
            (Tone::Warning, "Not saved yet".into())
        } else {
            (Tone::Good, "Saved".into())
        });
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let roomy = width >= 1240.;
        // Large text in a small window. Save must not go over the edge.
        let scale = crate::settings::with(cx, |s| s.text.scale());
        let tight = width / scale < 900.;
        // Half of a common screen. What can be done without goes into the menu.
        let narrow = width / scale < NARROW;
        let empty = self.is_bare();
        let (library, inspector) = self.panels(width);
        let this = cx.entity().downgrade();
        let (row, side, lens) = (this.clone(), this.clone(), this);
        let matches = self.found.len();
        let searching = !self.find.read(cx).value().trim().is_empty();
        let finding = searching || self.find.read(cx).focus_handle(cx).is_focused(window);
        let place = match (searching, matches, self.found_at) {
            (false, ..) => String::new(),
            (_, 0, _) => "None".into(),
            (_, n, usize::MAX) => n.to_string(),
            (_, n, at) => format!("{}/{n}", at + 1),
        };
        let undo = self.session.read(cx).editor().undo_label().is_some();
        let redo = self.session.read(cx).editor().redo_label().is_some();
        // The field is as wide as the name, so the unsaved mark stays beside it.
        let letters = self.document().project.name.chars().count() as f32;
        let name_width = (letters * 7.6 + 20.).clamp(76., if tight { 112. } else { 240. });

        div()
            .flex()
            .flex_none()
            .items_center()
            .map(|el| if tight { el.gap_1().px_2() } else { el.gap_2().px_3() })
            .h(px(48.))
            .border_b_1()
            .border_color(border)
            .child(
                tool("rack-home", Icon::ArrowLeft, "Back to home", false)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RackEvent::GoHome))),
            )
            .child(
                div()
                    .w(px(name_width))
                    .min_w(px(if tight { 36. } else { 60. }))
                    .flex_shrink(1.)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("rack-saved")
                    .w(px(8.))
                    .flex_none()
                    .tooltip(move |window, cx| {
                        component::tooltip::Tooltip::new(saved.clone()).build(window, cx)
                    })
                    .when(tone != Tone::Good, |el| {
                        el.child(div().size(px(6.)).rounded_full().bg(tone.colour(cx)))
                    }),
            )
            .when(!empty, |el| {
                el.child(div().w(px(1.)).h(px(20.)).mx_1().bg(border))
                    .child(
                        tool("rack-library-toggle", Icon::SidebarLeft, "Gear library", library)
                            .debug_selector(|| "rack-library-toggle".into())
                            // Put away in a small window, it says where the gear is.
                            .when(!library && !narrow && (!tight || scale <= 1.), |b| b.label("Gear"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.library_open = Some(!library);
                                cx.notify();
                            })),
                    )
                    // The field to search in takes their place.
                    .when(!narrow || !finding, |el| {
                        el.child(segments(
                            "rack-view",
                            "View",
                            &[(Some(false), "Row"), (Some(true), "Single"), (None, "3D")],
                            Some((!self.space.on).then_some(self.single)),
                            cx,
                            move |flat, _, cx| {
                                let _ = row.update(cx, |this, cx| {
                                    this.show_in_3d(flat.is_none(), cx);
                                    if let Some(single) = flat {
                                        this.show_single(single, cx);
                                    }
                                });
                            },
                        ))
                        .child(marked(
                            "rack-side",
                            segments(
                                "rack-side",
                                "Side",
                                &[(Side::Front, "Front"), (Side::Rear, "Rear")],
                                Some(self.side),
                                cx,
                                move |to, _, cx| {
                                    let _ = side.update(cx, |this, cx| this.show_side(to, cx));
                                },
                            ),
                        ))
                    })
                    .when(!narrow, |el| {
                        el.child(
                            Button::new("rack-lens")
                                .ghost()
                                .small()
                                .icon(icon(Icon::ColourBy))
                                .accessibility_label("Colour by")
                                .tooltip("Colour the gear by status, owner or power feed")
                                .when(roomy, |b| b.label(lens_name(self.lens)))
                                .dropdown_menu(move |menu, _, _| {
                                    [Lens::Material, Lens::Status, Lens::Owner, Lens::Feed].into_iter().fold(
                                        menu,
                                        |menu, choice| {
                                            let lens = lens.clone();
                                            menu.item(PopupMenuItem::new(lens_name(choice)).on_click(
                                                move |_, _, cx| {
                                                    let _ = lens
                                                        .update(cx, |this, cx| this.colour_by(choice, cx));
                                                },
                                            ))
                                        },
                                    )
                                }),
                        )
                        .child(tool("rack-names", Icon::Tag, "Names", self.names).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.names = !this.names;
                                cx.notify();
                            },
                        )))
                        .child(tool("rack-cables", Icon::Cable, "Cables", self.cables).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.cables = !this.cables;
                                cx.notify();
                            },
                        )))
                        .child(div().w(px(1.)).h(px(20.)).mx_1().bg(border))
                        .child(
                            div()
                                .flex_none()
                                .when(!roomy, |el| el.hidden())
                                .child(eyebrow("If a feed fails", cx)),
                        )
                        .child(marked(
                            "rack-feeds",
                            div().flex().gap_2().children(
                                [(Feed::A, "rack-fail-a", "A"), (Feed::B, "rack-fail-b", "B")].map(
                                    |(feed, id, name)| {
                                        let on = self.failed_feed() == Some(feed);
                                        Button::new(id)
                                            .small()
                                            .map(|b| if on { b.danger() } else { b.outline() })
                                            .label(if roomy {
                                                name.to_owned()
                                            } else {
                                                format!("Feed {name}")
                                            })
                                            .toggled(on)
                                            .accessibility_label(format!(
                                                "Show what goes dark if feed {name} fails"
                                            ))
                                            .tooltip(format!("What goes dark if feed {name} fails"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.fail_feed(Some(feed), cx)
                                            }))
                                    },
                                ),
                            ),
                        ))
                    })
            })
            .child(div().flex_1())
            .when(!empty, |el| {
                el.when(!narrow || finding, |el| {
                    el.child(
                        div()
                            .w(px(if roomy { 210. } else { 150. }))
                            .flex_shrink(1.)
                            .min_w(px(if tight { 56. } else { 96. }))
                            .child(
                                Input::new(&self.find)
                                    .small()
                                    .aria_label("Find in the racks")
                                    .prefix(div().text_color(muted).child(icon(Icon::Search).xsmall()))
                                    .suffix(
                                        div()
                                            .font_family(MONO)
                                            .text_size(px(10.5))
                                            .text_color(muted)
                                            .child(place),
                                    ),
                            ),
                    )
                })
                .when(roomy, |el| {
                    el.child(
                        tool("rack-undo", Icon::Undo, "Undo", false)
                            .when(!undo, |b| component::Disableable::disabled(b, true))
                            .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
                    )
                    .child(
                        tool("rack-redo", Icon::Redo, "Redo", false)
                            .when(!redo, |b| component::Disableable::disabled(b, true))
                            .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
                    )
                })
                .child(
                    tool("rack-inspector-toggle", Icon::SidebarRight, "Details", inspector).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.inspector_open = Some(!inspector);
                            if !inspector && width < WIDE {
                                this.library_open = Some(false);
                            }
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(marked(
                "rack-commands",
                tool("rack-commands", Icon::More, "More", false).dropdown_menu_with_anchor(
                    Anchor::TopRight,
                    {
                        let focus = self.focus.clone();
                        let alone = self.alone;
                        let by_heart = (narrow && !empty).then_some((self.names, self.cables));
                        let lens = (cx.entity().downgrade(), self.lens);
                        move |menu, window, cx| {
                            let menu = menu.action_context(focus.clone());
                            let menu = match by_heart {
                                Some(shown) => put_away(menu, shown, lens.clone(), window, cx),
                                None => menu,
                            };
                            more(menu, empty, alone)
                        }
                    },
                ),
            ))
            .when(!empty, |el| {
                el.child(
                    Button::new("rack-export")
                        .debug_selector(|| "rack-export".into())
                        .outline()
                        .small()
                        .icon(icon(Icon::Export))
                        .when(roomy, |b| b.label("Export"))
                        .accessibility_label("Export")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let rack = this.rack.clone().filter(|_| this.single);
                            cx.emit(RackEvent::Export { rack, list: this.schedule });
                        })),
                )
            })
            .child(
                Button::new("rack-save")
                    .debug_selector(|| "rack-save".into())
                    .primary()
                    .small()
                    .label("Save")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RackEvent::Save))),
            )
    }

    /// Chooses what the colours on the gear stand for.
    pub fn colour_by(&mut self, lens: Lens, cx: &mut Context<Self>) {
        self.lens = lens;
        cx.notify();
    }

    /// The racks as tabs, with the row's totals beside them.
    fn render_racks(&mut self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (border, ink, muted) = (theme.border, theme.foreground, theme.muted_foreground);
        let spark = crate::theme::Signal::of(cx).spark;
        let racks: Vec<(nexmap_model::Id, String)> = self
            .floor
            .racks
            .iter()
            .filter_map(|id| Some((id.clone(), self.document().racks.get(id.as_str())?.name.clone())))
            .collect();
        // Every room comes before its racks, also one that has none.
        let areas = &self.floor.row.areas;
        let mut tabs: Vec<Result<usize, usize>> = Vec::with_capacity(racks.len() + areas.len());
        for (i, area) in areas.iter().enumerate() {
            tabs.push(Err(i));
            tabs.extend(area.racks.clone().map(Ok));
        }
        if areas.is_empty() {
            tabs.extend((0..racks.len()).map(Ok));
        }
        // One mark can only be under one of them.
        let (mark, several) = (Mark::new("mark"), self.picked.len() > 1);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.))
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .id("rack-tabs")
                    .track_scroll(&self.tabs)
                    .role(Role::TabList)
                    .aria_label("Racks")
                    .flex()
                    .h_full()
                    .min_w_0()
                    .flex_shrink(1.)
                    .overflow_x_scroll()
                    .children(tabs.into_iter().filter_map(|tab| {
                        let (id, name) = match tab {
                            Err(area) => return self.area_tab(area, cx).map(IntoElement::into_any_element),
                            Ok(rack) => racks.get(rack).cloned()?,
                        };
                        let picked = self.picked.contains(&id);
                        let on = (self.rack.as_ref() == Some(&id) || picked) && self.area.is_none();
                        let to = id.clone();
                        let selector = id.to_string();
                        let tab = div()
                            .id(key("rack-tab", super::library::element_name(&id)))
                            .debug_selector(move || format!("rack-tab-{selector}"))
                            .role(Role::Tab)
                            .aria_label(name.clone())
                            .aria_selected(on)
                            .tab_index(0)
                            .cursor_pointer()
                            .flex()
                            .flex_none()
                            .items_center()
                            .h_full()
                            .px_3()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .border_b_2()
                            .border_color(if on && several { ink } else { gpui_kit::transparent_black() })
                            .text_color(if on { ink } else { muted })
                            .hover(|el| el.text_color(ink))
                            .focus_visible(|el| el.border_color(spark))
                            .children((on && !several).then(|| {
                                // Over the edge that others have when several are chosen.
                                mark.here(&id).left_0().right_0().top_auto().bottom(px(-2.)).h(px(2.))
                            }))
                            .child(name)
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                this.back_to_drawing(event, window, cx);
                                let held = event.modifiers();
                                let (range, add) = (held.shift, held.secondary(cx));
                                match this.floor.place_of(&to) {
                                    Some(at) if range || add => this.pick_rack(at, range, add, cx),
                                    _ => {
                                        this.clear_selection(cx);
                                        this.go_to_rack(to.clone(), cx);
                                    }
                                }
                            }));
                        Some(tab.into_any_element())
                    }))
                    // The last of them, as the list scrolls to a tab by its number.
                    .child(mark.under(MarkLook::line(ink))),
            )
            .child(
                tool("rack-add", Icon::Plus, "Add a rack", false)
                    .mx_1()
                    .on_click(cx.listener(|this, _, window, cx| this.open_templates(window, cx))),
            )
            .child(
                tool("rack-new-area", Icon::Location, "New room", false)
                    .debug_selector(|| "rack-new-area".into())
                    .on_click(cx.listener(|this, _, window, cx| this.open_new_area(window, cx))),
            )
            .child(
                tool("rack-all-rooms", Icon::Table, "All rooms", false)
                    .debug_selector(|| "rack-all-rooms".into())
                    .on_click(cx.listener(|this, _, window, cx| this.open_rooms(window, cx))),
            )
            .child(div().flex_1())
            .child(div().flex_none().overflow_hidden().px_4().children(self.render_summary(cx)))
    }

    /// After a click on a tab the keys are for the racks again, so that Ctrl+V pastes there. Whoever
    /// goes through the tabs with the keyboard stays among them.
    pub(super) fn back_to_drawing(&self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(event, ClickEvent::Keyboard(_)) {
            self.focus.focus(window, cx);
        }
    }

    pub(super) fn render_inspector(&mut self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let count = self.work.as_ref().map_or(0, |w| {
            use nexmap_rack::suggestions::Severity;
            w.analysis
                .suggestions
                .iter()
                .filter(|s| matches!(s.severity, Severity::Error | Severity::Warn))
                .count()
        });
        let body = match self.tab {
            Tab::Details => self.render_details(cx),
            Tab::Checks => self.render_checks(cx),
        };
        let theme = cx.theme();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .h(px(44.))
                    .px_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        segments(
                            "rack-inspector-tab",
                            "Panel",
                            &[(Tab::Details, "Details"), (Tab::Checks, "Suggestions")],
                            Some(self.tab),
                            cx,
                            move |tab, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.tab = tab;
                                    cx.notify();
                                });
                            },
                        )
                        .flex_1(),
                    )
                    .when(count > 0, |el| {
                        let badge = crate::ui::badge(crate::ui::Tone::Warning, count.to_string(), cx);
                        if self.tab == Tab::Checks {
                            return el.child(badge);
                        }
                        let words = match count {
                            1 => "Show the 1 thing worth a look".into(),
                            n => format!("Show the {n} things worth a look"),
                        };
                        let spark = crate::theme::Signal::of(cx).spark;
                        el.child(
                            badge
                                .id("rack-findings")
                                .debug_selector(|| "rack-findings".into())
                                .role(Role::Button)
                                .aria_label(words.clone())
                                .tab_index(0)
                                .cursor_pointer()
                                .hover(|el| el.border_color(crate::ui::Tone::Warning.colour(cx)))
                                .focus_visible(|el| el.border_color(spark))
                                .tooltip(move |window, cx| {
                                    component::tooltip::Tooltip::new(words.clone()).build(window, cx)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.tab = Tab::Checks;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div().flex_1().min_h_0().vertical_scrollbar(&self.details).child(
                    div()
                        .id("rack-inspector-body")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.details)
                        .child(body),
                ),
            )
    }
}

/// What the designer can do that has no button of its own.
/// What a window as narrow as half a screen has in its menu, and not in the bar.
fn put_away(
    menu: PopupMenu,
    (names, cables): (bool, bool),
    (this, now): (WeakEntity<RackDesigner>, Lens),
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    use super::commands as c;
    menu.menu_with_icon("Find in the racks", icon(Icon::Search), Box::new(c::Find))
        .menu_with_check("Names", names, Box::new(c::ToggleNames))
        .menu_with_check("Cables", cables, Box::new(c::ToggleCables))
        .submenu("Colour by", window, cx, move |menu, _, _| {
            [Lens::Material, Lens::Status, Lens::Owner, Lens::Feed].into_iter().fold(menu, |menu, choice| {
                let this = this.clone();
                let item = PopupMenuItem::new(lens_name(choice)).checked(choice == now);
                menu.item(item.on_click(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| this.colour_by(choice, cx));
                }))
            })
        })
        .menu_with_icon("If feed A fails", icon(Icon::Power), Box::new(c::FailA))
        .menu_with_icon("If feed B fails", icon(Icon::Power), Box::new(c::FailB))
        .separator()
}

fn lens_name(lens: Lens) -> &'static str {
    match lens {
        Lens::Material => "No colours",
        Lens::Status => "By status",
        Lens::Owner => "By owner",
        Lens::Feed => "By power feed",
    }
}

fn more(menu: PopupMenu, empty: bool, alone: bool) -> PopupMenu {
    use super::commands as c;
    let menu =
        menu.min_w(px(240.)).menu_with_icon("Import", icon(Icon::Import), Box::new(crate::editor::Import));
    let menu = if empty {
        menu
    } else {
        menu.menu_with_icon("Export", icon(Icon::Export), Box::new(crate::editor::Export))
            .separator()
            .menu_with_icon("Paste a parts list", icon(Icon::Paste), Box::new(c::PasteParts))
            .menu_with_icon("New room", icon(Icon::Location), Box::new(c::NewArea))
            .menu_with_icon("All rooms", icon(Icon::Table), Box::new(c::ShowRooms))
            .menu_with_icon("Clone this rack", icon(Icon::Duplicate), Box::new(c::CloneRack))
            .menu_with_icon("Connect ports", icon(Icon::Port), Box::new(c::ConnectPorts))
            // What joins the two sides says nothing to a design that is only racks.
            .when(!alone, |menu| {
                menu.menu_with_icon(
                    "Patch from the diagram",
                    icon(Icon::Cable),
                    Box::new(c::PatchFromDiagram),
                )
                .menu_with_icon(
                    "Add rack gear to the diagram",
                    icon(Icon::Topology),
                    Box::new(AddRackGear),
                )
            })
            .separator()
            .menu_with_icon("Schedules", icon(Icon::Table), Box::new(c::ShowCables))
            .when(!alone, |menu| {
                menu.menu_with_icon("Drawn against patched", icon(Icon::Compare), Box::new(c::ShowCompare))
            })
            .menu_with_icon("Add a title block", icon(Icon::Docs), Box::new(c::AddTitleBlock))
            .menu_with_icon("Add a legend", icon(Icon::ColourBy), Box::new(c::AddLegend))
    };
    menu.separator()
        .menu_with_icon("Logo\u{2026}", icon(Icon::Image), Box::new(keys::EditLogo))
        .menu_with_icon("Protect with a password", icon(Icon::Lock), Box::new(SetPassword))
        .menu_with_icon("Save a safe copy", icon(Icon::Redact), Box::new(SafeCopy))
        .separator()
        .menu_with_icon("Present", icon(Icon::Fullscreen), Box::new(keys::Present))
        .menu_with_icon("Version history", icon(Icon::History), Box::new(keys::ShowHistory))
        .separator()
        .menu_with_icon("Commands", icon(Icon::Search), Box::new(keys::OpenPalette))
        .menu_with_icon("Settings", icon(Icon::Settings), Box::new(keys::OpenSettings))
        .menu_with_icon("Take the tour", icon(Icon::Star), Box::new(keys::TakeTour))
        .menu_with_icon("Read the guide", icon(Icon::External), Box::new(keys::ReadGuide))
        .menu_with_icon("Keyboard shortcuts", icon(Icon::Keyboard), Box::new(keys::ShowShortcuts))
        .menu_with_icon("Report a problem", icon(Icon::Warning), Box::new(keys::ReportProblem))
}

impl Render for RackDesigner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_fields(window, cx);
        self.attend_question(window, cx);
        self.attend_matter(window, cx);
        // It fills the window. What was measured is a frame old, and after a change of the scale
        // or the size it can stay so for good, with the buttons past the edge.
        let width = f32::from(window.viewport_size().width);
        let (library, inspector) = self.panels(width);
        let empty = self.is_bare();
        let border = cx.theme().border;
        let wide = width >= WIDE;
        let details = if wide { 300. } else { 272. };
        // What a list has between the two panels.
        let beside = width - if library { 248. } else { 0. } - if inspector { details } else { 0. };
        let root = self.root.clone();

        let screen = div()
            .id("rack-designer")
            // From the list of all rooms, what was done to one can be undone.
            .key_context(match self.dialog {
                None | Some(super::dialogs::Dialog::Rooms(_)) => "RackDesigner",
                Some(_) => "RackDesigner RackDialog",
            })
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_mouse_move(cx.listener(|this, event, _, cx| this.drag(event, cx)))
            .map(|el| {
                [MouseButton::Left, MouseButton::Middle, MouseButton::Right].into_iter().fold(
                    el,
                    |el, button| {
                        el.on_mouse_up(button, cx.listener(Self::lift))
                            .on_mouse_up_out(button, cx.listener(Self::lift))
                    },
                )
            })
            .child(canvas(move |bounds, _, _| root.set(bounds), |_, (), _, _| {}).absolute().inset_0())
            .child(self.render_header(width, window, cx));
        // The stage normally holds the focus. Without one on screen, shortcuts such as
        // saving would have nowhere to start from.
        let short = window.viewport_size().height < px(700.);
        let screen = if empty || (short && self.schedule.is_some()) {
            screen.track_focus(&self.focus)
        } else {
            screen
        };
        let screen = if empty {
            let notice = self.dialog.is_none().then(|| self.render_notice(cx)).flatten();
            screen.child(div().flex_1().min_h_0().child(self.render_empty(window, cx))).child(
                div().absolute().bottom_3().left_0().right_0().flex().justify_center().children(notice),
            )
        } else {
            let shown = self.schedule.is_some();
            // A short window has room for the racks or a list, not both.
            screen.child(self.render_racks(cx)).child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(library, |el| {
                        el.child(
                            div()
                                .w(px(248.))
                                .h_full()
                                .flex_none()
                                .border_r_1()
                                .border_color(border)
                                .relative()
                                .child(self.show_library(cx))
                                .child(mark("rack-library")),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .when(!(short && shown), |el| {
                                el.child(
                                    div()
                                        .relative()
                                        .flex_1()
                                        .min_h_0()
                                        .child(mark("tour-stage"))
                                        .child(if self.shows_cards() {
                                            self.render_cards(cx).into_any_element()
                                        } else if self.space.on {
                                            self.show_room(cx).into_any_element()
                                        } else {
                                            self.render_stage(cx).into_any_element()
                                        })
                                        .child(self.render_floating(window, cx))
                                        .children(watch::over_the_drawing(self.task_note.as_ref())),
                                )
                            })
                            .children(self.render_schedule((wide, beside), short, cx)),
                    )
                    .when(inspector, |el| {
                        el.child(
                            div()
                                .w(px(details))
                                .h_full()
                                .flex_none()
                                .border_l_1()
                                .border_color(border)
                                .child(self.show_inspector(cx)),
                        )
                    }),
            )
        };
        let screen = screen
            .children(self.render_in_hand(cx))
            .children(self.render_dialog(window, cx))
            .children(self.render_question_card(cx))
            .children(self.render_matter(cx))
            .children(self.render_popup());
        self.listen(screen, cx)
    }
}
