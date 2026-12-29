//! The controls that float over the drawing: tools, zoom, minimap, the bar beside
//! a selection, the legend and the stress test.

use std::collections::HashSet;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::topology::display_name;
use nexmap_model::{Id, Point, Rect};
use nexmap_plan::{
    blast::{Target, Tone as Outcome},
    colour::{ColourBy, LinePattern},
};

use super::{
    actions::*,
    canvas::{Canvas, CanvasEvent},
    fields::icon_button,
    ink::Ink,
    scene::{Plane, Scene},
    session::Tool,
    viewport::Viewport,
};
use crate::{
    assets::icon,
    motion::Motion,
    theme::{MONO, Signal},
    tour::marked,
    ui::{Tone, eyebrow},
};

/// An id, icon, name, the tool, and the action that picks it.
type ToolButton = (&'static str, Icon, &'static str, Tool, Box<dyn Action>);

const MAP: (f64, f64) = (172., 108.);

/// A panel that floats, so it has a shadow as well as an edge.
pub fn afloat(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .occlude()
        .bg(theme.popover)
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius_lg)
        .shadow_md()
}

fn rule(cx: &App) -> Div {
    div().w(px(1.)).h(px(18.)).mx_1().bg(cx.theme().border)
}

impl Canvas {
    pub(super) fn floating(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (width, height) = self.window_size();
        let mut out = vec![self.tool_strip(width, cx)];
        if let Some(asking) = self.asking.clone() {
            out.push(
                div()
                    .absolute()
                    .top(px(60.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        afloat(cx)
                            .flex()
                            .items_center()
                            .gap_2()
                            .pl_3()
                            .pr_1()
                            .py_1()
                            .text_sm()
                            .child(div().size(px(6.)).rounded_full().bg(Signal::of(cx).spark))
                            .child(asking)
                            .child(Button::new("stop-asking").ghost().xsmall().label("Cancel").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.asking = None;
                                    cx.notify();
                                }),
                            )),
                    )
                    .into_any_element(),
            );
        }
        // What the drawing asks for comes first.
        if self.asking.is_none() {
            out.extend(self.site_bar(width, cx));
        }
        if self.stress.is_some() {
            out.push(self.stress_bar(cx));
        } else {
            out.extend(self.selection_bar(cx));
        }
        out.push(self.corner(width, height, cx));
        out.extend(self.legend(height, cx));
        out
    }

    fn act(&self, id: &'static str, glyph: Icon, name: &'static str, action: Box<dyn Action>) -> Button {
        let focus = self.focus.clone();
        let run = action.boxed_clone();
        icon_button(id, glyph, name).tooltip_with_action(name, &*action, Some("Canvas")).on_click(
            move |_, window, cx| {
                // The canvas acts, whichever panel had the keyboard.
                focus.focus(window, cx);
                window.dispatch_action(run.boxed_clone(), cx);
            },
        )
    }

    fn tool_strip(&self, width: f64, cx: &mut Context<Self>) -> AnyElement {
        let tool = self.session.read(cx).tool;
        let tools: [ToolButton; 6] = [
            ("select", Icon::Select, "Select", Tool::Select, Box::new(SelectTool)),
            ("lasso", Icon::Lasso, "Lasso", Tool::Lasso, Box::new(LassoTool)),
            ("pan", Icon::Pan, "Move the view", Tool::Pan, Box::new(PanTool)),
            ("connect", Icon::Connect, "Connect", Tool::Connect, Box::new(ConnectTool)),
            ("note", Icon::Note, "Note", Tool::Note, Box::new(NoteTool)),
            ("zone", Icon::Zone, "Zone", Tool::Zone, Box::new(ZoneTool)),
        ];
        let testing = self.is_stress_testing();
        let by = self.colour.as_ref().map(|c| c.by);
        let this = cx.weak_entity();
        let roomy = width > 700.;
        let strip = afloat(cx)
            .id("tools")
            .debug_selector(|| "tools".into())
            .role(Role::Toolbar)
            .aria_label("Tools")
            .flex()
            .items_center()
            .gap_0p5()
            .p_1()
            .children(tools.map(|(id, glyph, name, which, action)| {
                let on = tool == which && !testing;
                let button =
                    self.act(id, glyph, name, action).disabled(testing).when(on, |b| b.primary()).toggled(on);
                match which {
                    Tool::Connect => marked("connect", button).into_any_element(),
                    _ => button.into_any_element(),
                }
            }))
            .child(rule(cx))
            .child(
                self.act("iso", Icon::Isometric, "Isometric view", Box::new(ToggleIsometric))
                    .selected(self.plane == Plane::Iso)
                    .toggled(self.plane == Plane::Iso),
            )
            .child(
                self.act("blueprint", Icon::Blueprint, "Blueprint", Box::new(ToggleBlueprint))
                    .selected(self.blueprint)
                    .toggled(self.blueprint),
            )
            .child(marked(
                "tidy",
                self.act("tidy", Icon::Tidy, "Tidy up", Box::new(TidyUp)).disabled(testing),
            ))
            .when(!self.session.read(cx).document().locations.is_empty(), |el| {
                el.child(self.act("sites", Icon::Location, "Overview of sites", Box::new(ShowSites)))
            })
            .child(
                icon_button("colour-by", Icon::ColourBy, "Colour by")
                    .selected(by.is_some())
                    .when(roomy, |b| b.label(by.map_or("Colour by", ColourBy::label)))
                    .dropdown_menu(move |menu, _, _| {
                        let pick = |choice: Option<ColourBy>| {
                            let this = this.clone();
                            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                let _ = this.update(cx, |_, cx| cx.emit(CanvasEvent::ColourBy(choice)));
                            }
                        };
                        let menu = menu
                            .item(PopupMenuItem::new("Nothing").checked(by.is_none()).on_click(pick(None)));
                        ColourBy::ALL.into_iter().fold(menu.separator(), |menu, choice| {
                            menu.item(
                                PopupMenuItem::new(choice.label())
                                    .checked(by == Some(choice))
                                    .on_click(pick(Some(choice))),
                            )
                        })
                    }),
            )
            .child(rule(cx))
            .child(marked(
                "test",
                self.act("test", Icon::StressTest, "Stress test", Box::new(ToggleStressTest))
                    .when(roomy, |b| b.label("Test"))
                    .when(testing, |b| b.primary())
                    .toggled(testing),
            ));
        div().absolute().top_3().left_0().right_0().flex().justify_center().child(strip).into_any_element()
    }

    fn shows_map(&self, width: f64, height: f64) -> bool {
        // With everything in sight there is nothing a map could add.
        let shown = self.viewport.visible(width, height);
        let out_of_sight = self.scene.bounds.is_some_and(|b| {
            let (left, top) = (shown.x > b.x + 1., shown.y > b.y + 1.);
            let right = shown.x + shown.width < b.x + b.width - 1.;
            left || top || right || shown.y + shown.height < b.y + b.height - 1.
        });
        // What a test says needs the room more.
        let least = if self.stress.is_some() { 800. } else { 520. };
        self.minimap && out_of_sight && height > 340. && width > least
    }

    /// Zoom, and the map of the whole design.
    fn corner(&self, width: f64, height: f64, cx: &mut Context<Self>) -> AnyElement {
        let show_map = self.shows_map(width, height);
        let percent = match self.scale() * 100. {
            tiny if tiny < 0.1 => "<0.1%".to_owned(),
            small if small < 1. => format!("{small:.1}%"),
            scale => format!("{}%", scale.round()),
        };
        let zoom = afloat(cx)
            .id("zoom")
            .debug_selector(|| "zoom".into())
            .role(Role::Toolbar)
            .aria_label("Zoom")
            .flex()
            .items_center()
            .p_0p5()
            .child(self.act("zoom-out", Icon::ZoomOut, "Zoom out", Box::new(ZoomOut)).xsmall())
            .child(
                Button::new("actual")
                    .ghost()
                    .xsmall()
                    .w(px(46.))
                    .font_family(MONO)
                    .label(percent.clone())
                    .accessibility_label(format!("Zoom is {percent}. Show at actual size"))
                    .tooltip("Actual size")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom(1. / this.scale(), cx))),
            )
            .child(self.act("zoom-in", Icon::ZoomIn, "Zoom in", Box::new(ZoomIn)).xsmall())
            .child(self.act("fit", Icon::Fit, "Fit to window", Box::new(Fit)).xsmall())
            .child(
                self.act("map", Icon::Minimap, "Map of the design", Box::new(ToggleMinimap))
                    .xsmall()
                    .selected(self.minimap)
                    .toggled(self.minimap),
            );
        div()
            .absolute()
            .bottom_3()
            .right_3()
            .flex()
            .flex_col()
            .items_end()
            .gap_2()
            .when(show_map, |el| el.child(self.map(cx)))
            .children(self.left_out(cx))
            .child(zoom)
            .into_any_element()
    }

    fn map(&self, cx: &mut Context<Self>) -> Div {
        let scene = self.scene.clone();
        let (width, height) = self.window_size();
        let shown = self.viewport.visible(width, height);
        let whole = scene.bounds.unwrap_or_default().union(&shown);
        let (dots, line, spark) = (cx.theme().muted_foreground, cx.theme().border, Signal::of(cx).spark);
        let selection = self.session.read(cx).selection().clone();
        let place = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let known = place.clone();
        let jump = move |this: &mut Self, at: gpui_kit::Point<Pixels>, cx: &mut Context<Self>| {
            let view = map_view(whole);
            let local = at - place.get().origin;
            let to = view.to_scene(Point { x: local.x.into(), y: local.y.into() });
            let scale = this.viewport.scale;
            this.viewport.offset = Point { x: width / 2. - to.x * scale, y: height / 2. - to.y * scale };
            cx.notify();
        };
        let drag = jump.clone();
        afloat(cx).overflow_hidden().child(
            div()
                .id("minimap")
                .debug_selector(|| "minimap".into())
                .w(px(MAP.0 as f32))
                .h(px(MAP.1 as f32))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.on_map = true;
                        jump(this, event.position, cx);
                    }),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    // What is dragged over it from elsewhere moves nothing.
                    this.on_map &= event.pressed_button == Some(MouseButton::Left);
                    if this.on_map {
                        drag(this, event.position, cx);
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.on_map = false))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.on_map = false))
                .child(
                    canvas(
                        move |bounds, _, _| known.set(bounds),
                        move |bounds, (), window, _| {
                            draw_map(&scene, whole, shown, &selection, bounds, [dots, line, spark], window)
                        },
                    )
                    .size_full(),
                ),
        )
    }

    /// The small bar that appears beside a selection.
    fn selection_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.at_rest() || self.editing.is_some() || self.asking.is_some() {
            return None;
        }
        let session = self.session.read(cx);
        if session.tool != Tool::Select {
            return None;
        }
        let document = session.document();
        let boxes: Vec<&Id> =
            session.selection().iter().filter(|id| !document.links.contains(id.as_str())).collect();
        let area = self.scene.area_of(boxes.iter().copied())?;
        let count = boxes.len();
        let (locked, grouped) = (session.is_locked(), session.is_grouped());
        let bar = afloat(cx)
            .id("selection-bar")
            .debug_selector(|| "selection-bar".into())
            .role(Role::Toolbar)
            .aria_label("Selection")
            .flex()
            .items_center()
            .p_0p5()
            .when(count > 1, |el| {
                let focus = self.focus.clone();
                el.child(icon_button("align", Icon::AlignLeft, "Align").xsmall().dropdown_menu(
                    move |menu, _, _| {
                        let menu = menu
                            .action_context(focus.clone())
                            .menu_with_icon("Left", icon(Icon::AlignLeft), Box::new(AlignLeft))
                            .menu_with_icon("Centre", icon(Icon::AlignCentre), Box::new(AlignCentre))
                            .menu_with_icon("Right", icon(Icon::AlignRight), Box::new(AlignRight))
                            .separator()
                            .menu_with_icon("Top", icon(Icon::AlignTop), Box::new(AlignTop))
                            .menu_with_icon("Middle", icon(Icon::AlignMiddle), Box::new(AlignMiddle))
                            .menu_with_icon("Bottom", icon(Icon::AlignBottom), Box::new(AlignBottom));
                        if count < 3 {
                            return menu;
                        }
                        menu.separator()
                            .menu_with_icon(
                                "Space evenly across",
                                icon(Icon::DistributeHorizontal),
                                Box::new(DistributeAcross),
                            )
                            .menu_with_icon(
                                "Space evenly down",
                                icon(Icon::DistributeVertical),
                                Box::new(DistributeDown),
                            )
                    },
                ))
                .child(self.act("tidy-these", Icon::Tidy, "Tidy these up", Box::new(TidyUp)).xsmall())
            })
            .when(count > 1 && !grouped, |el| {
                el.child(self.act("group", Icon::Group, "Group", Box::new(Group)).xsmall())
            })
            .when(grouped, |el| {
                el.child(self.act("ungroup", Icon::Ungroup, "Ungroup", Box::new(Ungroup)).xsmall())
            })
            .child(self.act("duplicate", Icon::Duplicate, "Duplicate", Box::new(Duplicate)).xsmall())
            .child(
                self.act(
                    "lock",
                    if locked { Icon::Lock } else { Icon::Unlock },
                    if locked { "Unlock" } else { "Lock" },
                    Box::new(ToggleLock),
                )
                .xsmall()
                .selected(locked),
            )
            .child(self.act("delete", Icon::Trash, "Delete", Box::new(Delete)).xsmall().disabled(locked));

        let wide = if count > 1 { 160. } else { 84. };
        let (width, height) = self.window_size();
        let top = self.viewport.to_screen(Point { x: area.x + area.width / 2., y: area.y });
        let bottom = self.viewport.to_screen(Point { x: area.x, y: area.y + area.height });
        // Above the selection, or below it when the tools are in the way.
        let y = if top.y > 104. { top.y - 40. } else { bottom.y + 44. };
        if y > height - 40. || top.x < -wide || top.x > width + wide {
            return None;
        }
        let x = (top.x - wide / 2.).clamp(8., (width - wide - 8.).max(8.));
        Some(div().absolute().left(px(x as f32)).top(px(y.max(56.) as f32)).child(bar).into_any_element())
    }

    /// What an empty design shows: where to begin.
    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let art = if theme.is_dark() { nexmap_art::Theme::Dark } else { nexmap_art::Theme::Light };
        let art = nexmap_art::scene_svg(nexmap_art::Scene::EmptyCanvas, art);
        let art = std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, art.into_bytes()));
        let muted = theme.muted_foreground;
        let gear = nexmap_rack::onto_diagram::waiting(self.session.read(cx).document()).next().is_some();
        let starters =
            ["home", "shop", "small-office", "redundant-office", "campus", "leaf-spine", "hybrid-cloud"];
        let starters =
            nexmap_plan::templates::TEMPLATES.iter().filter(|t| starters.contains(&t.key)).map(|t| {
                Button::new(t.key).outline().xsmall().label(t.name).tooltip(t.description).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let middle = this.middle();
                        this.session.update(cx, |session, cx| {
                            session.edit("Start from a template", cx, |document| {
                                nexmap_plan::templates::insert(document, t.key, middle);
                            })
                        });
                        crate::audio::play(crate::audio::Sound::Place, cx);
                        this.fit(cx);
                    }),
                )
            });
        div().absolute().inset_0().flex().items_center().justify_center().child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1p5()
                .max_w(px(430.))
                .pt(px(36.))
                .child(img(art).w(px(216.)).h(px(144.)))
                .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child("Draw your network"))
                .child(div().text_sm().text_center().text_color(muted).child(
                    "Drag a device here from the library, or double-click anywhere to add one by name.",
                ))
                .child(
                    div().flex().items_center().gap_1().text_sm().text_color(muted).occlude().child(
                        Button::new("welcome-import")
                            .debug_selector(|| "welcome-import".into())
                            .outline()
                            .xsmall()
                            .icon(icon(Icon::Import))
                            .label("Bring in a spreadsheet")
                            .tooltip("A list of devices or cables, a drawing, or what a switch answers")
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(super::actions::Import), cx);
                            }),
                    ),
                )
                .when(gear, |el| {
                    el.child(
                        div().pt_3().occlude().child(
                            Button::new("welcome-gear")
                                .debug_selector(|| "welcome-gear".into())
                                .primary()
                                .small()
                                .icon(icon(Icon::Rack))
                                .label("Put your rack gear on it")
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(Box::new(crate::keys::AddRackGear), cx);
                                }),
                        ),
                    )
                })
                .child(div().pt_4().child(eyebrow("Or start from", cx)))
                .child(
                    div().pt_1().flex().flex_wrap().justify_center().gap_1p5().occlude().children(starters),
                ),
        )
    }

    /// Grips for resizing, and the bends of a selected link.
    pub(super) fn grips(&self, cx: &App) -> Vec<AnyElement> {
        let (page, spark) = (cx.theme().background, Signal::of(cx).spark);
        let grip = |at: Point, round: bool| {
            div()
                .absolute()
                .left(px(at.x as f32 - 4.))
                .top(px(at.y as f32 - 4.))
                .size(px(8.))
                .border_1()
                .border_color(spark)
                .bg(page)
                .when(round, |el| el.rounded_full())
                .into_any_element()
        };
        if self.editing.is_some() {
            return Vec::new();
        }
        if let Some((_, area, stands)) = self.resizable(cx) {
            return Self::GRIPS.into_iter().map(|g| grip(self.grip_at(area, g, stands), false)).collect();
        }
        let bends = self.bends(cx).map(|(_, bends)| bends).unwrap_or_default();
        bends.into_iter().map(|b| grip(self.viewport.to_screen(self.plane.project(b)), true)).collect()
    }

    fn stress_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (width, height) = self.window_size();
        let map = self.shows_map(width, height);
        let Some(stress) = &self.stress else { return div().into_any_element() };
        let document = self.session.read(cx).document().clone();
        let verdict = stress.blast.verdict(&document);
        let tone = match verdict.tone {
            Outcome::Idle => Tone::Info,
            Outcome::Safe => Tone::Good,
            Outcome::Danger => Tone::Bad,
        };
        let name = |id: &Id| document.devices.get(id.as_str()).map(|d| display_name(d).to_owned());
        let target = match &stress.target {
            Target::AnyExit => "any exit".to_owned(),
            Target::Device(id) => name(id).unwrap_or_else(|| "any exit".into()),
        };
        // The ways out come first, then everything else by name.
        const MOST: usize = 200;
        let mut goals: Vec<(Id, String)> =
            stress.exits().filter_map(|id| Some((id.clone(), name(id)?))).collect();
        let ways_out: HashSet<Id> = goals.iter().map(|(id, _)| id.clone()).collect();
        let mut rest: Vec<(Id, String)> = document
            .devices
            .iter()
            .filter(|d| !ways_out.contains(&d.id))
            .map(|d| (d.id.clone(), display_name(d).to_owned()))
            .take(MOST)
            .collect();
        rest.sort_by(|a, b| a.1.cmp(&b.1));
        let split = goals.len();
        goals.extend(rest);
        let (now, this) = (stress.target.clone(), cx.weak_entity());
        let untouched = stress.failed.is_empty();
        let muted = cx.theme().muted_foreground;
        let bar = afloat(cx)
            .id("stress-test")
            .max_w_full()
            .debug_selector(|| "stress-test".into())
            .role(Role::Status)
            .aria_label(format!("{} {}", verdict.sentence, verdict.counts))
            .flex()
            .items_center()
            .gap_3()
            .pl_3()
            .pr_1p5()
            .py_1p5()
            .child(div().size(px(8.)).flex_none().rounded_full().bg(tone.colour(cx)))
            .child(
                div()
                    .min_w_0()
                    .max_w(px(420.))
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(verdict.sentence))
                    .child(div().text_xs().text_color(muted).child(if untouched {
                        "Click a device to fail it. Click it again to bring it back.".to_owned()
                    } else {
                        verdict.counts
                    })),
            )
            .child(rule(cx))
            .child(
                Button::new("reach-to")
                    .ghost()
                    .small()
                    .label(format!("Reach to {target}"))
                    .dropdown_caret(true)
                    .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                        let pick = |target: Target| {
                            let this = this.clone();
                            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                let _ = this.update(cx, |this, cx| {
                                    let motion = Motion::of(cx);
                                    if let Some(stress) = &mut this.stress {
                                        stress.set_target(
                                            target.clone(),
                                            &this.scene,
                                            motion,
                                            cx.background_executor().now(),
                                        );
                                    }
                                    cx.notify();
                                });
                            }
                        };
                        let mut menu = menu.max_h(px(320.)).scrollable(true).item(
                            PopupMenuItem::new("Any exit")
                                .checked(now == Target::AnyExit)
                                .on_click(pick(Target::AnyExit)),
                        );
                        for (i, (id, name)) in goals.iter().enumerate() {
                            if i == 0 || i == split {
                                menu = menu.separator();
                            }
                            let target = Target::Device(id.clone());
                            menu = menu.item(
                                PopupMenuItem::new(name.clone())
                                    .checked(now == target)
                                    .on_click(pick(target)),
                            );
                        }
                        menu
                    }),
            )
            .child(Button::new("restore").ghost().small().label("Restore all").disabled(untouched).on_click(
                cx.listener(|this, _, _, cx| {
                    let motion = Motion::of(cx);
                    if let Some(stress) = &mut this.stress {
                        stress.reset(&this.scene, motion, cx.background_executor().now());
                        crate::audio::play(crate::audio::Sound::Recover, cx);
                    }
                    cx.notify();
                }),
            ))
            .child(
                Button::new("end-test")
                    .primary()
                    .small()
                    .label("Done")
                    .on_click(cx.listener(|this, _, _, cx| this.end_stress_test(cx))),
            );
        div()
            .absolute()
            .bottom(px(52.))
            .left_3()
            // Beside the map, which would lie over its last button.
            .right(px(if map { MAP.0 as f32 + 24. } else { 12. }))
            .flex()
            .justify_center()
            .child(bar)
            .into_any_element()
    }

    /// What the colours mean, with a count for each. Lines can be picked out.
    fn legend(&self, height: f64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.colour.clone()?;
        let theme = cx.theme();
        let (dark, muted, hover, ring) =
            (theme.is_dark() || self.blueprint, theme.muted_foreground, theme.accent, theme.ring);
        let line = |id: SharedString, on: bool, cx: &mut Context<Self>| {
            let (key, pointed) = (id.clone(), id.clone());
            div()
                .id(id)
                .tab_index(0)
                .role(Role::Button)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .h(px(24.))
                .text_xs()
                .cursor_pointer()
                .border_1()
                .border_color(transparent_black())
                .rounded(px(3.))
                .hover(|el| el.bg(hover))
                .focus_visible(|el| el.border_color(ring))
                .when(on, |el| el.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.picks.remove(&key) {
                        this.picks.insert(key.clone());
                    }
                    this.refresh_picks(cx);
                    cx.notify();
                }))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    // Pointing at a line picks it out for as long as the pointer is there.
                    this.pointed = over.then(|| pointed.clone());
                    this.refresh_picks(cx);
                    cx.notify();
                }))
        };
        let count =
            |n: usize| div().ml_auto().pl_3().font_family(MONO).text_color(muted).child(n.to_string());
        let swatch = |ink: Hsla, pattern: LinePattern| {
            div()
                .flex_none()
                .w(px(14.))
                .h(px(10.))
                .rounded(px(2.))
                .border_1()
                .border_color(ink)
                .when(pattern != LinePattern::Solid, |el| el.border_dashed())
                .bg(ink.opacity(if pattern == LinePattern::Dotted { 0.1 } else { 0.35 }))
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        let cables = view.by == ColourBy::Cable;
        let members = if cables { "links" } else { "devices" };
        let counted = |g: &nexmap_plan::colour::Group| if cables { g.links } else { g.devices };
        for g in &view.groups {
            let ink = Ink::from(g.style).on(dark);
            let on = self.picks.contains(g.key.as_str());
            let label = match &g.detail {
                Some(detail) => format!("{} {detail}", g.label),
                None => g.label.clone(),
            };
            rows.push(
                line(g.key.clone().into(), on, cx)
                    .aria_label(format!("{label}, {} {members}", counted(g)))
                    .child(swatch(ink, g.style.line))
                    .child(div().truncate().child(label))
                    .child(count(counted(g)))
                    .into_any_element(),
            );
        }
        if view.ungrouped_devices > 0 {
            rows.push(
                line(NONE.into(), self.picks.contains(NONE), cx)
                    .aria_label(format!("{}, {} devices", view.by.none_label(), view.ungrouped_devices))
                    .text_color(muted)
                    .child(swatch(muted, LinePattern::Dashed))
                    .child(div().truncate().child(view.by.none_label()))
                    .child(count(view.ungrouped_devices))
                    .into_any_element(),
            );
        }
        let empty = view.groups.is_empty();
        let picked = !self.picks.is_empty();
        let body = div()
            .id("legend-lines")
            .px_1()
            .pb_1()
            .max_h(px((height - 170.).clamp(72., 320.) as f32))
            .overflow_y_scroll()
            .children(rows);
        Some(
            div()
                .absolute()
                .left_3()
                .bottom_3()
                .child(
                    afloat(cx)
                        .id("legend")
                        .debug_selector(|| "legend".into())
                        .role(Role::Group)
                        .aria_label("Legend")
                        .w(px(216.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pl_3()
                                .pr_1()
                                .h(px(30.))
                                .child(eyebrow(format!("Coloured by {}", view.by.label()), cx))
                                .child(if picked {
                                    Button::new("clear-picks")
                                        .ghost()
                                        .xsmall()
                                        .label("Show all")
                                        .on_click(cx.listener(|this, _, _, cx| this.clear_picks(cx)))
                                        .into_any_element()
                                } else {
                                    icon_button("stop-colouring", Icon::Close, "Stop colouring")
                                        .xsmall()
                                        .on_click(
                                            cx.listener(|_, _, _, cx| cx.emit(CanvasEvent::ColourBy(None))),
                                        )
                                        .into_any_element()
                                }),
                        )
                        .when(empty, |el| {
                            el.child(
                                div().px_3().pb_2().text_xs().text_color(muted).child(view.by.empty_hint()),
                            )
                        })
                        .child(body),
                )
                .into_any_element(),
        )
    }

    pub fn clear_picks(&mut self, cx: &mut Context<Self>) {
        self.picks.clear();
        self.refresh_picks(cx);
        cx.notify();
    }

    /// Works out what the picked legend lines keep bright.
    pub(super) fn refresh_picks(&mut self, cx: &App) {
        let Some(view) = &self.colour else {
            self.picks.clear();
            self.picked = None;
            return;
        };
        let known: HashSet<&str> = view.groups.iter().map(|g| g.key.as_str()).chain([NONE]).collect();
        self.picks.retain(|k| known.contains(k.as_ref()));
        let alone = self.pointed.iter().filter(|k| known.contains(k.as_ref()) && self.picks.is_empty());
        let keys: HashSet<String> = self.picks.iter().chain(alone).map(|k| k.to_string()).collect();
        self.picked = (!keys.is_empty()).then(|| {
            let document = self.session.read(cx).document();
            view.members(document, &keys, keys.contains(NONE)).into()
        });
    }
}

