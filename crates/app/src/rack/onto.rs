//! Putting rack gear on the network diagram: the word that some of it is missing,
//! and the window that shows what would be added.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Document, Id, Point, Rect};
use nexmap_rack::onto_diagram::{DiagramPlan, Moved, plan};

use super::bits::tool;
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{Event, Session},
    keys::AddRackGear,
    overlay::{self, Dismissed},
    theme::{MONO, Signal},
    ui::eyebrow,
};

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// "3 devices and 1 link"
fn both(devices: usize, links: usize) -> String {
    match (devices, links) {
        (0, links) => count(links, "link"),
        (devices, 0) => count(devices, "device"),
        _ => format!("{} and {}", count(devices, "device"), count(links, "link")),
    }
}

/// Says that the racks hold gear or cabling the diagram lacks. Both designers show
/// one. Closing it hides it until there is more.
pub struct Offer {
    session: Entity<Session>,
    /// Shown beside the racks, where nobody needs telling what gear is meant.
    in_racks: bool,
    /// Devices, and runs between devices that are drawn already.
    found: (usize, usize),
    hidden: Option<(usize, usize)>,
    thinking: Task<()>,
    _events: Subscription,
}

impl Offer {
    pub fn new(session: Entity<Session>, in_racks: bool, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&session, |this, _, event: &Event, cx| {
            if *event == Event::Edited {
                this.look(cx);
            }
        });
        let mut this = Self {
            session,
            in_racks,
            found: (0, 0),
            hidden: None,
            thinking: Task::ready(()),
            _events: events,
        };
        this.look(cx);
        this
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document().clone();
        if document.racks.is_empty() {
            self.thinking = Task::ready(());
            self.found = (0, 0);
            return;
        }
        let plan = cx.background_spawn(async move { plan(&document) });
        self.thinking = cx.spawn(async move |this, cx| {
            let plan = plan.await;
            let _ = this.update(cx, |this, cx| {
                let found = (plan.places.len(), plan.between.len());
                if this.found != found {
                    this.found = found;
                    cx.notify();
                }
            });
        });
    }

    /// What it offers to add: devices, and connections between drawn ones.
    pub fn offered(&self) -> Option<(usize, usize)> {
        let (devices, links) = self.found;
        let more = self.hidden.is_none_or(|(d, l)| devices > d || links > l);
        (devices + links > 0 && more).then_some(self.found)
    }
}

impl Render for Offer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((devices, links)) = self.offered() else { return div().max_w_full() };
        let theme = cx.theme();
        let text = if self.in_racks {
            format!("{} not on the diagram", both(devices, links))
        } else {
            format!("{} in the racks, not on the diagram", both(devices, links))
        };
        div().max_w_full().child(
            div()
                .max_w_full()
                .id("rack-offer")
                .debug_selector(|| "rack-offer".into())
                .role(Role::Region)
                .aria_label(text.clone())
                .occlude()
                .flex()
                .items_center()
                .gap_2p5()
                .pl_3()
                .pr_1()
                .py_1()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .text_sm()
                .child(icon(Icon::Topology).size(px(15.)).flex_none().text_color(theme.muted_foreground))
                .child(div().min_w_0().truncate().child(text))
                .child(
                    Button::new("rack-offer-show")
                        .outline()
                        .xsmall()
                        .label("Preview")
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(AddRackGear), cx)),
                )
                .child(tool("rack-offer-hide", Icon::Close, "Hide this", false).xsmall().on_click(
                    cx.listener(|this, _, _, cx| {
                        this.hidden = Some(this.found);
                        cx.notify();
                    }),
                )),
        )
    }
}

/// The devices and connections that were added.
pub struct Added(pub Vec<Id>);

/// Shows what would be added, beside what is drawn, before anything changes.
pub struct AddToDiagram {
    session: Entity<Session>,
    document: Document,
    plan: Option<Rc<DiagramPlan>>,
    /// Draw the runs between devices that are on the diagram already.
    with_between: bool,
    focus: FocusHandle,
    _thinking: Task<()>,
}

