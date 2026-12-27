//! Where the window was, and where to put it now.

use std::{fs, path::Path, time::Duration};

use gpui_kit::{
    App, Bounds, Context, Decorations, Global, Pixels, Size, Tiling, Window, WindowBounds, point, px, size,
};
use nexmap_library::Library;
use serde_json::{Value, json};

use crate::store::Store;

/// Where it is kept in the library.
const WINDOW: &str = "window";
pub const USUAL: (f32, f32) = (1280., 820.);
pub const LEAST: (f32, f32) = (880., 600.);
/// Moving a window tells of every step. This long after the last is soon enough.
const QUIET: Duration = Duration::from_millis(400);
/// A window that no longer fills its screen has the size it goes back to by then.
const SETTLED: Duration = Duration::from_millis(80);
/// How much of the top edge has to show for the window to be taken hold of.
const GRIP: (f32, f32) = (160., 24.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Window,
    Maximised,
    FullScreen,
}

/// How far a second window is from the first, to the right and down.
const STEP: f32 = 28.;
/// This many windows are told apart. More than that start over.
const MOST: usize = 8;

/// How many windows of the app were open before this one. Each has its own number for as
/// long as it lives, and a later one takes the first that is free.
pub struct Turn {
    before: usize,
    /// Locked until this process ends, however it ends.
    _held: Option<fs::File>,
}

impl Global for Turn {}

impl Turn {
    /// `data` is the app's own folder. Where nothing can be locked, every window is the first.
    pub fn take(data: &Path) -> Self {
        let folder = data.join("locks");
        for before in 0..MOST {
            let path = folder.join(format!("window-{}", before + 1));
            let Ok(file) = fs::OpenOptions::new().create(true).truncate(false).write(true).open(path) else {
                break;
            };
            match file.try_lock() {
                Ok(()) => return Self { before, _held: Some(file) },
                Err(fs::TryLockError::WouldBlock) => {}
                Err(_) => break,
            }
        }
        Self { before: 0, _held: None }
    }

    /// Moves a window clear of those before it, a little to the right and down. What would
    /// then be off the screen is taken off its size.
    pub fn beside(&self, bounds: WindowBounds, screen: Option<&Screen>) -> WindowBounds {
        if self.before == 0 || screen.is_some_and(Screen::is_cramped) {
            return bounds;
        }
        let was = bounds.get_bounds();
        let step = px(STEP * self.before as f32);
        let origin = was.origin + point(step, step);
        let Some(Screen { area, .. }) = screen else {
            return WindowBounds::Windowed(Bounds::new(origin, was.size));
        };
        let least = size(px(LEAST.0), px(LEAST.1)).min(&area.size);
        let last = area.bottom_right() - point(least.width, least.height);
        let mut origin = origin.min(&last).max(&area.origin);
        if origin == was.origin {
            // The first is in the far corner, so there is room on the other side only.
            origin = (was.origin - point(step, step)).max(&area.origin);
        }
        let room = area.bottom_right() - origin;
        let size = was.size.min(&size(room.x, room.y)).max(&least);
        WindowBounds::Windowed(Bounds::new(origin, size))
    }
}

/// How the window stood when it was last moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Its place and size when it does not fill the screen.
    pub bounds: Bounds<Pixels>,
    pub mode: Mode,
    /// The screen it was on, by the name the system keeps for it.
    pub screen: Option<String>,
}

/// A screen there is now.
#[derive(Clone, Debug)]
pub struct Screen {
    pub name: Option<String>,
    /// All of it but the parts the system keeps for itself, measured the way
    /// windows are.
    pub area: Bounds<Pixels>,
    /// How large a window can be there with all of it in view.
    pub room: Size<Pixels>,
}

impl Screen {
    /// Whether a window that needs the least it can do with has to fill it.
    fn is_cramped(&self) -> bool {
        self.room.width < px(LEAST.0) || self.room.height < px(LEAST.1)
    }
}

impl Place {
    /// Reads a stored place. Nothing in it is trusted: it may be from another
    /// computer, or damaged.
    pub fn read(value: &Value) -> Option<Self> {
        let number =
            |key: &str, low: f32, high: f32| Some(value[key].as_f64()?.clamp(low.into(), high.into()) as f32);
        let (x, y) = (number("x", -1e5, 1e5)?, number("y", -1e5, 1e5)?);
        let (width, height) = (number("width", LEAST.0, 2e4)?, number("height", LEAST.1, 2e4)?);
        let mode = match value["mode"].as_str() {
            Some("maximised") => Mode::Maximised,
            Some("full screen") => Mode::FullScreen,
            _ => Mode::Window,
        };
        let screen = value["screen"].as_str().map(str::to_owned);
        let bounds = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
        Some(Self { bounds, mode, screen })
    }

