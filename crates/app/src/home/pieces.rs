//! Parts this screen repeats, drawn to the design kit.

use std::time::Duration;

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, button::Button, kbd::Kbd, tooltip::Tooltip},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Cmd, Icon, MARK_SIZE, SCENE_SIZE, Scene, mark};
use nexmap_library::{Priority, Status};
use nexmap_model::Id;

use crate::{
    assets::icon,
    theme::{MONO, Signal},
    ui::{Tone, eyebrow},
};

/// The kit's chart colours, light then dark. Tags take theirs from here.
pub const SERIES: [(u32, u32); 8] = [
    (0x2a78d6, 0x3987e5),
    (0xeb6834, 0xd95926),
    (0x1baf7a, 0x199e70),
    (0xeda100, 0xc98500),
    (0xe87ba4, 0xd55181),
    (0x008300, 0x23a023),
    (0x6250d6, 0x9085e9),
    (0xe34948, 0xe66767),
];

/// How a series colour is stored with a tag.
pub fn series_word(index: usize) -> String {
    format!("#{:06x}", SERIES[index % SERIES.len()].0)
}

/// A tag's colour, moved to its dark twin when it is one of ours.
pub fn tag_colour(text: &str, cx: &App) -> Hsla {
    let number =
        text.strip_prefix('#').filter(|t| t.len() == 6).and_then(|t| u32::from_str_radix(t, 16).ok());
    match number {
        Some(n) => {
            let ours = SERIES.iter().find(|(light, _)| *light == n);
            rgb(ours.filter(|_| cx.theme().is_dark()).map_or(n, |(_, dark)| *dark)).into()
        }
        None => cx.theme().muted_foreground,
    }
}

/// An element id made of a word and an object's id.
pub fn key(word: &str, id: &Id) -> SharedString {
    format!("{word}-{id}").into()
}

pub fn status_tone(status: Status) -> Tone {
    match status {
        Status::Idea | Status::Archived => Tone::Neutral,
        Status::Designing => Tone::Info,
        Status::InReview => Tone::Warning,
        Status::Building => Tone::Fair,
        Status::Live => Tone::Good,
    }
}

pub fn status_badge(status: Status, cx: &App) -> Div {
    crate::ui::badge(status_tone(status), status.label(), cx)
}

pub fn priority_tone(priority: Priority) -> Tone {
    match priority {
        Priority::Urgent => Tone::Bad,
        Priority::High => Tone::Warning,
        Priority::Normal | Priority::Low => Tone::Neutral,
    }
}

/// A flat panel, a touch lighter than the page in the dark.
pub fn panel(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .rounded(cx.theme().radius)
}

/// The ring round whatever the keyboard is on.
pub fn focus_ring(style: StyleRefinement, cx: &App) -> StyleRefinement {
    style.border_color(cx.theme().ring)
}

pub fn dot(colour: Hsla, side: f32) -> Div {
    div().flex_none().size(px(side)).rounded_full().bg(colour)
}

/// A line of quiet supporting words.
pub fn quiet(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_xs().text_color(cx.theme().muted_foreground).child(text.into())
}

/// Numbers, dates and names of files.
pub fn mono(text: impl Into<SharedString>) -> Div {
    div().font_family(MONO).text_xs().child(text.into())
}

/// The kit's compact action: a verb, and an arrow when it leads somewhere.
pub fn go(id: impl Into<ElementId>, label: &'static str) -> Button {
    use gpui_kit::component::button::ButtonVariants as _;
    Button::new(id)
        .primary()
        .h(px(30.))
        .px_2p5()
        .accessibility_label(label)
        .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(label))
        .child(icon(Icon::ArrowRight).size(px(13.)))
}