impl EventEmitter<Dismissed> for AddToDiagram {}
impl EventEmitter<Added> for AddToDiagram {}

impl Focusable for AddToDiagram {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AddToDiagram {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let document = session.read(cx).document().clone();
        let from = document.clone();
        let planned = cx.background_spawn(async move { plan(&from) });
        let thinking = cx.spawn(async move |this, cx| {
            let planned = planned.await;
            let _ = this.update(cx, |this: &mut Self, cx| {
                this.plan = Some(Rc::new(planned));
                cx.notify();
            });
        });
        Self {
            session,
            document,
            plan: None,
            with_between: true,
            focus: cx.focus_handle(),
            _thinking: thinking,
        }
    }

    /// What pressing the button would do now.
    fn chosen(&self) -> Option<DiagramPlan> {
        let mut plan = self.plan.as_deref()?.clone();
        if !self.with_between {
            plan.between.clear();
        }
        Some(plan)
    }

    /// Makes the change as one step.
    pub fn add(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.chosen().filter(|p| !p.is_empty()) else { return };
        let label = "Add rack gear to the diagram";
        let mut came = (0, 0);
        let done = self.session.update(cx, |session, cx| {
            session.edit(label, cx, |document| {
                came = plan.apply(document);
            })
        });
        // A rule may have taken it back, and the session has said which.
        if done {
            audio::play(Sound::Place, cx);
            let ids: Vec<Id> = if plan.places.is_empty() {
                plan.between.iter().flat_map(|l| [l.source_id.clone(), l.target_id.clone()]).collect()
            } else {
                plan.places.iter().map(|(id, _)| id.clone()).collect()
            };
            self.session.update(cx, |session, cx| session.notice(plan.summary(came), cx));
            cx.emit(Added(ids));
        } else {
            cx.emit(Dismissed);
        }
    }

    fn list(&self, plan: &DiagramPlan, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let device = |id: &Id| self.document.devices.get(id.as_str());
        let name = |id: &Id| device(id).map_or("A missing device".into(), |d| d.name.clone());
        let line = || div().flex().items_center().gap_2().py_1().text_sm();
        const MOST: usize = 200;
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when(!plan.places.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .child(eyebrow(format!("Devices · {}", plan.places.len()), cx))
                        .children(plan.places.iter().take(MOST).filter_map(|(id, _)| {
                            let device = device(id)?;
                            let glyph = Icon::from_slug(device.device_type.as_str()).unwrap_or(Icon::Generic);
                            Some(
                                line()
                                    .child(icon(glyph).size(px(14.)).flex_none().text_color(muted))
                                    .child(div().min_w_0().truncate().child(device.name.clone())),
                            )
                        })),
                )
            })
            .when(!plan.moves.is_empty(), |el| {
                let goes = |m: &Moved| {
                    let link = self.document.links.get(m.link.as_str())?;
                    let old = link.far_end(&m.stays.device_id)?;
                    Some(format!(
                        "{}: from {} to {}",
                        name(&m.stays.device_id),
                        name(old),
                        name(&m.to.device_id)
                    ))
                };
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .child(eyebrow(
                            format!("Links that move with their cables · {}", plan.moves.len()),
                            cx,
                        ))
                        .children(
                            plan.moves
                                .iter()
                                .take(MOST)
                                .filter_map(goes)
                                .map(|words| line().text_xs().child(div().min_w_0().truncate().child(words))),
                        ),
                )
            })
            .when(!plan.links.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .child(eyebrow(format!("Joined as cabled · {}", plan.links.len()), cx))
                        .children(plan.links.iter().take(MOST).map(|l| {
                            line().text_xs().child(div().min_w_0().truncate().child(format!(
                                "{} to {}",
                                name(&l.source_id),
                                name(&l.target_id)
                            )))
                        })),
                )
            })
    }
}