    pub fn write(&self) -> Value {
        let Bounds { origin, size } = self.bounds;
        json!({
            "x": f32::from(origin.x),
            "y": f32::from(origin.y),
            "width": f32::from(size.width),
            "height": f32::from(size.height),
            "mode": match self.mode {
                Mode::Window => "window",
                Mode::Maximised => "maximised",
                Mode::FullScreen => "full screen",
            },
            "screen": self.screen,
        })
    }

    fn of(window: &Window, cx: &App) -> Self {
        let bounds = window.window_bounds();
        let mode = match bounds {
            WindowBounds::Windowed(_) if window.is_maximized() => Mode::Maximised,
            WindowBounds::Windowed(_) => Mode::Window,
            WindowBounds::Maximized(_) => Mode::Maximised,
            WindowBounds::Fullscreen(_) => Mode::FullScreen,
        };
        let screen = window.display(cx).and_then(|d| d.uuid().ok()).map(|id| id.to_string());
        Self { bounds: bounds.get_bounds(), mode, screen }
    }

    /// Where to put the window, and on which screen, given the screens there are. It
    /// goes back where it was if enough of it would show, and into the middle of the
    /// first screen if not.
    pub fn restore(place: Option<&Self>, screens: &[Screen]) -> (WindowBounds, Option<usize>) {
        let wanted = place.map_or(size(px(USUAL.0), px(USUAL.1)), |p| p.bounds.size);
        let shows = |place: &Self, screen: &Screen| {
            let top = Bounds::new(place.bounds.origin, size(place.bounds.size.width, px(GRIP.1)));
            let seen = top.intersect(&screen.area);
            seen.size.width >= px(GRIP.0) && seen.size.height >= px(GRIP.1 / 2.)
        };
        let back = place.and_then(|place| {
            let same =
                screens.iter().position(|s| s.name.is_some() && s.name == place.screen && shows(place, s));
            // Another screen may stand where that one did.
            let other = || screens.iter().position(|s| shows(place, s));
            same.or_else(other).map(|i| (i, place.bounds.origin))
        });
        // A place there is no memory of is one where nothing of the window is covered.
        let fitted =
            |screen: &Screen| wanted.min(if place.is_some() { &screen.area.size } else { &screen.room });
        let (bounds, screen) = match (back, screens.first()) {
            (Some((i, origin)), _) => {
                let (size, area) = (fitted(&screens[i]), screens[i].area);
                // One that had to shrink is put where all of it shows, with its buttons.
                let origin = if size == wanted {
                    origin
                } else {
                    let last = area.bottom_right() - point(size.width, size.height);
                    origin.min(&last).max(&area.origin)
                };
                (Bounds::new(origin, size), Some(i))
            }
            (None, Some(first)) => {
                let (size, middle) = (fitted(first), first.area.center());
                let corner = point(middle.x - size.width / 2., middle.y - size.height / 2.);
                (Bounds::new(corner, size), Some(0))
            }
            (None, None) => (Bounds::new(point(px(0.), px(0.)), wanted), None),
        };
        // Smaller than this, buttons would be out of reach, and all of a small screen is little.
        let cramped = screen.and_then(|i| screens.get(i)).is_some_and(Screen::is_cramped);
        let bounds = match place.map(|p| p.mode) {
            Some(Mode::Maximised) => WindowBounds::Maximized(bounds),
            _ if cramped => WindowBounds::Maximized(bounds),
            // Starting in full screen, perhaps from a talk weeks ago, would only surprise.
            _ => WindowBounds::Windowed(bounds),
        };
        (bounds, screen)
    }
}

/// The edges the system has put the window along, as with the Windows key and an arrow.
fn tiling(window: &Window) -> Option<Tiling> {
    match window.window_decorations() {
        Decorations::Client { tiling } if tiling.is_tiled() && !window.is_maximized() => Some(tiling),
        _ => None,
    }
}

