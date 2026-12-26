//! Telling cables apart: how each kind is drawn, which kinds show, and the key that says
//! what is what.

use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::fit::cable::Family;
use nexmap_model::{Id, Point, RackCable, Rect};
use nexmap_rack::{
    Feed,
    cable_look::{Plug, Stripe, form},
    faceplate::Material,
    joining::{Colours, Mark},
};

use super::{
    bits::{key, tool},
    paint::{Pen, readable, style},
    palette::{Palette, hex},
    view::RackDesigner,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::{MONO, Signal},
    ui::eyebrow,
};

/// How a kind of cable shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Full,
    Faint,
    Hidden,
}

impl Shown {
    fn next(self) -> Self {
        match self {
            Self::Full => Self::Faint,
            Self::Faint => Self::Hidden,
            Self::Hidden => Self::Full,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Full => "shown",
            Self::Faint => "faint",
            Self::Hidden => "hidden",
        }
    }
}

/// Which kinds show, and whether each has the colour of its kind instead of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kinds {
    shown: BTreeMap<Family, Shown>,
    pub by_kind: Option<Colours>,
}

impl Kinds {
    pub fn of(&self, family: Family) -> Shown {
        self.shown.get(&family).copied().unwrap_or_default()
    }

    /// Whether every kind shows in full.
    pub fn is_plain(&self) -> bool {
        self.shown.values().all(|s| *s == Shown::Full)
    }

    /// The colour of a cable: its own, or that of its kind.
    pub fn colour(&self, cable: &RackCable, mark: &Mark, c: &Palette) -> Hsla {
        let own = match &self.by_kind {
            Some(colours) => colours.get(mark.colour).map_or(cable.color.as_str(), String::as_str),
            None => cable.color.as_str(),
        };
        readable(hex(own).unwrap_or(c.muted), c)
    }
}

/// What a cable is that nothing is known of yet, just after it was made.
pub const UNKNOWN: Mark = Mark { family: Family::Unknown, colour: "unknown", feed: None };

pub type Marks = HashMap<Id, Mark>;

/// The colour of a stripe on a cable of this colour.
pub fn stripe_colour(stripe: &Stripe, colour: Hsla) -> Hsla {
    let mut out = colour;
    out.l = if stripe.light {
        (colour.l + 0.3).min(0.95)
    } else {
        // A dark cable has a light line instead: it has to be seen.
        if colour.l > 0.3 { colour.l - 0.26 } else { colour.l + 0.3 }
    };
    out
}