/// A button that is only an icon. Its label is read out and shown on hover.
pub fn icon_button(id: impl Into<ElementId>, glyph: Icon, label: impl Into<SharedString>) -> Button {
    use gpui_kit::component::button::ButtonVariants as _;
    Button::new(id).ghost().small().size(px(26.)).icon(icon(glyph).size(px(15.))).tooltip(label)
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// A shortcut, drawn as its keys. `secondary` is named for this computer.
pub fn keys(stroke: &str, cx: &App) -> Div {
    let os = if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else if cfg!(target_os = "windows") {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    };
    let key = Keystroke::parse_with_os(stroke, os).map_or_else(|_| stroke.to_owned(), |k| Kbd::format(&k));
    div()
        .flex_none()
        .px_1p5()
        .py_0p5()
        .border_1()
        .border_color(cx.theme().input)
        .rounded(px(3.))
        .font_family(MONO)
        .text_size(px(10.))
        .text_color(cx.theme().muted_foreground)
        .child(key)
}

/// An icon in a small frame, with a dot at its corner for how things stand.
pub fn framed(glyph: Icon, side: f32, tone: Option<Tone>, cx: &App) -> Div {
    let frame = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .child(icon(glyph).size(px((side * 0.46).round())));
    // The dot is beside the frame, not in it, or the frame's edge would cross it.
    div().relative().flex_none().size(px(side)).child(frame).when_some(tone, |el, tone| {
        let colour = tone.colour(cx);
        el.child(
            div()
                .absolute()
                .top(px(-6.))
                .right(px(-6.))
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(cx.theme().popover)
                .child(div().absolute().inset_0().rounded_full().bg(colour.opacity(0.3)))
                .child(dot(colour, 8.)),
        )
    })
}

/// Signal bars for a share of a whole, 0 to 1.
pub fn bars(share: f32, tone: Tone, cx: &App) -> Div {
    let lit = (share.clamp(0., 1.) * 5.).ceil() as usize;
    div().flex().items_end().gap(px(2.)).children((0..5).map(|i| {
        div().w(px(4.)).h(px(6. + i as f32 * 3.)).rounded(px(1.)).bg(if i < lit {
            tone.colour(cx)
        } else {
            cx.theme().border
        })
    }))
}

/// How much is done, as a hairline that fills.
pub fn progress(share: f32, cx: &App) -> Div {
    let colour = if share >= 1. { Signal::of(cx).good } else { cx.theme().foreground };
    div()
        .h(px(4.))
        .rounded(px(2.))
        .bg(cx.theme().border)
        .child(div().h_full().rounded(px(2.)).bg(colour).w(relative(share.clamp(0., 1.))))
}

/// The round tick on a task.
pub fn tick(id: SharedString, title: &str, done: bool, cx: &App) -> Stateful<Div> {
    let (ink, good) = (cx.theme().muted_foreground, Signal::of(cx).good);
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .role(gpui_kit::Role::CheckBox)
        .aria_label(format!("Done: {title}"))
        .aria_toggled(if done { Toggled::True } else { Toggled::False })
        .tab_index(0)
        .flex_none()
        .size(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(if done { good } else { ink.opacity(0.7) })
        .when(done, |el| el.bg(good).text_color(cx.theme().popover))
        .when(!done, |el| el.text_color(good.opacity(0.)).hover(|s| s.border_color(good).text_color(good)))
        .focus_visible(|s| focus_ring(s, cx))
        .child(icon(Icon::Check).size(px(12.)))
}

/// The square tick that selects a project.
pub fn select_box(on: bool, cx: &App) -> Div {
    div()
        .size(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .when(on, |el| {
            el.bg(cx.theme().primary)
                .border_color(cx.theme().primary)
                .text_color(cx.theme().primary_foreground)
                .child(icon(Icon::Check).size(px(12.)))
        })
        .when(!on, |el| el.bg(cx.theme().popover).border_color(cx.theme().input))
}

/// A row of choices where one is always chosen.
pub fn segments(cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .p(px(2.))
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted)
}

/// One of the choices in [`segments`].
pub fn segment(id: &'static str, label: impl Into<SharedString>, chosen: bool, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(gpui_kit::Role::RadioButton)
        .aria_label(label)
        .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
        .tab_index(0)
        .h(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .rounded(px(3.))
        .border_1()
        .border_color(cx.theme().muted.opacity(0.))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .map(|el| {
            if chosen {
                el.bg(if cx.theme().is_dark() { rgb(0x333333).into() } else { cx.theme().popover })
                    .border_color(cx.theme().border)
                    .text_color(cx.theme().foreground)
            } else {
                el.text_color(cx.theme().muted_foreground).hover(|s| s.text_color(cx.theme().foreground))
            }
        })
        .focus_visible(|s| focus_ring(s, cx))
}

/// A long list with a scrollbar over its edge.
pub fn scrolls(list: UniformList, handle: &UniformListScrollHandle) -> Div {
    use gpui_kit::component::scroll::ScrollableElement as _;
    div().relative().size_full().child(list.track_scroll(handle).size_full()).vertical_scrollbar(handle)
}

/// A placeholder in the shape of what is coming.
pub fn ghost(width: DefiniteLength, height: f32, cx: &App) -> impl IntoElement {
    div().w(width).h(px(height)).rounded(px(3.)).bg(cx.theme().muted_foreground.opacity(0.16)).with_animation(
        "waiting",
        Animation::new(Duration::from_millis(1600)).repeat().with_easing(bounce(ease_in_out)),
        |el, t| el.opacity(1. - t * 0.5),
    )
}

/// Slows into place, as the kit's arrivals do.
pub fn arrive(t: f32) -> f32 {
    1. - (1. - t).powi(4)
}

/// The top of a page: its name, a line about it, and what can be done.
pub fn header(
    name: &'static str,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    actions: impl IntoElement,
    cx: &App,
) -> Div {
    let title = title.into();
    let (ink, spark, edge) = (cx.theme().foreground, Signal::of(cx).spark, cx.theme().border);
    div()
        .relative()
        .flex_none()
        .h(px(91.))
        .px_6()
        .flex()
        .items_center()
        .gap_4()
        .bg(cx.theme().background)
        .border_b_1()
        .border_color(edge)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .id("page-title")
                        .role(gpui_kit::Role::Heading)
                        .aria_label(title.clone())
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(title),
                )
                .child(div().text_sm().text_color(cx.theme().muted_foreground).truncate().child(hint.into())),
        )
        .child(actions)
        // The signature line: traced in from the left whenever the page changes.
        .child(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .h(px(1.))
                .child(div().absolute().left_0().top_0().bottom_0().w(relative(0.45)).bg(linear_gradient(
                    90.,
                    linear_color_stop(ink.opacity(0.8), 0.),
                    linear_color_stop(spark, 1.),
                )))
                .child(div().absolute().right_0().top_0().bottom_0().w(relative(0.55)).bg(linear_gradient(
                    90.,
                    linear_color_stop(spark, 0.),
                    linear_color_stop(spark.opacity(0.), 1.),
                )))
                .with_animation(
                    SharedString::from(format!("trace-{name}")),
                    Animation::new(Duration::from_millis(900)).with_easing(ease_in_out),
                    |el, t| el.w(relative(t * 0.85)),
                ),
        )
}

/// The dots behind everything, fading out down the page.
pub fn dot_grid(cx: &App) -> impl IntoElement {
    let ink = cx.theme().foreground.opacity(if cx.theme().is_dark() { 0.2 } else { 0.24 });
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            const STEP: f32 = 22.;
            let (columns, rows) =
                (f32::from(bounds.size.width) / STEP, (f32::from(bounds.size.height) / STEP).min(24.));
            for row in 0..rows as usize {
                let colour = ink.opacity(1. - row as f32 / 24.);
                for column in 0..columns as usize {
                    let at = bounds.origin + point(px(9. + column as f32 * STEP), px(9. + row as f32 * STEP));
                    window.paint_quad(fill(Bounds::new(at, size(px(1.), px(1.))), colour));
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// Names a section, with whatever sits beside its name.
pub fn section(title: &'static str, cx: &App) -> Div {
    div().h(px(22.)).flex().items_center().gap_3().child(eyebrow(title, cx))
}

/// What a page shows when it has nothing else: a drawing, what is so, and what to do.
pub fn nothing(scene: Scene, title: impl Into<SharedString>, hint: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .text_center()
        .p_6()
        .child(drawing(scene, 168., cx))
        .child(div().mt_3().font_weight(FontWeight::SEMIBOLD).child(title.into()))
        .child(
            div().mt_1().max_w(px(420.)).text_sm().text_color(cx.theme().muted_foreground).child(hint.into()),
        )
}

struct Pen {
    origin: Point<Pixels>,
    scale: f32,
}

impl Pen {
    fn at(&self, [x, y]: [f32; 2]) -> Point<Pixels> {
        self.origin + point(px(x * self.scale), px(y * self.scale))
    }

    fn follow(&self, mut to: PathBuilder, path: &nexmap_art::Path) -> Option<Path> {
        for command in &path.cmds {
            match *command {
                Cmd::Move(p) => to.move_to(self.at(p)),
                Cmd::Line(p) => to.line_to(self.at(p)),
                Cmd::Quad(c, p) => to.curve_to(self.at(p), self.at(c)),
                Cmd::Cubic(a, b, p) => to.cubic_bezier_to(self.at(p), self.at(a), self.at(b)),
                Cmd::Arc { radii: [x, y], rotation, large, sweep, to: end } => to.arc_to(
                    point(px(x * self.scale), px(y * self.scale)),
                    px(rotation),
                    large,
                    sweep,
                    self.at(end),
                ),
                Cmd::Close => to.close(),
            }
        }
        to.build().ok()
    }
}

/// One of the kit's scenes, in the theme's inks.
pub fn drawing(scene: Scene, width: f32, cx: &App) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let spark = if scene == Scene::AllClear { Signal::of(cx).good } else { Signal::of(cx).spark };
    let paper = cx.theme().popover;
    let scale = width / SCENE_SIZE[0];
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let pen = Pen { origin: bounds.origin, scale };
            for shape in scene.shapes() {
                let style = shape.role.style();
                let colour = match shape.role {
                    nexmap_art::Role::Mark | nexmap_art::Role::Paper => paper,
                    _ if style.accent => spark.opacity(style.opacity),
                    _ => muted.opacity(style.opacity),
                };
                let builder = if style.stroke > 0. {
                    let builder = PathBuilder::stroke(px((style.stroke * scale).max(1.)));
                    match style.dash {
                        Some(dash) => builder.dash_array(&dash.map(|d| px(d * scale))),
                        None => builder,
                    }
                } else {
                    PathBuilder::fill()
                };
                if let Some(path) = pen.follow(builder, &shape.path) {
                    window.paint_path(path, colour);
                }
            }
        },
    )
    .w(px(width))
    .h(px(SCENE_SIZE[1] * scale))
}

/// The NexMap mark on its tile.
pub fn mark_tile(side: f32, cx: &App) -> impl IntoElement {
    let (ink, paper) = (cx.theme().primary, cx.theme().primary_foreground);
    let spark = Hsla::from(rgb(if cx.theme().is_dark() { 0x2563eb } else { 0x4d8dff }));
    div().flex_none().size(px(side)).rounded(px(side * 0.19)).bg(ink).child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let mark = mark();
                let pen = Pen { origin: bounds.origin, scale: side / MARK_SIZE };
                let stroke = PathStyle::Stroke(StrokeOptions {
                    line_width: mark.stroke * pen.scale,
                    line_join: LineJoin::Round,
                    line_cap: LineCap::Round,
                    ..Default::default()
                });
                let builder = PathBuilder::stroke(px(mark.stroke * pen.scale)).with_style(stroke);
                if let Some(path) = pen.follow(builder, &mark.trace) {
                    window.paint_path(path, paper);
                }
                for node in mark.nodes {
                    let r = px(node.r * pen.scale);
                    let area = Bounds::new(pen.at(node.center) - point(r, r), size(r * 2., r * 2.));
                    window.paint_quad(fill(area, if node.accent { spark } else { paper }).corner_radii(r));
                }
            },
        )
        .size_full(),
    )
}

/// Sizes everything inside it as the design kit does, on a 16px root. The app's
/// text is 14px, and gpui-kit takes its root size from that.
pub struct KitScale(pub AnyElement);

const ROOT: Option<Pixels> = Some(px(16.));

impl Element for KitScale {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.with_rem_size(ROOT, |window| self.0.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(ROOT, |window| {
            self.0.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(ROOT, |window| self.0.paint(window, cx));
    }
}