/// The size of a window along some edges of a screen, of which `whole` is what a window can
/// fill: half of it, or a quarter in a corner. On a side that is free it has its shadow. With
/// every edge taken, nobody says how large its place is.
fn share(whole: Size<Pixels>, tiling: Tiling, shadow: Pixels) -> Option<Size<Pixels>> {
    let one = |whole: Pixels, low: bool, high: bool| match (low, high) {
        (true, true) => whole,
        (false, false) => whole + shadow * 2.,
        _ => (whole / 2.).floor() + shadow,
    };
    let Tiling { top, left, right, bottom } = tiling;
    let some = top != bottom || left != right;
    some.then(|| size(one(whole.width, left, right), one(whole.height, top, bottom)))
}

/// How much of a screen the system may keep for itself without saying so, as Wayland does.
const KEPT: (f32, f32) = (80., 48.);

/// The size for a window that no longer fills its screen, if the one it had before is too
/// large for it: the screen may have another scale by now, or be another one. Its corner is
/// the system's choice, so there is room left for the buttons on the other side.
fn smaller(was: Size<Pixels>, screen: Size<Pixels>) -> Option<Size<Pixels>> {
    let one = |was: Pixels, screen: Pixels, kept: f32, least: f32| {
        if was > screen - px(kept) { (screen * 0.8).max(px(least).min(screen)).floor() } else { was }
    };
    let size =
        size(one(was.width, screen.width, KEPT.0, LEAST.0), one(was.height, screen.height, KEPT.1, LEAST.1));
    (size != was && screen.width > px(0.) && screen.height > px(0.)).then_some(size)
}

/// The least size of a window that suits every screen. At twice the scale a common screen
/// is less high than the interface would like, and the window has to fit all the same: one
/// that may not be as small as the room there is would hang over the edge when it fills it.
pub fn least(screens: &[Screen]) -> Size<Pixels> {
    screens.iter().fold(size(px(LEAST.0), px(LEAST.1)), |least, screen| least.min(&screen.room))
}

/// The screens there are, the main one first.
pub fn screens(cx: &App) -> Vec<(Screen, gpui_kit::DisplayId)> {
    let main = cx.primary_display().map(|d| d.id());
    #[cfg(target_os = "linux")]
    let known = crate::outputs::sizes();
    #[cfg(not(target_os = "linux"))]
    let known = std::collections::HashMap::<String, Size<Pixels>>::new();
    let mut all: Vec<_> = cx
        .displays()
        .into_iter()
        .map(|display| {
            let mut area = display.visible_bounds();
            // macOS measures a window from the corner of the screen it is on.
            if cfg!(target_os = "macos") {
                area.origin -= display.bounds().origin;
            }
            let name = display.uuid().ok().map(|id| id.to_string());
            if let Some(size) = name.as_ref().and_then(|name| known.get(name)) {
                area.size = *size;
            }
            // Linux does not say what is behind its bars.
            let kept = if cfg!(target_os = "linux") { size(px(KEPT.0), px(KEPT.1)) } else { Size::default() };
            (Screen { name, room: area.size - kept, area }, display.id())
        })
        .collect();
    all.sort_by_key(|(_, id)| Some(*id) != main);
    all
}

pub fn read(library: &Library) -> Option<Place> {
    library.setting(WINDOW).ok().flatten().as_ref().and_then(Place::read)
}

