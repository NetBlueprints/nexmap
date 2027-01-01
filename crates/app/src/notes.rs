//! Where the short notes stand: "Saved", "was not saved", "Open a file" and the like. They
//! lie along the lower edge, and so do the buttons of a window. While a window is open the
//! notes keep to a strip of their own under it, and the window ends above that.

use std::cell::Cell;

use gpui_kit::{
    component::{Theme, WindowExt as _, button::Button, notification::Notification},
    *,
};

/// Who has something to say, from the lower edge up.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// The app, through the kit.
    App,
    /// Files going out and coming in.
    Files,
    /// The screen the window is on.
    Screen,
}

/// Between the notes, and between them and what is next to them.
const GAP: Pixels = px(12.);
/// Where the app's own notes stand while no window is open: clear of the buttons along the
/// top, and of the tabs along the bottom.
const ABOVE_TABS: Pixels = px(76.);
const WIDTH: Pixels = px(382.);
/// Wider in the strip, where height is what is short.
const WIDTH_BELOW: Pixels = px(600.);
/// What a note takes until it has been drawn once.
const GUESS: Pixels = px(72.);

#[derive(Default)]
struct Strip {
    /// Who says something now.
    said: [bool; 3],
    /// How tall each was when it was last drawn.
    tall: [Option<Pixels>; 3],
    /// The tallest of each in the drawing that is going on. While one goes and the next
    /// comes there may be two.
    seen: [Pixels; 3],
    /// A window has been drawn since the last time the shell began to draw.
    open: Cell<bool>,
    /// The same, of the time before.
    was: bool,
}

impl Global for Strip {}

impl Strip {
    fn upto(&self, end: usize) -> Pixels {
        (0..end).filter(|i| self.said[*i]).fold(px(0.), |sum, i| sum + self.tall[i].unwrap_or(GUESS) + GAP)
    }
}

/// Shows a note of the app. Every one goes through here, so that its height is known.
pub fn tell(note: Notification, window: &mut Window, cx: &mut App) {
    window.push_notification(note.content(|_, _, _| words().into_any_element()), cx);
}

/// The same for a note that stays until somebody has read it, with a button that takes it away. The
/// kit's own cross shows only while the mouse is over it.
pub fn tell_until_read(note: Notification, window: &mut Window, cx: &mut App) {
    let note = note.autohide(false).action(|_, _, cx| {
        Button::new("note-read")
            .debug_selector(|| "note-read".into())
            .label("OK")
            .on_click(cx.listener(|note, _, window, cx| note.dismiss(window, cx)))
    });
    tell(note, window, cx);
}

/// The same for a note that is more than words: `inside` is all that it says.
pub(crate) fn tell_more(
    note: Notification,
    inside: impl Fn(&mut App) -> AnyElement + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let whole = move |_: &mut Notification, _: &mut Window, cx: &mut Context<Notification>| {
        div().relative().child(inside(cx)).child(words()).into_any_element()
    };
    window.push_notification(note.content(whole), cx);
}

/// How often something has been asked of the design, such as what stops without a device.
#[derive(Default)]
pub(crate) struct Asked(usize);

impl Global for Asked {}

/// Something is asked of the design. What was only good to know makes room for the answer.
pub(crate) fn asked(cx: &mut App) {
    cx.default_global::<Asked>().0 += 1;
}

/// Begins a new drawing of the main window.
pub(crate) fn begin(files: bool, window: &mut Window, cx: &mut App) {
    let app = window.root::<component::Root>().flatten().is_some() && !window.notifications(cx).is_empty();
    let strip = cx.default_global::<Strip>();
    strip.said = [app, files, false];
    strip.seen = [px(0.); 3];
    strip.open.set(false);
}

/// Says that the screen has a note of its own to put under its window.
pub(crate) fn on_screen(says: bool, cx: &mut App) {
    cx.default_global::<Strip>().said[Whose::Screen as usize] = says;
}

/// The height a window leaves free under it.
pub fn strip(cx: &App) -> Pixels {
    cx.try_global::<Strip>().map_or(px(0.), |strip| match strip.upto(3) {
        none if none == px(0.) => none,
        some => some + GAP,
    })
}

/// How far from the lower edge a note stands while a window is open.
pub(crate) fn place(whose: Whose, cx: &App) -> Pixels {
    GAP + cx.try_global::<Strip>().map_or(px(0.), |strip| strip.upto(whose as usize))
}

/// What a window over the window stands in. Its own size leaves the strip free.
pub fn window_ground(cx: &App) -> Div {
    if let Some(strip) = cx.try_global::<Strip>() {
        strip.open.set(true);
    }
    div().absolute().inset_0().occlude().pb(strip(cx))
}

/// Whether a window has been drawn this time.
pub fn has_window(cx: &App) -> bool {
    cx.try_global::<Strip>().is_some_and(|strip| strip.open.get())
}

/// Moves the app's notes to where they belong, and says whether a window has just opened.
/// Called when all windows have been drawn.
pub(crate) fn settle(open: bool, cx: &mut App) -> bool {
    let strip = cx.default_global::<Strip>();
    let was = std::mem::replace(&mut strip.was, open);
    let kit = &Theme::global(cx).notification;
    let (bottom, width, most) = if open { (GAP, WIDTH_BELOW, 1) } else { (ABOVE_TABS, WIDTH, 10) };
    if kit.margins.bottom != bottom || kit.width != width {
        let kit = &mut Theme::global_mut(cx).notification;
        (kit.margins.bottom, kit.width, kit.max_items) = (bottom, width, most);
    }
    open && !was
}

/// Put into a note, it tells how tall that is.
pub(crate) fn measured(whose: Whose) -> impl IntoElement {
    let edges = px(2.);
    measure(whose, move |inside| inside + edges)
}

/// The same for the words of one of the app's notes, which stand inside its edges.
fn words() -> impl IntoElement {
    let measured = measure(Whose::App, |words| words.max(px(30.)) + px(30.));
    div().debug_selector(|| "app-note".into()).absolute().size_full().child(measured)
}

fn measure(whose: Whose, whole: impl Fn(Pixels) -> Pixels + 'static) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let tall = whole(bounds.size.height).ceil();
            let at = whose as usize;
            if !cx.try_global::<Strip>().is_some_and(|strip| strip.was) {
                return;
            }
            let strip = cx.global_mut::<Strip>();
            strip.seen[at] = strip.seen[at].max(tall);
            window.defer(cx, move |window, cx| {
                let strip = cx.global::<Strip>();
                if strip.tall[at] != Some(strip.seen[at]) {
                    let strip = cx.global_mut::<Strip>();
                    strip.tall[at] = Some(strip.seen[at]);
                    window.refresh();
                }
            });
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}