/// What the button does: "Add 1 device and move 5 links".
pub fn to_do(plan: &DiagramPlan) -> String {
    let (devices, links) = (plan.places.len(), plan.links.len() + plan.between.len());
    let added = format!("Add {}", both(devices, links));
    match plan.moves.len() {
        0 => added,
        moves if devices + links == 0 => format!("Move {}", count(moves, "link")),
        moves if devices > 0 && links > 0 => format!("{added}, and move {moves}"),
        moves => format!("{added} and move {}", count(moves, "link")),
    }
}

/// Where everything stands in the picture.
struct Sketch {
    drawn: Vec<Rect>,
    new: Vec<(Rect, SharedString)>,
    lines: Vec<(Point, Point, bool)>,
}

impl Sketch {
    fn new(document: &Document, plan: &DiagramPlan) -> Self {
        let places: std::collections::HashMap<&Id, Point> =
            plan.places.iter().map(|(id, at)| (id, *at)).collect();
        let area = |id: &Id| {
            let device = document.devices.get(id.as_str())?;
            let bounds = device.bounds();
            match places.get(id) {
                Some(at) => Some(Rect { x: at.x, y: at.y, ..bounds }),
                None => (!nexmap_rack::gear::is_parked(device)).then_some(bounds),
            }
        };
        let line = |link: &nexmap_model::Link, new: bool| {
            Some((area(&link.source_id)?.center(), area(&link.target_id)?.center(), new))
        };
        let goes = |l: &&nexmap_model::Link| plan.moves.iter().any(|m| m.link == l.id);
        let old = document.links.iter().filter(|l| !goes(l)).filter_map(|l| line(l, false));
        let added = plan.links.iter().chain(&plan.between).filter_map(|l| line(l, true));
        let along = plan.moves.iter().filter_map(|m| {
            Some((area(&m.stays.device_id)?.center(), area(&m.to.device_id)?.center(), true))
        });
        let (mut drawn, mut new) = (Vec::new(), Vec::new());
        for device in document.devices.iter() {
            let Some(area) = area(&device.id) else { continue };
            if places.contains_key(&device.id) {
                new.push((area, device.name.clone().into()));
            } else {
                drawn.push(area);
            }
        }
        // Past this many, a small picture holds no more.
        Self { drawn, new, lines: old.chain(added).chain(along).take(6000).collect() }
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let all = self.drawn.iter().chain(self.new.iter().map(|(r, _)| r)).copied();
        let Some(area) = all.reduce(|a, b| a.union(&b)) else { return };
        let (muted, spark, page) = (cx.theme().muted_foreground, Signal::of(cx).spark, cx.theme().background);
        let room = bounds.inset(px(22.));
        let (wide, tall) = (f64::from(room.size.width), f64::from(room.size.height));
        let scale = (wide / area.width.max(1.)).min(tall / area.height.max(1.)).min(0.9);
        let (left, top) = ((wide - area.width * scale) / 2., (tall - area.height * scale) / 2.);
        let at = |p: Point| {
            room.origin
                + point(px(((p.x - area.x) * scale + left) as f32), px(((p.y - area.y) * scale + top) as f32))
        };
        for new in [false, true] {
            let mut path = PathBuilder::stroke(px(if new { 1.5 } else { 1. }));
            let mut any = false;
            for (from, to, _) in self.lines.iter().filter(|l| l.2 == new) {
                path.move_to(at(*from));
                path.line_to(at(*to));
                any = true;
            }
            if any && let Ok(path) = path.build() {
                window.paint_path(path, if new { spark } else { muted.opacity(0.45) });
            }
        }
        let boxed = |r: &Rect| {
            let side = |v: f64| px((v * scale).max(5.) as f32);
            Bounds::centered_at(at(r.center()), size(side(r.width), side(r.height)))
        };
        for r in &self.drawn {
            let shape = fill(boxed(r), page).corner_radii(px(2.));
            window.paint_quad(shape.border_widths(px(1.)).border_color(muted.opacity(0.6)));
        }
        for (r, name) in &self.new {
            let area = boxed(r);
            window.paint_quad(fill(area, page).corner_radii(px(2.)));
            let shape = fill(area, spark.opacity(0.16)).corner_radii(px(2.));
            window.paint_quad(shape.border_widths(px(1.5)).border_color(spark));
            // Names only where there is room to read them.
            if scale * 160. < 62. {
                continue;
            }
            let short: String = name.chars().filter(|c| !c.is_control()).take(16).collect();
            let run = TextRun {
                len: short.len(),
                font: font(MONO),
                color: cx.theme().foreground,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(short.into(), px(10.), &[run], None);
            let origin = point(area.center().x - line.width / 2., area.bottom() + px(3.));
            // A name that cannot be drawn is not worth failing a frame over.
            let _ = line.paint(origin, px(13.), TextAlign::Left, None, window, cx);
        }
    }
}

impl Render for AddToDiagram {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let plan = self.chosen();
        let between = self.plan.as_ref().map_or(0, |p| p.between.len());
        let nothing = plan.as_ref().is_none_or(DiagramPlan::is_empty);
        let body = match &plan {
            None => div().p_6().text_sm().text_color(muted).child("Working it out…").into_any_element(),
            Some(_) if nothing && between == 0 => div()
                .p_6()
                .text_sm()
                .child("Everything in your racks that belongs on the diagram is on it.")
                .into_any_element(),
            Some(plan) => {
                let sketch = Sketch::new(&self.document, plan);
                let key = |new: bool, words: &'static str| {
                    let colour = if new { Signal::of(cx).spark } else { muted };
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_xs()
                        .text_color(muted)
                        .child(
                            div()
                                .size(px(8.))
                                .rounded(px(2.))
                                .border_1()
                                .border_color(colour)
                                .when(new, |el| el.bg(colour.opacity(0.25))),
                        )
                        .child(words)
                };
                div()
                    .flex()
                    .size_full()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, (), window, cx| {
                                        sketch.paint(bounds, window, cx);
                                    },
                                )
                                .size_full(),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left_3()
                                    .top_3()
                                    .flex()
                                    .gap_4()
                                    .child(key(true, "Added"))
                                    .when(
                                        self.document
                                            .devices
                                            .iter()
                                            .any(|d| !nexmap_rack::gear::is_parked(d)),
                                        |el| el.child(key(false, "There already")),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("onto-list")
                            .w(px(236.))
                            .flex_none()
                            .h_full()
                            .overflow_y_scroll()
                            .border_l_1()
                            .border_color(border)
                            .p_4()
                            .child(self.list(plan, cx)),
                    )
                    .into_any_element()
            }
        };
        let words = match &plan {
            Some(plan) if !nothing => to_do(plan),
            _ => "Add".into(),
        };
        let tall = (f32::from(overlay::space(window, cx).height) - 32.).min(620.);
        let card = overlay::card("onto-diagram", "Add rack gear to the diagram", cx)
            .w(px(900.))
            .h(px(tall))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap_4()
                    .px_5()
                    .py_4()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Add rack gear to the diagram"),
                            )
                            .child(div().text_sm().text_color(muted).child(
                                "Joined the way it is cabled. No device already drawn moves. Power strips, patch panels and cable managers stay in the rack.",
                            )),
                    )
                    .child(
                        tool("onto-close", Icon::Close, "Close", false)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    ),
            )
            .child(div().flex_1().min_h_0().child(body))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px_5()
                    .py_3()
                    .border_t_1()
                    .border_color(border)
                    .when(between > 0, |el| {
                        el.child(
                            Checkbox::new("onto-between")
                                .checked(self.with_between)
                                .label(format!(
                                    "Also draw {} between devices that are there already",
                                    count(between, "link")
                                ))
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    this.with_between = *on;
                                    cx.notify();
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("onto-cancel")
                            .outline()
                            .label("Cancel")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    )
                    .child(
                        Button::new("onto-add")
                            .primary()
                            .label(words)
                            .disabled(nothing)
                            .on_click(cx.listener(|this, _, _, cx| this.add(cx))),
                    ),
            );
        overlay::veil("onto-diagram-trap", card, &self.focus, cx)
    }
}