/// Remembers where the window is from now on, whenever it comes to rest.
pub fn watch<T: 'static>(window: &mut Window, cx: &mut Context<T>) {
    if cfg!(target_os = "linux") {
        let mut filled = window.is_maximized();
        let mut whole = filled.then(|| window.viewport_size());
        cx.observe_window_bounds(window, move |_, window, cx| {
            let fills = window.is_maximized() || window.is_fullscreen();
            if window.is_maximized() {
                whole = Some(window.viewport_size());
            }
            let freed = std::mem::replace(&mut filled, fills) && !fills;
            if freed && let Some(tiling) = tiling(window) {
                // Put beside another window straight from full size, it is given the size it
                // had before that, and not the one of its place.
                let inset = window.client_inset().unwrap_or_default();
                let Some(size) = whole.and_then(|whole| share(whole, tiling, inset)) else { return };
                // At once, before the system is shown the other.
                window.resize(size);
            } else if freed {
                // Asked anew, because its scale is what may have changed.
                let name = window.display(cx).and_then(|d| d.uuid().ok()).map(|id| id.to_string());
                let all = screens(cx);
                let on = all.iter().find(|(screen, _)| screen.name == name).or(all.first());
                let size = on.and_then(|(screen, _)| smaller(window.bounds().size, screen.area.size));
                let Some(size) = size else { return };
                // The size from before is only on its way in, and would take this one's place.
                cx.spawn_in(window, async move |_, cx| {
                    cx.background_executor().timer(SETTLED).await;
                    let _ = cx.update(|window, _| {
                        if !window.is_maximized() && !window.is_fullscreen() && tiling(window).is_none() {
                            window.resize(size);
                        }
                    });
                })
                .detach();
            }
        })
        .detach();
    }
    // The place is that of the first window. Others are beside it, and would move it along.
    if cx.try_global::<Turn>().is_some_and(|turn| turn.before > 0) {
        return;
    }
    let mut waiting = gpui_kit::Task::ready(());
    let mut last = None;
    cx.observe_window_bounds(window, move |_, window, cx| {
        let place = Place::of(window, cx);
        // In full screen the place to go back to is the one before it.
        if last.as_ref() == Some(&place) || place.mode == Mode::FullScreen {
            return;
        }
        last = Some(place.clone());
        // The one before is dropped, and with it a place already out of date.
        drop(std::mem::replace(
            &mut waiting,
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(QUIET).await;
                cx.update(|cx| {
                    let Some(store) = Store::global(cx) else { return };
                    store.read(cx).read(cx, move |l| l.set_setting(WINDOW, &place.write())).detach();
                });
            }),
        ));
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    fn screen(name: &str, x: f32, y: f32, width: f32, height: f32) -> Screen {
        let area = area(x, y, width, height);
        Screen { name: Some(name.into()), area, room: area.size }
    }

    fn place(bounds: Bounds<Pixels>, screen: &str) -> Place {
        Place { bounds, mode: Mode::Window, screen: Some(screen.into()) }
    }

    #[test]
    fn a_window_beside_another_gets_the_size_of_its_place() {
        let whole = size(px(1920.), px(1040.));
        let edges = |top, left, right, bottom| Tiling { top, left, right, bottom };
        let left = share(whole, edges(true, true, false, true), px(20.));
        assert_eq!(left, Some(size(px(980.), px(1040.))));
        let corner = share(whole, edges(true, false, true, false), px(20.));
        assert_eq!(corner, Some(size(px(980.), px(540.))));
        assert_eq!(share(whole, edges(true, true, true, true), px(20.)), None);
    }

    #[test]
    fn a_window_goes_back_where_it_was() {
        let screens = [screen("desk", 0., 0., 1920., 1080.), screen("wall", 1920., 0., 2560., 1440.)];
        let was = place(area(2100., 80., 1400., 900.), "wall");
        assert_eq!(Place::restore(Some(&was), &screens), (WindowBounds::Windowed(was.bounds), Some(1)));
        assert_eq!(Place::read(&was.write()), Some(was));
    }

    #[test]
    fn a_window_on_a_screen_that_has_gone_comes_to_the_one_that_is_left() {
        let screens = [screen("desk", 0., 0., 1920., 1080.)];
        for origin in [(2100., 80.), (-3000., 0.), (200., -900.), (1900., 100.), (300., 1079.)] {
            let was = place(area(origin.0, origin.1, 1400., 900.), "wall");
            let (now, at) = Place::restore(Some(&was), &screens);
            assert_eq!((now.get_bounds(), at), (area(260., 90., 1400., 900.), Some(0)), "{origin:?}");
        }
    }

    #[test]
    fn a_window_is_never_larger_than_its_screen() {
        let screens = [screen("laptop", 0., 25., 1280., 700.)];
        let was = Place { mode: Mode::Maximised, ..place(area(10., 30., 3000., 2000.), "wall") };
        let (now, _) = Place::restore(Some(&was), &screens);
        assert_eq!(now, WindowBounds::Maximized(area(0., 25., 1280., 700.)));
        // From a wide screen to a small one: the buttons at its right still show.
        let was = place(area(200., 60., 1800., 600.), "laptop");
        let (now, _) = Place::restore(Some(&was), &screens);
        assert_eq!(now, WindowBounds::Windowed(area(0., 60., 1280., 600.)));
    }

    #[test]
    fn a_window_that_stops_filling_a_screen_keeps_its_buttons_on_it() {
        let of = |w, h| size(px(w), px(h));
        // Full HD at 150%, and a window from when it was at 100%.
        assert_eq!(smaller(of(1280., 820.), of(1280., 720.)), Some(of(1024., 600.)));
        assert_eq!(smaller(of(1280., 820.), of(1920., 1080.)), None);
        assert_eq!(smaller(of(1000., 700.), of(1280., 720.)), Some(of(1000., 600.)));
        assert_eq!(
            smaller(of(960., 492.), of(960., 492.)),
            Some(of(880., 492.)),
            "never below what it needs"
        );
        assert_eq!(smaller(of(1280., 820.), of(0., 0.)), None, "a screen that is not known");
    }

    #[test]
    fn a_second_window_is_beside_the_first_and_on_the_screen() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("locks")).unwrap();
        let turns: Vec<Turn> = (0..3).map(|_| Turn::take(folder.path())).collect();
        assert_eq!(turns.iter().map(|t| t.before).collect::<Vec<_>>(), [0, 1, 2]);
        let desk = screen("desk", 0., 25., 1920., 1000.);
        let beside = |turn: &Turn, bounds| turn.beside(bounds, Some(&desk));
        let first = WindowBounds::Windowed(area(100., 80., 1280., 820.));
        assert_eq!(beside(&turns[0], first), first);
        assert_eq!(beside(&turns[1], first).get_bounds(), area(128., 108., 1280., 820.));
        assert_eq!(beside(&turns[2], first).get_bounds(), area(156., 136., 1280., 820.));
        // One that fills the screen would hide what is behind it.
        let whole = WindowBounds::Maximized(area(0., 25., 1920., 1000.));
        assert_eq!(beside(&turns[1], whole), WindowBounds::Windowed(area(28., 53., 1892., 972.)));
        let corner = WindowBounds::Windowed(area(1040., 425., 880., 600.));
        assert_eq!(beside(&turns[1], corner).get_bounds(), area(1012., 397., 880., 600.));

        // The number of a window that has closed is free again.
        let [first, second, _third] = turns.try_into().ok().unwrap();
        drop(first);
        assert_eq!(Turn::take(folder.path()).before, 0);
        drop(second);
        assert_eq!(Turn::take(&folder.path().join("missing")).before, 0);
    }

    #[test]
    fn a_window_fits_a_small_screen_at_twice_the_scale() {
        let screens = [screen("laptop", 0., 0., 960., 492.), screen("desk", 960., 0., 1920., 1032.)];
        assert_eq!(least(&screens), size(px(LEAST.0), px(492.)));
        assert_eq!(least(&screens[1..]), size(px(LEAST.0), px(LEAST.1)));
        assert_eq!(least(&[]), size(px(LEAST.0), px(LEAST.1)));
        // All of it is little enough.
        let (new, _) = Place::restore(None, &screens);
        assert_eq!(new, WindowBounds::Maximized(area(0., 0., 960., 492.)));
    }

    #[test]
    fn the_first_window_is_no_smaller_than_it_needs() {
        let new = |width: f32, height: f32| {
            let whole = screen("laptop", 0., 0., width, height);
            let room = whole.area.size - size(px(KEPT.0), px(KEPT.1));
            Place::restore(None, &[Screen { room, ..whole }]).0
        };
        // 1280x800 at 100%, 125% and 150%, and full HD at 125%.
        assert_eq!(new(1280., 800.), WindowBounds::Windowed(area(40., 24., 1200., 752.)));
        assert!(matches!(new(1024., 640.), WindowBounds::Maximized(_)));
        assert!(matches!(new(853., 533.), WindowBounds::Maximized(_)));
        let small = Screen { room: size(px(773.), px(485.)), ..screen("laptop", 0., 0., 853., 533.) };
        assert_eq!(least(&[small]), size(px(773.), px(485.)));
        assert_eq!(new(1536., 864.), WindowBounds::Windowed(area(128., 24., 1280., 816.)));
    }

    #[test]
    fn nonsense_is_as_good_as_nothing() {
        for bad in [json!(null), json!({"x": "a"}), json!({"x": 1, "y": 2}), json!([1])] {
            assert_eq!(Place::read(&bad), None);
        }
        let tiny = Place::read(&json!({"x": 1e300, "y": 0, "width": -5, "height": 1})).map(|p| p.bounds.size);
        assert_eq!(tiny, Some(size(px(LEAST.0), px(LEAST.1))));
        assert!(matches!(Place::restore(None, &[]), (WindowBounds::Windowed(_), None)));
    }
}