/// Draws the plug at an end, along the way the cable leaves it. `width` is that of a patch
/// cable, in pixels.
pub(super) fn plug(
    pen: &mut Pen,
    at: Point,
    towards: Point,
    mark: &Mark,
    width: f32,
    colour: Hsla,
    c: &Palette,
) {
    let from = pen.at(at);
    let to = pen.at(towards);
    let (dx, dy) = (f32::from(to.x - from.x), f32::from(to.y - from.y));
    // Up, down or to a side: cables leave a port straight.
    let upright = dy.abs() >= dx.abs();
    let way = if upright {
        if dy >= 0. { 1. } else { -1. }
    } else if dx >= 0. {
        1.
    } else {
        -1.
    };
    let metal = c.material(Material::Cage);
    // A box that starts so far along the cable and is so long, so far across and so wide.
    let area = |start: f32, long: f32, across: f32, wide: f32| {
        let (a, b) = (start * way, (start + long) * way);
        let (low, high) = (a.min(b), a.max(b));
        let corners = if upright {
            (point(px(across - wide / 2.), px(low)), point(px(across + wide / 2.), px(high)))
        } else {
            (point(px(low), px(across - wide / 2.)), point(px(high), px(across + wide / 2.)))
        };
        Bounds::from_corners(from + corners.0, from + corners.1)
    };
    let w = width;
    let mut draw = |bounds: Bounds<Pixels>, colour: Hsla, radius: f32| {
        pen.window.paint_quad(fill(bounds, colour).corner_radii(px(radius)));
    };
    let mut clear = colour;
    clear.l = (clear.l + 0.18).min(0.9);
    let edge = c.deep.opacity(0.75);
    match form(mark.family).plug {
        Plug::Plain => draw(area(-(w + 2.) / 2., w + 2., 0., w + 2.), colour, 1.5),
        Plug::Latch => {
            draw(area(-1.3 * w, 3. * w, 0., 2.4 * w), edge, 1.);
            draw(area(-1.3 * w + 0.6, 3. * w - 1.2, 0., 2.4 * w - 1.2), clear, 0.8);
            draw(area(-0.4 * w, 1.6 * w, 0., 0.6 * w), colour, 0.);
        }
        Plug::Twin => {
            for side in [-0.75 * w, 0.75 * w] {
                draw(area(-1.2 * w, 3. * w, side, 1.2 * w), edge, 0.8);
                draw(area(-1.2 * w + 0.5, 3. * w - 1., side, 1.2 * w - 1.), clear, 0.5);
            }
        }
        Plug::Metal => {
            draw(area(-1.2 * w, 4.6 * w, 0., 2.7 * w), edge, 1.);
            draw(area(-1.2 * w + 0.6, 4.6 * w - 1.2, 0., 2.7 * w - 1.2), metal, 0.6);
            draw(area(2. * w, 1. * w, 0., 2.7 * w - 1.2), colour, 0.);
        }
        Plug::Flat => {
            draw(area(-1.2 * w, 4. * w, 0., 5. * w), edge, 1.2);
            draw(area(-1.2 * w + 0.6, 4. * w - 1.2, 0., 5. * w - 1.2), metal, 0.8);
            draw(area(1.4 * w, 0.8 * w, 0., 5. * w - 1.2), colour, 0.);
        }
        Plug::Block => {
            draw(area(-1.6 * w, 4. * w, 0., 3.6 * w), edge, 1.8);
            draw(area(-1.6 * w + 0.7, 4. * w - 1.4, 0., 3.6 * w - 1.4), colour, 1.4);
            if let Some(feed) = mark.feed {
                let middle = area(-1.6 * w, 4. * w, 0., 3.6 * w).center();
                let ink = if colour.l > 0.55 { black() } else { white() };
                let size = 2.7 * w;
                if size >= 6.5 {
                    let text = super::paint::Style {
                        mono: true,
                        weight: FontWeight::BOLD,
                        align: TextAlign::Center,
                        ..style(size, ink)
                    };
                    pen.text(if feed == Feed::A { "A" } else { "B" }, middle, text);
                } else {
                    // Too small for a letter: one line for A and two for B.
                    let lines: &[f32] = if feed == Feed::A { &[0.] } else { &[-0.6, 0.6] };
                    for at in lines {
                        draw_on(pen, area(0.1 * w + at * w, 0.5 * w, 0., 2.6 * w), ink);
                    }
                }
            }
        }
        Plug::Round => {
            draw(area(-1.4 * w, 2.8 * w, 0., 2.8 * w), edge, 1.4 * w);
            draw(area(-1.4 * w + 0.7, 2.8 * w - 1.4, 0., 2.8 * w - 1.4), metal, 1.4 * w);
            draw(area(-0.4 * w, 0.8 * w, 0., 0.8 * w), colour, 0.4 * w);
        }
    }
}

fn draw_on(pen: &mut Pen, area: Bounds<Pixels>, colour: Hsla) {
    pen.window.paint_quad(fill(area, colour));
}

/// A short piece of a cable of one kind, for the key and for lists.
pub fn sample(mark: Mark, colour: Hsla, cx: &App) -> impl IntoElement + use<> {
    let c = Palette::of(cx);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let middle = f64::from(bounds.size.height) / 2.;
            let wide = f64::from(bounds.size.width);
            let view = crate::editor::Viewport { offset: Point::default(), scale: 1. };
            let mut pen = Pen { bounds, view, window, cx };
            let (a, b) = (Point { x: 6., y: middle }, Point { x: wide - 6., y: middle });
            let look = form(mark.family);
            let width = 2.6 * look.width as f32;
            let line = |from: f64, to: f64, aside: f64, share: f64| Rect {
                x: from,
                y: middle + aside * f64::from(width) / 2. - f64::from(width) * share / 2.,
                width: to - from,
                height: f64::from(width) * share,
            };
            let body = pen.rect(line(a.x, b.x, 0., 1.));
            pen.quad(body, colour);
            for stripe in look.stripes {
                let ink = stripe_colour(stripe, colour);
                let (long, gap) = stripe.dash.map_or((wide, 0.), |(l, g)| (l * 2.6, g * 2.6));
                let mut x = a.x;
                while x < b.x {
                    let area = pen.rect(line(x, (x + long).min(b.x), stripe.aside, stripe.share));
                    pen.quad(area, ink);
                    x += (long + gap).max(1.);
                }
            }
            plug(&mut pen, a, b, &mark, 2.6, colour, &c);
            plug(&mut pen, b, a, &mark, 2.6, colour, &c);
        },
    )
    .w(px(44.))
    .h(px(16.))
    .flex_none()
}