/// The legend line for devices in no group.
const NONE: &str = "none";

fn map_view(whole: Rect) -> Viewport {
    const EDGE: f64 = 8.;
    let scale = ((MAP.0 - 2. * EDGE) / whole.width.max(1.)).min((MAP.1 - 2. * EDGE) / whole.height.max(1.));
    let c = whole.center();
    Viewport { scale, offset: Point { x: MAP.0 / 2. - c.x * scale, y: MAP.1 / 2. - c.y * scale } }
}

fn draw_map(
    scene: &Scene,
    whole: Rect,
    shown: Rect,
    selection: &HashSet<Id>,
    bounds: Bounds<Pixels>,
    [dots, line, spark]: [Hsla; 3],
    window: &mut Window,
) {
    let view = map_view(whole);
    let place = |r: Rect| {
        let at = view.to_screen(Point { x: r.x, y: r.y });
        Bounds {
            origin: bounds.origin + point(px(at.x as f32), px(at.y as f32)),
            size: size(px((r.width * view.scale) as f32), px((r.height * view.scale) as f32)),
        }
    };
    for zone in &scene.zones {
        window.paint_quad(fill(place(zone.area), line));
    }
    // On a big design many devices fall on the same dot, which is drawn once.
    // Thousands of dots need no finer grid than their own size.
    let step = if scene.nodes.len() > 1500 { 3. } else { 2. };
    let across = (MAP.0 / step) as usize + 2;
    let mut drawn = vec![false; across * ((MAP.1 / step) as usize + 2)];
    let side = ((34. * view.scale) as f32).clamp(1.5, 7.);
    for node in &scene.nodes {
        let c = view.to_screen(node.tile.center());
        let chosen = !selection.is_empty() && selection.contains(&node.id);
        let cell = (c.y / step).max(0.) as usize * across + ((c.x / step).max(0.) as usize).min(across - 1);
        let first = drawn.get_mut(cell).is_none_or(|d| !std::mem::replace(d, true));
        if !first && !chosen {
            continue;
        }
        let at = bounds.origin + point(px(c.x as f32), px(c.y as f32));
        let dot = Bounds::centered_at(at, size(px(side), px(side)));
        window.paint_quad(fill(dot, if chosen { spark } else { dots.opacity(0.8) }).corner_radii(px(1.)));
    }
    let frame = place(shown).intersect(&bounds);
    window.paint_quad(fill(frame, spark.opacity(0.07)));
    window.paint_quad(outline(frame, spark, BorderStyle::Solid));
}