/// The width of the key.
const KEY_WIDTH: f32 = 216.;
/// How far from the left edge the racks start beside it: the key with air on both sides, and
/// the numbers of the units.
pub const KEY_BESIDE: f64 = KEY_WIDTH as f64 + 12. + 34.;

impl RackDesigner {
    /// Whether the key of the cables is on the drawing.
    pub(in crate::rack) fn key_shows(&self) -> bool {
        self.cables && self.kinds_open
    }

    pub(super) fn kinds(&self) -> Rc<Kinds> {
        self.kinds.clone()
    }

    fn change_kinds(&mut self, change: impl FnOnce(&mut Kinds), cx: &mut Context<Self>) {
        let mut kinds = (*self.kinds).clone();
        change(&mut kinds);
        self.kinds = Rc::new(kinds);
        self.hover = None;
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    /// Opens or closes the key of the kinds of cable. Without cables on the drawing there is
    /// nothing to tell apart, so they are shown.
    pub fn open_kinds(&mut self, open: bool, cx: &mut Context<Self>) {
        self.kinds_open = open;
        self.cables |= open;
        self.make_way(cx);
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    /// Shows a kind of cable in full, faintly or not at all.
    pub fn show_kind(&mut self, family: Family, shown: Shown, cx: &mut Context<Self>) {
        self.change_kinds(
            |k| {
                k.shown.insert(family, shown);
            },
            cx,
        );
    }

    /// How a kind shows now.
    pub fn kind_shown(&self, family: Family) -> Shown {
        self.kinds.of(family)
    }

    /// Shows one kind and hides the others, or everything again if it is alone already.
    pub fn only_kind(&mut self, family: Family, cx: &mut Context<Self>) {
        let alone = Family::ALL.iter().all(|f| (self.kinds.of(*f) == Shown::Hidden) == (*f != family));
        self.change_kinds(
            |k| {
                k.shown.clear();
                if !alone {
                    let others = Family::ALL.into_iter().filter(|f| *f != family);
                    k.shown.extend(others.map(|f| (f, Shown::Hidden)));
                }
            },
            cx,
        );
    }

    /// Gives every cable on the drawing the colour of its kind, or its own again. The design
    /// does not change.
    pub fn colour_cables_by_kind(&mut self, on: bool, cx: &mut Context<Self>) {
        crate::settings::change(cx, |s| s.cables_by_kind = on);
        audio::play(Sound::Toggle, cx);
    }

    /// Takes over what the settings say about the colours of cables.
    pub(super) fn sync_kinds(&mut self, cx: &mut Context<Self>) {
        let wanted = crate::settings::with(cx, |s| s.cables_by_kind.then(|| s.cable_colours()));
        if self.kinds.by_kind != wanted {
            self.kinds = Rc::new(Kinds { by_kind: wanted, ..(*self.kinds).clone() });
            cx.notify();
        }
    }

    /// What a cable is, as far as it has been worked out.
    pub(super) fn mark(&self, cable: &Id) -> Mark {
        self.work.as_ref().and_then(|w| w.marks.get(cable).copied()).unwrap_or(UNKNOWN)
    }

    /// The kinds that are in view, with how many cables each has.
    pub fn kinds_in_view(&self) -> Vec<(Family, usize)> {
        self.count_kinds().into_iter().map(|(family, (count, _))| (family, count)).collect()
    }

    /// The same with the first cable of each, whose colour the key shows.
    fn count_kinds(&self) -> BTreeMap<Family, (usize, Id)> {
        let mut count = BTreeMap::new();
        let Some(work) = &self.work else { return count };
        let sees = |cable: &RackCable| {
            [&cable.a_end, &cable.b_end].into_iter().any(|end| {
                let device = self.floor.device(&end.device_id);
                let rack = device.and_then(|d| self.floor.place_of(d.rack_id.as_ref()?));
                rack.is_some_and(|rack| super::paint::shows(&self.floor, self.only(), self.focused(), rack))
            })
        };
        for path in work.paths.iter().filter(|p| self.space.on || p.sides.contains(&self.side)) {
            let Some(cable) = self.document().rack_cables.get(path.cable.as_str()) else { continue };
            if sees(cable) {
                let family = work.marks.get(&path.cable).map_or(Family::Unknown, |m| m.family);
                count.entry(family).or_insert_with(|| (0, cable.id.clone())).0 += 1;
            }
        }
        count
    }

    /// The key: every kind in view with a piece of it, and what a press does.
    pub(super) fn render_kinds(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.key_shows() {
            return None;
        }
        let kinds = self.count_kinds();
        let theme = cx.theme();
        let (border, popover, muted, hover) =
            (theme.border, theme.popover, theme.muted_foreground, theme.muted);
        let spark = Signal::of(cx).spark;
        let c = Palette::of(cx);
        let by_kind = self.kinds.by_kind.is_some();
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(eyebrow("Cables", cx)))
            .when(!self.kinds.is_plain(), |el| {
                el.child(
                    Button::new("rack-kinds-all")
                        .debug_selector(|| "rack-kinds-all".into())
                        .ghost()
                        .xsmall()
                        .label("Show all")
                        .on_click(cx.listener(|this, _, _, cx| this.change_kinds(|k| k.shown.clear(), cx))),
                )
            })
            .child(tool("rack-kinds-close", Icon::Close, "Close the key", false).xsmall().on_click(
                cx.listener(|this, _, _, cx| {
                    this.open_kinds(false, cx);
                }),
            ));
        let rows = kinds.iter().map(|(&family, &(count, ref first))| {
            let shown = self.kinds.of(family);
            let example =
                Mark { family, colour: family.key(), feed: (family == Family::Power).then_some(Feed::A) };
            let cable = self.document().rack_cables.get(first.as_str());
            let colour = match cable {
                Some(cable) => self.kinds.colour(cable, &self.mark(first), &c),
                None => c.muted,
            };
            let eye = if shown == Shown::Hidden { Icon::Hide } else { Icon::Show };
            let next = shown.next();
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id(key("rack-kind-line", family.key()))
                        .debug_selector(move || format!("rack-kind-line-{}", family.key()))
                        .role(Role::Button)
                        .aria_label(format!(
                            "{}, {count}, {}. Show only these",
                            family.label(),
                            shown.words()
                        ))
                        .tab_index(0)
                        .cursor_pointer()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_1()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(transparent_black())
                        .hover(|el| el.bg(hover))
                        .focus_visible(|el| el.border_color(spark))
                        .text_xs()
                        .when(shown != Shown::Full, |el| {
                            el.opacity(if shown == Shown::Faint { 0.7 } else { 0.45 })
                        })
                        .child(sample(example, colour, cx))
                        .child(
                            div()
                                .w(px(10.))
                                .flex_none()
                                .font_family(MONO)
                                .text_size(px(10.))
                                .text_color(muted)
                                .child(family.sign()),
                        )
                        .child(div().min_w_0().truncate().child(family.label()))
                        .child(
                            div()
                                .ml_auto()
                                .pl_2()
                                .font_family(MONO)
                                .text_color(muted)
                                .child(count.to_string()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.only_kind(family, cx))),
                )
                .child(
                    div().when(shown == Shown::Faint, |el| el.opacity(0.5)).child(
                        Button::new(key("rack-kind-eye", family.key()))
                            .debug_selector(move || format!("rack-kind-eye-{}", family.key()))
                            .ghost()
                            .xsmall()
                            .icon(icon(eye))
                            .tooltip(format!("Now {}. Press to have them {}", shown.words(), next.words()))
                            .accessibility_label(format!("{}: {}", family.label(), shown.words()))
                            .on_click(cx.listener(move |this, _, _, cx| this.show_kind(family, next, cx))),
                    ),
                )
        });
        let empty = kinds.is_empty().then(|| {
            div().text_xs().text_color(muted).child(format!(
                "No cable shows on the {} here.",
                if self.side == nexmap_rack::Side::Front { "front" } else { "rear" }
            ))
        });
        Some(
            div()
                .debug_selector(|| "rack-kinds".into())
                .w(px(KEY_WIDTH))
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded(px(5.))
                .border_1()
                .border_color(border)
                .bg(popover)
                .occlude()
                .relative()
                .child(crate::tour::mark("rack-kinds"))
                .child(head)
                .children(rows)
                .children(empty)
                .child(
                    div().pt_1().border_t_1().border_color(border).child(
                        Button::new("rack-kinds-colour")
                            .debug_selector(|| "rack-kinds-colour".into())
                            .ghost()
                            .xsmall()
                            .label(if by_kind { "Show their own colours" } else { "Colour by kind" })
                            .tooltip("Only on the drawing. The cables keep the colours they have")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.colour_cables_by_kind(!by_kind, cx);
                            })),
                    ),
                ),
        )
    }
}
