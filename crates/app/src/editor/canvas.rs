use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use gpui_kit::{
    component::{ActiveTheme as _, menu::PopupMenu},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::{CanvasObject, Device, Id, ObjectContent, Point, Projection, Rect, ShapeKind, View};
use nexmap_plan::{
    align::{Guide, SnapIndex},
    colour::{ColourBy, ColourView, Matches},
    reach::Reach,
};

use super::{
    actions::*,
    analysis::RuleMarks,
    arrange::{Direction, Edge},
    editing::Editing,
    library::{Kind, described},
    moves::{Edit, Marks, Moves, Signs},
    paint::{Look, Overlay, Part, paint, paint_layer},
    picker::Picker,
    pictures::Pictures,
    scene::{Plane, Scene, encloses, widen},
    session::{Event, Session, Tool},
    sprites::Sprites,
    stress::Stress,
    viewport::{MAX_SCALE, MIN_SCALE, Viewport},
};
use crate::{
    audio::{self, Sound},
    helps::{Proposed, Showing},
    motion::{self, Beat, Motion, Run},
    notes, settings, watch,
};

/// Pointer travel, in pixels, before a press becomes a drag.
const DRAG_THRESHOLD: f64 = 4.;
/// Extra room around a device, in pixels, that still counts as hitting it.
const REACH: f64 = 5.;
/// How close, in pixels, an edge has to come to another to catch on it.
const CATCH: f64 = 6.;
/// The spacing of the optional grid, in scene units.
const GRID: f64 = 11.;
/// Smaller than this, what a proposed change is about cannot be made out.
const READABLE: f64 = 0.3;

#[derive(Default)]
enum Gesture {
    #[default]
    None,
    /// `menu` is set for the right button: without movement it opens a menu.
    Pan {
        from: Point,
        last: Point,
        menu: bool,
    },
    /// Pressed on something, but not moved far enough to be a drag yet.
    Press {
        from: Point,
        /// Pressed on one of several selected things, which a click alone narrows to it.
        only: Option<Id>,
    },
    Move(Move),
    Marquee {
        from: Point,
        to: Point,
        add: bool,
    },
    Lasso {
        points: Vec<Point>,
        add: bool,
    },
    Connect {
        from: Id,
        to: Point,
    },
    Zone {
        from: Point,
        to: Point,
    },
    Resize {
        id: Id,
        start: Rect,
        /// Which edges follow the pointer: -1, 0 or 1 across and down.
        grip: (i8, i8),
        /// It faces the window, as notes do, rather than lying on the drawing.
        stands: bool,
        /// Its box in the design before the drag, to put back.
        before: Rect,
    },
    Bend {
        link: Id,
        index: usize,
        /// The bends before the drag, to put back.
        before: Option<Vec<Point>>,
    },
}

struct Move {
    from: Point,
    origins: Vec<(Id, Point)>,
    bends: Vec<(Id, Vec<Point>)>,
    /// The box around what is being moved, before the drag.
    area: Option<Rect>,
    still: SnapIndex,
}

/// Something open over the canvas.
pub(super) enum Popup {
    Menu(Entity<PopupMenu>),
    /// Choosing what to add at a place on the flat drawing, or wherever there is room.
    Add(Entity<Picker>, Option<Point>),
}

/// What the workbench needs to hear about.
pub enum CanvasEvent {
    /// Colours were asked for, or turned off.
    ColourBy(Option<ColourBy>),
    /// The person picked a device while another part of the app was asking for one.
    Picked(Id),
    StressChanged,
    /// Something that is neither from a design nor a picture was pasted.
    PastedOther,
}

/// The network diagram: draws a session and turns pointer input into edits.
pub struct Canvas {
    pub(super) session: Entity<Session>,
    pub(super) viewport: Viewport,
    /// Where the canvas is in the window, as of the last frame.
    pub(super) bounds: Rc<Cell<Bounds<Pixels>>>,
    sprites: Rc<RefCell<Sprites>>,
    pictures: Rc<RefCell<Pictures>>,
    pub(super) scene: Rc<Scene>,
    /// The revision and plane the scene was made for.
    made_for: Option<(u64, Plane)>,
    veil: Rc<HashSet<Id>>,
    /// The view of the whole design, to go back to from one of its sites. No viewport for
    /// one that was fitted, as the room can change meanwhile.
    whole: Option<Option<Viewport>>,
    /// What was last brought into view, and the view from before, for when an undo takes it
    /// all away again. No viewport for one that was fitted.
    came_from: Option<(Vec<Id>, Option<Viewport>)>,
    /// Something else fills its room, so there is nothing to draw. It keeps its place.
    pub(super) covered: bool,
    /// One site is shown by itself, and a bar over it says so.
    session_focused: bool,
    gesture: Gesture,
    hovered: Option<Id>,
    /// The device the keyboard is on.
    cursor: Option<Id>,
    space_held: bool,
    space_used: bool,
    /// A press began here. The second of a double click that opened this design is not one of its own.
    pressed_here: bool,
    pointer: Option<Point>,
    guides: Vec<Guide>,
    /// What was last fitted to the window. It stays fitted as panels open and close,
    /// until the person moves the view.
    fitted_to: Option<Rect>,
    /// An area that fills the window exactly, as a saved view does, until the view moves.
    filled: Option<Rect>,
    glide: Option<(Viewport, Viewport, Instant)>,
    /// What is drawn on its way to where it already is.
    moves: Moves,
    signs: Signs,
    /// A link was just drawn from one device to another.
    drew_link: bool,
    pub(super) focus: FocusHandle,
    pub(super) plane: Plane,
    pub(super) blueprint: bool,
    pub(super) minimap: bool,
    /// The button went down on the map, and is still held.
    pub(super) on_map: bool,
    pub(super) grid_snap: bool,
    /// Tools and controls float over the drawing. Off when only the drawing is wanted.
    pub(super) chrome: bool,
    pub(super) colour: Option<Arc<ColourView>>,
    /// The legend lines picked out, and the one pointed at.
    pub(super) picks: HashSet<SharedString>,
    pub(super) pointed: Option<SharedString>,
    pub(super) picked: Option<Rc<Matches>>,
    pub(super) route: Option<Rc<Reach>>,
    pub(super) marks: Rc<RuleMarks>,
    /// Devices with tasks that are not done.
    pub(super) tasked: Rc<HashSet<Id>>,
    pub(super) changed: Option<Rc<HashMap<Id, Hsla>>>,
    /// The change that is proposed, as it would look.
    pub(super) proposed: Showing,
    pub(super) stress: Option<Stress>,
    /// The next device clicked answers a question instead of being selected.
    pub(super) asking: Option<SharedString>,
    pub(super) editing: Option<Editing>,
    pub(super) popup: Option<(gpui_kit::Point<Pixels>, Popup, Subscription)>,
    _session_events: Subscription,
}

impl EventEmitter<CanvasEvent> for Canvas {}

impl Focusable for Canvas {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// An area with some of what is around it: one device alone would fill the window.
fn roomy(area: Rect) -> Rect {
    let spare = |length: f64, least: f64| ((least - length) / 2.).max(0.);
    let (dx, dy) = (spare(area.width, 560.), spare(area.height, 320.));
    Rect { x: area.x - dx, y: area.y - dy, width: area.width + 2. * dx, height: area.height + 2. * dy }
}

impl Canvas {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&session, |this, _, event: &Event, cx| {
            match event {
                Event::Reveal(ids) => {
                    let now = this.glide.map_or(this.viewport, |(_, to, _)| to);
                    this.came_from = Some((ids.clone(), this.fitted_to.is_none().then_some(now)));
                    this.reveal(ids, cx);
                }
                Event::Edited => this.after_edit(cx),
                Event::Veiled => this.veiled(cx),
                Event::SelectionChanged => {
                    let now = cx.background_executor().now();
                    this.signs.select(this.session.read(cx).selection(), now);
                }
                _ => {}
            }
            cx.notify();
        });
        cx.on_release(|this, cx| {
            this.pictures.borrow_mut().clear(cx);
            crate::memory::give_back(cx);
        })
        .detach();
        settings::observe(cx, |this, cx| {
            (this.minimap, this.grid_snap) = settings::with(cx, |s| (s.minimap, s.snap));
        });
        let (minimap, grid_snap) = settings::with(cx, |s| (s.minimap, s.snap));
        let scene = Rc::new(Scene::new(session.read(cx).document(), Plane::Flat));
        Self {
            made_for: None,
            veil: Rc::default(),
            whole: None,
            came_from: None,
            covered: false,
            session_focused: false,
            fitted_to: scene.bounds,
            scene,
            session,
            viewport: Viewport::default(),
            bounds: Rc::default(),
            sprites: Rc::default(),
            pictures: Rc::default(),
            gesture: Gesture::None,
            hovered: None,
            cursor: None,
            space_held: false,
            space_used: false,
            pressed_here: false,
            pointer: None,
            guides: Vec::new(),
            filled: None,
            glide: None,
            moves: Moves::default(),
            signs: Signs::default(),
            drew_link: false,
            focus: cx.focus_handle().tab_stop(true),
            plane: Plane::Flat,
            blueprint: false,
            minimap,
            on_map: false,
            grid_snap,
            chrome: false,
            colour: None,
            picks: HashSet::new(),
            pointed: None,
            picked: None,
            route: None,
            marks: Rc::default(),
            tasked: Rc::default(),
            changed: None,
            proposed: Showing::default(),
            stress: None,
            asking: None,
            editing: None,
            popup: None,
            _session_events: events,
        }
    }

    /// Nobody wants to look at where something was that an undo took away.
    fn go_back(&mut self, cx: &mut Context<Self>) {
        let is_undone = self.session.read(cx).editor().redo_label().is_some();
        let gone = |(ids, _): &mut (Vec<Id>, _)| is_undone && self.scene.area_of(&*ids).is_none();
        match self.came_from.take_if(gone) {
            Some((_, Some(view))) => self.glide_to(view, cx),
            Some((_, None)) => self.fit(cx),
            None => {}
        }
    }

    fn after_edit(&mut self, cx: &mut Context<Self>) {
        self.renew_and_follow(cx);
        self.go_back(cx);
        if let Some(stress) = &mut self.stress {
            stress.renew(self.session.read(cx).document(), &self.scene, cx.background_executor().now());
        }
        if self.cursor.as_ref().is_some_and(|id| self.scene.node(id).is_none()) {
            self.cursor = None;
        }
    }

    /// Fits a site that is shown by itself, and goes back to where the view was after it.
    fn veiled(&mut self, cx: &mut Context<Self>) {
        self.after_edit(cx);
        self.hovered = None;
        let alone = self.session.read(cx).focus().is_some();
        self.session_focused = alone;
        match (alone, self.whole.take()) {
            (true, before) => {
                let now = self.glide.map_or(self.viewport, |(_, to, _)| to);
                self.whole = before.or(Some(self.fitted_to.is_none().then_some(now)));
                self.fit(cx);
            }
            (false, Some(Some(before))) => self.glide_to(before, cx),
            (false, Some(None)) => self.fit(cx),
            (false, None) => {}
        }
    }

    /// Works the drawing out again after an edit, and sends what is seen after it. What is
    /// in the hand is there already.
    fn renew_and_follow(&mut self, cx: &App) {
        let (motion, by_hand) = (Motion::of(cx), std::mem::take(&mut self.drew_link));
        let known = self.made_for.is_some_and(|(_, plane)| plane == self.plane);
        if !known || self.covered || !self.at_rest() || motion == Motion::still() {
            self.moves.settle();
            return self.renew_scene(cx);
        }
        let before = self.scene.document().clone();
        let after = self.session.read(cx).document().clone();
        // Only then is the drawing made afresh, and the one from before still whole.
        let counts = |d: &nexmap_model::Document| (d.devices.len(), d.links.len(), d.objects.len());
        let old = (counts(&before) != counts(&after)).then(|| self.scene.clone());
        self.renew_scene(cx);
        let edit =
            Edit { before: &before, after: &after, old, scene: &self.scene, veil: &self.veil, by_hand };
        self.moves.follow(edit, cx.background_executor().now(), motion);
    }

    pub(super) fn renew_scene(&mut self, cx: &App) {
        let session = self.session.read(cx);
        let wanted = (session.editor().revision(), self.plane);
        let veil = session.veil().clone();
        if self.made_for == Some(wanted) && Rc::ptr_eq(&self.veil, &veil) {
            return;
        }
        let same_plane = self.made_for.is_some_and(|(_, plane)| plane == self.plane);
        let followed = same_plane
            && Rc::get_mut(&mut self.scene).is_some_and(|scene| scene.follow(session.document(), &veil));
        if !followed {
            self.scene = Rc::new(Scene::veiled(session.document(), self.plane, veil.clone()));
        }
        self.veil = veil;
        self.made_for = Some(wanted);
    }

    /// Shows which devices have tasks.
    pub(super) fn show_tasked(&mut self, tasked: Rc<HashSet<Id>>, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.tasked, tasked);
        if self.chrome && watch::has_dots(cx) {
            self.signs.dot(&before, &self.tasked, cx.background_executor().now());
        }
        cx.notify();
    }

    /// Shows the way from one device to another, or no longer.
    pub(super) fn show_route(&mut self, route: Option<Rc<Reach>>, cx: &mut Context<Self>) {
        self.route = route;
        self.signs.trace(cx.background_executor().now());
        cx.notify();
    }

    /// Nothing is being dragged or drawn.
    pub(super) fn at_rest(&self) -> bool {
        matches!(self.gesture, Gesture::None)
    }

    pub fn set_colour(&mut self, colour: Option<Arc<ColourView>>, cx: &mut Context<Self>) {
        let changes_room = self.colour.is_some() != colour.is_some();
        self.colour = colour;
        self.refresh_picks(cx);
        if changes_room {
            self.keep_fitted(cx);
        }
        cx.notify();
    }

    /// A window position as canvas pixels.
    fn local(&self, position: gpui_kit::Point<Pixels>) -> Point {
        let p = position - self.bounds.get().origin;
        Point { x: p.x.into(), y: p.y.into() }
    }

    /// Canvas pixels as a window position.
    pub(super) fn in_window(&self, at: Point) -> gpui_kit::Point<Pixels> {
        self.bounds.get().origin + point(px(at.x as f32), px(at.y as f32))
    }

    pub fn window_size(&self) -> (f64, f64) {
        let size = self.bounds.get().size;
        (size.width.into(), size.height.into())
    }

    fn centre(&self) -> Point {
        let (width, height) = self.window_size();
        Point { x: width / 2., y: height / 2. }
    }

    /// The middle of what is shown, on the flat drawing.
    pub fn middle(&self) -> Point {
        self.plane.unproject(self.viewport.to_scene(self.centre()))
    }

    /// Moves the view there smoothly, or at once when motion is reduced.
    pub(super) fn glide_to(&mut self, to: Viewport, cx: &mut Context<Self>) {
        (self.fitted_to, self.filled) = (None, None);
        if !Motion::of(cx).moves() || self.viewport == to {
            self.viewport = to;
            self.glide = None;
        } else {
            self.glide = Some((self.viewport, to, cx.background_executor().now()));
        }
        cx.notify();
    }

    /// Room that the floating controls take: left, top and bottom.
    pub(super) fn insets(&self) -> (f64, f64, f64) {
        if !self.chrome {
            return (0., 0., 0.);
        }
        let legend = if self.colour.is_some() && self.window_size().0 > 700. { 236. } else { 0. };
        let top = if self.session_focused { 84. } else { 44. };
        (legend, top, if self.stress.is_some() { 72. } else { 0. })
    }

    /// The view that shows an area clear of the floating controls.
    fn view_of(&self, area: Rect, (width, height): (f64, f64)) -> Viewport {
        let (left, top, bottom) = self.insets();
        // A blueprint has its sheet around the drawing.
        let area = if self.blueprint { super::paint::sheet_around(area) } else { area };
        let mut to = Viewport::fit(area, width - left, height - top - bottom);
        to.offset.x += left;
        to.offset.y += top;
        to
    }

    fn fitted(&self, area: Rect) -> Viewport {
        self.view_of(area, self.window_size())
    }

    /// How far out the view goes: as far as ever, and further for a design that does not
    /// fit otherwise.
    fn least(&self) -> f64 {
        self.scene.bounds.map_or(MIN_SCALE, |area| self.fitted(area).scale.min(MIN_SCALE))
    }

    /// Fits again after the room for the drawing changed, if it was fitted before.
    pub(super) fn keep_fitted(&mut self, cx: &mut Context<Self>) {
        if let Some(area) = self.fitted_to {
            self.glide_to(self.fitted(area), cx);
            self.fitted_to = Some(area);
        }
    }

    pub fn fit(&mut self, cx: &mut Context<Self>) {
        self.renew_scene(cx);
        if let Some(content) = self.scene.bounds {
            self.glide_to(self.fitted(content), cx);
            self.fitted_to = Some(content);
        }
    }

    /// Fits what is selected, or everything when nothing is.
    pub fn zoom_to_selection(&mut self, cx: &mut Context<Self>) {
        let selection = self.session.read(cx).selection().clone();
        match self.scene.area_of(&selection) {
            Some(area) => self.glide_to(self.fitted(widen(area, 40.)), cx),
            None => self.fit(cx),
        }
    }

    /// Brings things into view, moving no more than needed.
    pub(super) fn reveal(&mut self, ids: &[Id], cx: &mut Context<Self>) {
        self.renew_scene(cx);
        if let [id] = ids
            && self.scene.node(id).is_some()
        {
            self.cursor = Some(id.clone());
        }
        if let Some(area) = self.scene.area_of(ids) {
            self.bring(area, cx);
        }
    }

    /// Shows a change as it would be, or no longer. With `bring`, it is moved into view.
    pub fn propose(&mut self, proposed: Option<Arc<Proposed>>, bring: bool, cx: &mut Context<Self>) {
        if let Some(shown) = proposed.as_ref().filter(|_| bring) {
            // Nobody can look at what is left out for now.
            let veil = self.session.read(cx).veil().clone();
            if shown.about.iter().any(|id| veil.contains(id)) {
                self.session.update(cx, |session, cx| session.leave_focus(cx));
            }
            self.renew_scene(cx);
            let own = shown.device.as_ref().and_then(|d| self.scene.ghost(d)).map(|node| node.covers());
            let near = self.scene.area_of(&shown.about).into_iter().chain(own).reduce(|a, b| a.union(&b));
            // All that it keeps going, unless that is so much that nobody could make it out.
            let all = near.into_iter().chain(self.scene.area_of(&shown.saved)).reduce(|a, b| a.union(&b));
            let all = all.filter(|area| self.fitted(*area).scale >= READABLE);
            if let Some(area) = all.or(near).filter(|area| !self.is_in_view(*area)) {
                let area = roomy(area);
                self.glide_to(self.fitted(area), cx);
                // The list may still be opening, and then there is less room for it.
                self.fitted_to = Some(area);
            }
        }
        self.proposed.turn(proposed, cx.background_executor().now(), Motion::of(cx));
        cx.notify();
    }

    /// Whether an area can be seen as it is now, large enough to make it out.
    fn is_in_view(&self, area: Rect) -> bool {
        // What is fitted stays so when a panel opens.
        let to = self.glide.map_or(self.viewport, |(_, to, _)| to);
        let whole = self.fitted_to.map(|all| (all, self.fitted(all).scale));
        let (width, height) = self.window_size();
        let (shown, scale) = whole.unwrap_or_else(|| (to.visible(width, height), to.scale));
        let ends = [(0., 0.), (area.width, area.height)];
        let within = |(x, y)| shown.contains(Point { x: area.x + x, y: area.y + y });
        scale >= READABLE && ends.into_iter().all(within)
    }

    /// Brings a part of the drawing into view, moving no more than needed.
    fn bring(&mut self, area: Rect, cx: &mut Context<Self>) {
        let (width, height) = self.window_size();
        if width <= 0. || height <= 0. {
            // Not drawn yet, as in a project that opened in its racks. It is fitted once the
            // room is known.
            (self.glide, self.filled, self.fitted_to) = (None, None, Some(roomy(area)));
            return cx.notify();
        }
        let shown = self.viewport.visible(width, height);
        let margin = 60. / self.viewport.scale;
        let room = widen(shown, -margin);
        let (end, far) =
            (Point { x: area.x + area.width, y: area.y + area.height }, Point { x: area.x, y: area.y });
        if room.contains(far) && room.contains(end) && self.viewport.scale >= 0.45 {
            return;
        }
        let mut to = self.viewport;
        if area.width > shown.width * 0.8 || area.height > shown.height * 0.8 {
            to = self.fitted(area);
        } else {
            to.scale = to.scale.max(0.9);
            let c = area.center();
            to.offset = Point { x: width / 2. - c.x * to.scale, y: height / 2. - c.y * to.scale };
        }
        self.glide_to(to, cx);
    }

    pub fn zoom(&mut self, factor: f64, cx: &mut Context<Self>) {
        let mut to = self.glide.map_or(self.viewport, |(_, to, _)| to);
        to.zoom(factor, self.centre(), self.least());
        self.glide_to(to, cx);
    }

    pub fn scale(&self) -> f64 {
        self.viewport.scale
    }

    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    pub fn set_viewport(&mut self, viewport: Viewport, cx: &mut Context<Self>) {
        self.glide_to(viewport, cx);
    }

    pub fn plane(&self) -> Plane {
        self.plane
    }

    /// Shows the drawing as a saved view has it. `seen` is the size of the window the
    /// view was kept in, when it is not this one: the same part of the drawing is then
    /// fitted here.
    pub fn show_view(&mut self, view: &View, seen: Option<(f64, f64)>, cx: &mut Context<Self>) {
        match view.projection {
            Some(Projection::Iso) => self.set_plane(Plane::Iso, cx),
            Some(_) => self.set_plane(Plane::Flat, cx),
            None => {}
        }
        self.set_blueprint(view.projection == Some(Projection::Blueprint), cx);
        let Some(camera) = &view.camera else { return self.fit(cx) };
        if ![camera.scale, camera.tx, camera.ty].iter().all(|n| n.is_finite()) {
            return;
        }
        let scale = camera.scale.clamp(self.least(), MAX_SCALE);
        let to = Viewport { offset: Point { x: camera.tx, y: camera.ty }, scale };
        match seen.filter(|(width, height)| *width > 0. && *height > 0.) {
            Some((width, height)) => {
                let area = to.visible(width, height);
                self.glide_to(Viewport::fill(area, self.window_size()), cx);
                self.filled = Some(area);
            }
            None => self.glide_to(to, cx),
        }
    }

    /// How the drawing is drawn, as a saved view writes it.
    pub fn projection(&self) -> Projection {
        match (self.plane, self.blueprint) {
            (Plane::Iso, _) => Projection::Iso,
            (_, true) => Projection::Blueprint,
            _ => Projection::Flat,
        }
    }

    /// Changes how the drawing is laid out, keeping what is in the middle there.
    pub fn set_plane(&mut self, plane: Plane, cx: &mut Context<Self>) {
        if self.plane == plane {
            return;
        }
        let middle = self.middle();
        self.finish_editing(true, cx);
        self.moves.settle();
        self.plane = plane;
        self.renew_scene(cx);
        let (at, centre) = (plane.project(middle), self.centre());
        self.glide = None;
        if self.fitted_to.is_some() {
            self.fitted_to = self.scene.bounds;
            self.keep_fitted(cx);
            self.glide = None;
            self.viewport = self.scene.bounds.map_or(self.viewport, |b| self.fitted(b));
        } else {
            self.viewport.offset =
                Point { x: centre.x - at.x * self.viewport.scale, y: centre.y - at.y * self.viewport.scale };
        }
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    pub fn is_blueprint(&self) -> bool {
        self.blueprint
    }

    pub fn set_blueprint(&mut self, blueprint: bool, cx: &mut Context<Self>) {
        self.blueprint = blueprint;
        self.keep_fitted(cx);
        cx.notify();
    }

    /// The object at a point in the window, topmost first. `inside` counts the
    /// inside of a zone, not only its edge.
    fn object_at(&self, at: Point, inside: bool) -> Option<Id> {
        let p = self.viewport.to_scene(at);
        let reach = REACH / self.viewport.scale;
        let scene = &self.scene;
        let node = scene.node_at(p, reach).map(|n| &n.id);
        node.or_else(|| scene.card_at(p).filter(|c| !c.picture).map(|c| &c.id))
            .or_else(|| scene.wire_at(p, reach).map(|w| &w.id))
            .or_else(|| scene.zone_at(p, reach, self.viewport.scale, inside).map(|z| &z.id))
            .or_else(|| if inside { scene.card_at(p).map(|c| &c.id) } else { None })
            .cloned()
    }

    /// The picture at a point, if it is what is seen there and it can be moved. One that is
    /// locked in place is a ground to draw over: a press on it selects what lies above.
    fn loose_picture_at(&self, at: Point, cx: &App) -> Option<Id> {
        let id = self.object_at(at, true)?;
        let is_picture = self.scene.cards.iter().any(|c| c.picture && c.id == id);
        (is_picture && self.session.read(cx).can_move(&id)).then_some(id)
    }

    /// What a right click lands on.
    pub(super) fn object_under(&self, at: Point) -> Option<Id> {
        self.object_at(at, false).or_else(|| self.object_at(at, true))
    }

    /// Whether nothing at all is drawn at a point.
    pub(super) fn pointer_is_free(&self, at: Point) -> bool {
        self.object_under(at).is_none()
    }

    fn device_at(&self, at: Point) -> Option<Id> {
        let reach = REACH / self.viewport.scale;
        self.scene.node_at(self.viewport.to_scene(at), reach).map(|n| n.id.clone())
    }

    /// A point in canvas pixels on the flat drawing.
    fn flat(&self, at: Point) -> Point {
        self.plane.unproject(self.viewport.to_scene(at))
    }

    /// The one note, zone or picture that shows grips for resizing, and whether it
    /// stands facing the window. Its box is on the plane if so, or else on the drawing.
    pub(super) fn resizable(&self, cx: &App) -> Option<(Id, Rect, bool)> {
        let session = self.session.read(cx);
        let [id] = session.selection().iter().collect::<Vec<_>>()[..] else { return None };
        let object = session.document().objects.get(id.as_str())?;
        session.can_move(id).then(|| {
            let shown = self.scene.cards.iter().find(|c| c.id == *id).map(|c| c.area);
            (id.clone(), shown.unwrap_or(object.bounds()), shown.is_some())
        })
    }

    pub(super) const GRIPS: [(i8, i8); 8] =
        [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)];

    pub(super) fn grip_at(&self, area: Rect, grip: (i8, i8), stands: bool) -> Point {
        let place = |low: f64, long: f64, side: i8| low + long * (f64::from(side) + 1.) / 2.;
        let at = Point { x: place(area.x, area.width, grip.0), y: place(area.y, area.height, grip.1) };
        self.viewport.to_screen(if stands { at } else { self.plane.project(at) })
    }

    /// The bends of the one selected link, with its id.
    pub(super) fn bends(&self, cx: &App) -> Option<(Id, Vec<Point>)> {
        let session = self.session.read(cx);
        let [id] = session.selection().iter().collect::<Vec<_>>()[..] else { return None };
        let link = session.document().links.get(id.as_str())?;
        Some((id.clone(), link.waypoints.clone().unwrap_or_default()))
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(true, cx);
        self.popup = None;
        self.glide = None;
        // A press is on what is there, and not on what is still on its way.
        self.moves.settle();
        self.renew_scene(cx);
        self.focus.focus(window, cx);
        // What the press opens may take the keyboard, and must be left to keep it.
        window.prevent_default();
        let at = self.local(event.position);
        let tool = self.session.read(cx).tool;
        let twice = std::mem::replace(&mut self.pressed_here, true) && event.click_count == 2;
        if event.button != MouseButton::Left || self.space_held || tool == Tool::Pan {
            self.space_used = self.space_held;
            let menu = event.button == MouseButton::Right;
            self.gesture = Gesture::Pan { from: at, last: at, menu };
            return;
        }
        if self.asking.is_some() {
            if let Some(id) = self.device_at(at) {
                self.asking = None;
                cx.emit(CanvasEvent::Picked(id));
            }
            cx.notify();
            return;
        }
        if self.stress.is_some() {
            match self.device_at(at) {
                Some(id) => self.toggle_failure(&id, cx),
                None => self.gesture = Gesture::Pan { from: at, last: at, menu: false },
            }
            return;
        }
        let near = |p: Point| (p.x - at.x).abs() <= 7. && (p.y - at.y).abs() <= 7.;
        if tool == Tool::Select {
            if let Some((id, area, stands)) = self.resizable(cx)
                && let Some(grip) = Self::GRIPS.into_iter().find(|g| near(self.grip_at(area, *g, stands)))
                && let Some(before) =
                    self.session.read(cx).document().objects.get(id.as_str()).map(CanvasObject::bounds)
            {
                self.gesture = Gesture::Resize { id, start: area, grip, stands, before };
                return;
            }
            if let Some((link, bends)) = self.bends(cx)
                && let Some(index) =
                    bends.iter().position(|b| near(self.viewport.to_screen(self.plane.project(*b))))
            {
                if twice {
                    self.remove_bend(&link, index, cx);
                } else {
                    self.gesture = Gesture::Bend { link, index, before: Some(bends) };
                }
                return;
            }
        }
        let hit = self.object_at(at, false);
        if twice && matches!(tool, Tool::Select | Tool::Lasso) {
            match hit.or_else(|| self.object_at(at, true)) {
                Some(id) => self.edit_text(&id, window, cx),
                None => self.open_add(at, window, cx),
            }
            return;
        }
        let add = event.modifiers.shift || event.modifiers.secondary(cx);
        let plane_point = self.viewport.to_scene(at);
        let flat = self.flat(at);
        let hit = hit.or_else(|| self.loose_picture_at(at, cx));
        self.gesture = match (tool, hit) {
            (Tool::Connect, _) => match self.device_at(at) {
                Some(from) => Gesture::Connect { from, to: plane_point },
                None => Gesture::Pan { from: at, last: at, menu: false },
            },
            (Tool::Note, _) => {
                let device = self.device_at(at);
                self.add_note(flat, device, window, cx);
                Gesture::None
            }
            (Tool::Zone, _) => Gesture::Zone { from: flat, to: flat },
            (Tool::Lasso, _) => Gesture::Lasso { points: vec![plane_point], add },
            (_, Some(id)) => {
                let mut only = None;
                self.session.update(cx, |session, cx| {
                    if add {
                        session.toggle(&id, cx);
                    } else if !session.selection().contains(&id) {
                        session.select(HashSet::from([id.clone()]), false, cx);
                    } else if session.selection().len() > 1 {
                        only = Some(id.clone());
                    }
                });
                audio::play(Sound::Select, cx);
                self.cursor = self.scene.node(&id).map(|n| n.id.clone());
                Gesture::Press { from: at, only }
            }
            (_, None) => Gesture::Marquee { from: plane_point, to: plane_point, add },
        };
        cx.notify();
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.local(event.position);
        self.pointer = Some(at);
        // The button can come up outside the window, where no event reaches us.
        if event.pressed_button.is_none() && !matches!(self.gesture, Gesture::None) {
            self.release(None, cx);
        }
        let point = self.viewport.to_scene(at);
        let flat = self.plane.unproject(point);
        match &mut self.gesture {
            Gesture::None => {
                let hovered = self.object_at(at, false).or_else(|| self.loose_picture_at(at, cx));
                if hovered != self.hovered {
                    self.hovered = hovered;
                    cx.notify();
                }
            }
            Gesture::Pan { from, last, menu } => {
                let moved = (at.x - last.x, at.y - last.y);
                *last = at;
                if (at.x - from.x).hypot(at.y - from.y) >= DRAG_THRESHOLD {
                    *menu = false;
                }
                self.viewport.pan(moved.0, moved.1);
                self.fitted_to = None;
                cx.notify();
            }
            Gesture::Press { from, .. } => {
                if (at.x - from.x).hypot(at.y - from.y) >= DRAG_THRESHOLD {
                    let from = *from;
                    self.begin_drag(from, cx);
                    self.drag(event, cx);
                }
            }
            Gesture::Move(held) => {
                let (mut dx, mut dy) = (flat.x - held.from.x, flat.y - held.from.y);
                let had = !self.guides.is_empty();
                self.guides.clear();
                if let Some(area) = held.area.filter(|_| !event.modifiers.alt) {
                    let moved = Rect { x: area.x + dx, y: area.y + dy, ..area };
                    let across = f64::from(self.bounds.get().size.width) / self.viewport.scale;
                    let snap = held.still.snap(&moved, CATCH / self.viewport.scale, across * 0.6);
                    let to_grid = |at: f64| (at / GRID).round() * GRID - at;
                    let grid = |at: f64| if self.grid_snap { to_grid(at) } else { 0. };
                    dx += snap.dx.unwrap_or_else(|| grid(moved.x));
                    dy += snap.dy.unwrap_or_else(|| grid(moved.y));
                    self.guides = snap.guides;
                }
                if !had && !self.guides.is_empty() {
                    audio::play(Sound::Snap, cx);
                }
                self.session
                    .update(cx, |session, cx| session.drag_to(&held.origins, &held.bends, dx, dy, cx));
                cx.notify();
            }
            Gesture::Marquee { to, .. } => {
                *to = point;
                cx.notify();
            }
            Gesture::Lasso { points, .. } => {
                let gap = 3. / self.viewport.scale;
                let far = points.last().is_none_or(|p| (p.x - point.x).hypot(p.y - point.y) > gap);
                // A long scribble need not be kept point by point.
                if far && points.len() < 4000 {
                    points.push(point);
                    cx.notify();
                }
            }
            Gesture::Connect { from, to } => {
                *to = point;
                let from = from.clone();
                self.hovered = self.device_at(at);
                let other = self.hovered.as_ref().filter(|id| **id != from);
                self.signs.join(other, cx.background_executor().now());
                cx.notify();
            }
            Gesture::Zone { to, .. } => {
                *to = flat;
                cx.notify();
            }
            Gesture::Resize { id, start, grip, stands, .. } => {
                let mut area = resized(*start, *grip, if *stands { point } else { flat });
                if *stands {
                    // It stands with its middle over one place on the drawing.
                    let middle = self.plane.unproject(area.center());
                    (area.x, area.y) = (middle.x - area.width / 2., middle.y - area.height / 2.);
                }
                let id = id.clone();
                self.session.update(cx, |session, cx| {
                    session.drag_edit("Resize", cx, |document| {
                        document.objects.update(id.as_str(), |o| {
                            (o.x, o.y, o.width, o.height) = (area.x, area.y, area.width, area.height);
                        });
                    });
                });
            }
            Gesture::Bend { link, index, .. } => {
                let (link, index) = (link.clone(), *index);
                self.session.update(cx, |session, cx| {
                    session.drag_edit("Bend link", cx, |document| {
                        document.links.update(link.as_str(), |l| {
                            if let Some(bend) = l.waypoints.as_mut().and_then(|w| w.get_mut(index)) {
                                *bend = flat;
                            }
                        });
                    });
                });
            }
        }
    }

    /// Turns a press into a drag of whatever was pressed.
    fn begin_drag(&mut self, from: Point, cx: &mut Context<Self>) {
        let flat = self.flat(from);
        // A link by itself is bent where it was taken hold of.
        if let Some((link, before)) = self.bends(cx) {
            let path = self.scene.wires.iter().find(|w| w.id == link).map(|w| w.path.clone());
            let index = path.map_or(0, |p| {
                let along = nearest_leg(&p, self.viewport.to_scene(from));
                if before.is_empty() { 0 } else { along.min(before.len()) }
            });
            self.session.update(cx, |session, cx| {
                session.drag_edit("Bend link", cx, |document| {
                    document.links.update(link.as_str(), |l| {
                        l.waypoints.get_or_insert_default().insert(index, flat);
                    });
                });
            });
            let before = if before.is_empty() { None } else { Some(before) };
            self.gesture = Gesture::Bend { link, index, before };
            return;
        }
        let session = self.session.read(cx);
        let origins = session.movable_selection();
        let document = session.document();
        let moving: HashSet<Id> = origins.iter().map(|(id, _)| id.clone()).collect();
        let area = moving
            .iter()
            .filter_map(|id| {
                let device = document.devices.get(id.as_str()).map(|d| d.bounds());
                device.or_else(|| document.objects.get(id.as_str()).map(CanvasObject::bounds))
            })
            .reduce(|a, b| a.union(&b));
        self.gesture = Gesture::Move(Move {
            from: flat,
            bends: session.moving_bends(&origins),
            still: SnapIndex::for_drag(document, &moving),
            origins,
            area,
        });
    }

    fn release(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.guides.clear();
        self.signs.join(None, cx.background_executor().now());
        match std::mem::take(&mut self.gesture) {
            Gesture::Move(_) => {
                // Labels were only carried along. Now each finds its place again.
                self.made_for = None;
                self.session.update(cx, |session, _| session.finish_drag());
                audio::play(Sound::Place, cx);
            }
            Gesture::Resize { .. } | Gesture::Bend { .. } => {
                self.session.update(cx, |session, _| session.finish_drag());
            }
            Gesture::Press { only: Some(id), .. } => {
                self.session.update(cx, |session, cx| session.select(HashSet::from([id]), false, cx));
            }
            Gesture::Marquee { from, to, add } => {
                let area = rect_between(from, to);
                let travelled = area.width.max(area.height) * self.viewport.scale;
                if travelled < DRAG_THRESHOLD {
                    // A click inside a zone takes the zone, but dragging there still selects.
                    let at = self.viewport.to_screen(from);
                    let inside: HashSet<Id> = self.object_at(at, true).into_iter().collect();
                    if !add || !inside.is_empty() {
                        self.session.update(cx, |session, cx| session.select(inside, add, cx));
                    }
                } else {
                    self.select_where(add, |p| area.intersects(&p), |p| area.contains(p), cx);
                }
            }
            Gesture::Lasso { points, add } => {
                self.select_where(add, |r| encloses(&points, r.center()), |p| encloses(&points, p), cx);
            }
            Gesture::Connect { from, to } => {
                let reach = REACH / self.viewport.scale;
                let target = self.scene.node_at(to, reach).map(|n| n.id.clone());
                let linked = target
                    .is_some_and(|to| self.session.update(cx, |session, cx| session.connect(&from, &to, cx)));
                if linked {
                    self.drew_link = true;
                    audio::play(Sound::Connect, cx);
                }
            }
            Gesture::Zone { from, to } => {
                let mut area = rect_between(from, to);
                if area.width.max(area.height) * self.viewport.scale < 12. {
                    area = Rect { x: from.x - 130., y: from.y - 80., width: 260., height: 160. };
                }
                if let Some(window) = window {
                    self.add_zone(area, window, cx);
                }
            }
            Gesture::Pan { from, menu: true, .. } => {
                if let Some(window) = window {
                    self.open_menu(from, window, cx);
                }
            }
            Gesture::None | Gesture::Pan { .. } | Gesture::Press { .. } => {}
        }
        cx.notify();
    }

    /// Selects devices and notes whose boxes match, and links with every point
    /// inside. Zones count only when wholly inside, because so much stands on them.
    fn select_where(
        &mut self,
        add: bool,
        touches: impl Fn(Rect) -> bool,
        holds: impl Fn(Point) -> bool,
        cx: &mut Context<Self>,
    ) {
        let scene = &self.scene;
        let nodes =
            scene.nodes.iter().filter(|n| touches(widen(n.tile, -n.tile.width * 0.08))).map(|n| &n.id);
        let cards = scene.cards.iter().filter(|c| !c.picture && touches(c.area)).map(|c| &c.id);
        let zones = scene.zones.iter().filter(|z| z.corners.iter().all(|p| holds(*p))).map(|z| &z.id);
        let mut inside: HashSet<Id> = nodes.chain(cards).chain(zones).cloned().collect();
        if inside.is_empty() {
            let wires = scene.wires.iter().filter(|w| w.path.iter().all(|p| holds(*p)));
            inside = wires.map(|w| w.id.clone()).collect();
        }
        self.session.update(cx, |session, cx| session.select(inside, add, cx));
    }

    pub(super) fn remove_bend(&mut self, link: &Id, index: usize, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            session.edit("Straighten link", cx, |document| {
                document.links.update(link.as_str(), |l| {
                    if let Some(bends) = &mut l.waypoints {
                        if index < bends.len() {
                            bends.remove(index);
                        }
                        if bends.is_empty() {
                            l.waypoints = None;
                        }
                    }
                });
            })
        });
    }

    fn add_note(&mut self, at: Point, device: Option<Id>, window: &mut Window, cx: &mut Context<Self>) {
        // Beside a device, so that the pointer to it can be seen.
        let place = if device.is_some() { Point { x: at.x + 90., y: at.y - 110. } } else { at };
        let id = self.session.update(cx, |session, cx| {
            session.tool = Tool::Select;
            session.add_object(
                "Add note",
                |layer| {
                    let mut note = CanvasObject::text(place.x, place.y, "", layer);
                    (note.width, note.height) = (200., 64.);
                    if let ObjectContent::Text { anchor, font_size, .. } = &mut note.content {
                        *anchor = device.map(|id| nexmap_model::Anchor::Device { id });
                        *font_size = Some(13.);
                    }
                    note
                },
                cx,
            )
        });
        if let Some(id) = id {
            self.renew_scene(cx);
            self.write_new_note(&id, window, cx);
        }
    }

    fn add_zone(&mut self, area: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.session.update(cx, |session, cx| {
            session.tool = Tool::Select;
            session.add_object(
                "Add zone",
                |layer| {
                    let mut zone = CanvasObject::shape(area, ShapeKind::Rect, layer);
                    zone.z = Some(-10.);
                    if let ObjectContent::Shape { label, fill, stroke, .. } = &mut zone.content {
                        *label = Some("Zone".into());
                        *fill = Some("#2a6fd614".into());
                        *stroke = Some("#2a6fd6".into());
                    }
                    zone
                },
                cx,
            )
        });
        if let Some(id) = id {
            audio::play(Sound::Place, cx);
            self.renew_scene(cx);
            self.edit_text(&id, window, cx);
        }
    }

    /// Adds a device at a place on the flat drawing, or where there is room nearest to the
    /// middle of the view.
    pub fn add_device(
        &mut self,
        kind: impl Into<Kind>,
        at: Option<Point>,
        cx: &mut Context<Self>,
    ) -> Option<Id> {
        self.add_built(kind, at, |_| {}, cx)
    }

    /// The same, for a device that is a certain make. One step to undo.
    pub fn add_built(
        &mut self,
        kind: impl Into<Kind>,
        at: Option<Point>,
        build: impl FnOnce(&mut Device),
        cx: &mut Context<Self>,
    ) -> Option<Id> {
        let kind = kind.into().as_last_time(cx);
        let session = self.session.read(cx);
        let want = at.unwrap_or_else(|| self.middle());
        let mut device = session.draft(kind, want)?;
        build(&mut device);
        if at.is_none() {
            let spot = self.free_spot(&device, want, want, session.document());
            (device.x, device.y) = (device.x + spot.x - want.x, device.y + spot.y - want.y);
        }
        let id = self.session.update(cx, |session, cx| session.add_drafted(device, None, cx))?;
        audio::play(Sound::Place, cx);
        self.follow_to(&HashSet::from([id.clone()]), cx);
        Some(id)
    }

    /// Adds a device below another and joins the two, as one step.
    pub fn add_joined(&mut self, kind: impl Into<Kind>, to: &Id, cx: &mut Context<Self>) -> Option<Id> {
        let kind = kind.into().as_last_time(cx);
        self.renew_scene(cx);
        let from = self.scene.node(to).map(|n| self.plane.unproject(n.tile.center()))?;
        let session = self.session.read(cx);
        let want = Point { x: from.x, y: from.y + 150. };
        let mut device = session.draft(kind, want)?;
        let spot = self.free_spot(&device, want, from, session.document());
        (device.x, device.y) = (device.x + spot.x - want.x, device.y + spot.y - want.y);
        let id = self.session.update(cx, |session, cx| session.add_drafted(device, Some(to), cx))?;
        audio::play(Sound::Connect, cx);
        self.reveal(std::slice::from_ref(&id), cx);
        Some(id)
    }

    /// Where the middle of a device, link or note is in the window.
    pub fn position_of(&self, id: &Id) -> Option<gpui_kit::Point<Pixels>> {
        let at = match self.scene.wires.iter().find(|w| w.id == *id) {
            Some(wire) => super::scene::along(&wire.path, 0.5),
            None => self.scene.area_of([id])?.center(),
        };
        Some(self.in_window(self.viewport.to_screen(at)))
    }

    /// Where a place on the flat drawing is in the window.
    pub fn window_position(&self, at: Point) -> gpui_kit::Point<Pixels> {
        self.in_window(self.viewport.to_screen(self.plane.project(at)))
    }

    /// A window position on the flat drawing, if it is over the canvas.
    pub fn place_at(&self, position: gpui_kit::Point<Pixels>) -> Option<Point> {
        self.bounds.get().contains(&position).then(|| self.flat(self.local(position)))
    }

    pub fn start_stress_test(&mut self, cx: &mut Context<Self>) {
        self.finish_editing(true, cx);
        self.renew_scene(cx);
        self.stress = Some(Stress::new(self.session.read(cx).document()));
        notes::asked(cx);
        self.session.update(cx, |session, cx| session.select(HashSet::new(), false, cx));
        self.keep_fitted(cx);
        cx.emit(CanvasEvent::StressChanged);
        cx.notify();
    }

    pub fn end_stress_test(&mut self, cx: &mut Context<Self>) {
        self.stress = None;
        self.keep_fitted(cx);
        cx.emit(CanvasEvent::StressChanged);
        cx.notify();
    }

    /// Ends every movement at once, for a still picture.
    #[cfg(feature = "frames")]
    pub fn settle(&mut self, _: &App) {
        self.moves.settle();
        if let Some(stress) = &mut self.stress {
            stress.settle();
        }
        if let Some((_, to, _)) = self.glide.take() {
            self.viewport = to;
        }
    }

    /// Something is in the hand: a device, a link, a corner, or the drawing itself.
    pub(super) fn is_dragging(&self) -> bool {
        !matches!(self.gesture, Gesture::None)
    }

    pub fn is_stress_testing(&self) -> bool {
        self.stress.is_some()
    }

    /// Fails a device in the stress test, or brings it back.
    pub fn toggle_failure(&mut self, id: &Id, cx: &mut Context<Self>) {
        let motion = Motion::of(cx);
        if let Some(stress) = &mut self.stress {
            let fails = stress.toggle(id, &self.scene, motion, cx.background_executor().now());
            audio::play(if fails { Sound::Fail } else { Sound::Recover }, cx);
            self.cursor = Some(id.clone());
            notes::asked(cx);
            cx.emit(CanvasEvent::StressChanged);
            cx.notify();
        }
    }

    pub(crate) fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        (self.glide, self.fitted_to, self.filled) = (None, None, None);
        let delta = event.delta.pixel_delta(px(20.));
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        let held = event.modifiers.secondary(cx) || event.modifiers.control;
        if settings::with(cx, |s| s.wheel_zooms(held)) {
            let (factor, at) = (settings::with(cx, |s| s.zoom_factor(dy)), self.local(event.position));
            self.viewport.zoom(factor, at, self.least());
        } else if event.modifiers.shift && dx == 0. {
            self.viewport.pan(dy, 0.);
        } else {
            self.viewport.pan(dx, dy);
        }
        cx.notify();
    }

    /// Escape undoes the most recent intention: the gesture, the tool, then the selection.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.guides.clear();
        self.signs.join(None, cx.background_executor().now());
        match std::mem::take(&mut self.gesture) {
            Gesture::Move(held) => self.session.update(cx, |session, cx| {
                session.drag_to(&held.origins, &held.bends, 0., 0., cx);
                session.finish_drag();
            }),
            Gesture::Resize { id, before, .. } => self.session.update(cx, |session, cx| {
                session.drag_edit("Resize", cx, |document| {
                    document.objects.update(id.as_str(), |o| {
                        (o.x, o.y, o.width, o.height) = (before.x, before.y, before.width, before.height);
                    });
                });
                session.finish_drag();
            }),
            Gesture::Bend { link, before, .. } => self.session.update(cx, |session, cx| {
                session.drag_edit("Bend link", cx, |document| {
                    document.links.update(link.as_str(), |l| l.waypoints = before);
                });
                session.finish_drag();
            }),
            Gesture::None if self.asking.is_some() => self.asking = None,
            Gesture::None if self.stress.is_some() => {
                self.end_stress_test(cx);
            }
            Gesture::None => {
                if !self.picks.is_empty() {
                    self.clear_picks(cx);
                } else {
                    self.cursor = None;
                    self.session.update(cx, |session, cx| {
                        if session.tool == Tool::Select && session.selection().is_empty() {
                            session.leave_focus(cx);
                        } else if session.tool != Tool::Select {
                            session.tool = Tool::Select;
                            cx.notify();
                        } else {
                            session.select(HashSet::new(), false, cx);
                        }
                    });
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn choose_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            session.tool = tool;
            cx.notify();
        });
        cx.notify();
    }

    fn nudge(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        const STEP: f64 = 4.;
        self.session.update(cx, |session, cx| session.nudge(dx * STEP, dy * STEP, cx));
    }

    /// Moves the keyboard to the next device in reading order. Past the last one
    /// the key goes on to the next control, so nobody is trapped here.
    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let mut order: Vec<&super::scene::Node> = self.scene.nodes.iter().collect();
        order.sort_by(|a, b| {
            let row = |n: &super::scene::Node| (n.tile.center().y / 40.).round();
            row(a).total_cmp(&row(b)).then(a.tile.x.total_cmp(&b.tile.x))
        });
        let here = self.cursor.as_ref().and_then(|id| order.iter().position(|n| n.id == *id));
        let next = match here {
            Some(i) => i.checked_add_signed(by).filter(|i| *i < order.len()),
            None if by > 0 => (!order.is_empty()).then_some(0),
            None => order.len().checked_sub(1),
        };
        match next.map(|i| order[i].id.clone()) {
            Some(id) => {
                let from = self.cursor.as_ref().and_then(|id| self.scene.node(id)).map(|n| n.tile);
                self.signs.step(from, cx.background_executor().now());
                self.cursor = Some(id.clone());
                self.reveal(&[id], cx);
                cx.notify();
            }
            None => {
                self.cursor = None;
                if by > 0 {
                    window.focus_next(cx)
                } else {
                    window.focus_prev(cx)
                }
                cx.notify();
            }
        }
    }

    fn take_cursor(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.cursor.clone() else { return };
        if self.asking.take().is_some() {
            cx.emit(CanvasEvent::Picked(id));
        } else if self.stress.is_some() {
            self.toggle_failure(&id, cx);
        } else {
            self.session.update(cx, |session, cx| session.toggle(&id, cx));
        }
        cx.notify();
    }

    fn cursor_style(&self, cx: &App) -> CursorStyle {
        match (&self.gesture, self.session.read(cx).tool) {
            (Gesture::Pan { .. }, _) => CursorStyle::ClosedHand,
            _ if self.space_held => CursorStyle::OpenHand,
            (Gesture::Resize { .. } | Gesture::Bend { .. }, _) => CursorStyle::Crosshair,
            (_, Tool::Pan) => CursorStyle::OpenHand,
            (_, Tool::Connect | Tool::Zone | Tool::Lasso | Tool::Note) => CursorStyle::Crosshair,
            _ if self.asking.is_some() => CursorStyle::Crosshair,
            _ if self.hovered.is_some() => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        }
    }

    /// Runs an edit and plays a sound if it changed anything.
    fn change(
        &mut self,
        sound: Sound,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Session, &mut Context<Session>) -> bool,
    ) {
        if self.session.update(cx, edit) {
            audio::play(sound, cx);
        }
    }

    /// Puts devices in order. When that is all of them, the view shows all of them, clear of
    /// the tools at the top.
    fn rearrange(&mut self, edit: fn(&mut Session, &mut Context<Session>) -> bool, cx: &mut Context<Self>) {
        let whole = self.session.read(cx).selected_devices().count() < 2;
        if self.session.update(cx, edit) {
            audio::play(Sound::Place, cx);
            if whole {
                self.fit(cx);
            }
        }
    }

    /// Deletes the selection. In the editor, the person first sees what rests on it.
    fn delete(&mut self, cx: &mut Context<Self>) {
        let ask = self.chrome;
        self.change(
            Sound::Delete,
            cx,
            |s, cx| if ask { s.ask_to_delete(cx) } else { s.delete_selection(cx) },
        );
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let at = self.pointer.filter(|p| {
            let (width, height) = self.window_size();
            p.x >= 0. && p.y >= 0. && p.x <= width && p.y <= height
        });
        let at = at.map(|p| self.flat(p));
        let view = self.in_sight();
        let done = self.session.update(cx, |session, cx| session.paste(at, view, cx));
        if done {
            audio::play(Sound::Place, cx);
            self.follow_selection(cx);
            return;
        }
        self.paste_picture(at.unwrap_or_else(|| self.middle()), cx);
    }

    fn duplicate(&mut self, cx: &mut Context<Self>) {
        let view = self.in_sight();
        self.change(Sound::Place, cx, |session, cx| session.duplicate(view, cx));
        self.follow_selection(cx);
    }

    fn follow_selection(&mut self, cx: &mut Context<Self>) {
        let ids = self.session.read(cx).selection().clone();
        self.follow_to(&ids, cx);
    }

    /// How many pictures have turned out not to be fit to show. For tests.
    pub fn refused_pictures(&self) -> usize {
        self.pictures.borrow().refused()
    }

    /// Reads pictures again whose reading was cut off, now that someone looks at them again.
    pub(super) fn retry_pictures(&mut self, cx: &mut Context<Self>) {
        if self.pictures.borrow_mut().try_again() {
            cx.notify();
        }
    }

    /// Puts a copied picture, such as a floor plan, under the drawing.
    fn paste_picture(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(item) = crate::clipboard::read(cx) else { return };
        // A spreadsheet offers its rows as a picture too.
        let rows = item.text().is_some_and(|text| text.trim().contains(['\t', '\n']));
        let picture = item.entries().iter().filter(|_| !rows).find_map(|e| match e {
            ClipboardEntry::Image(image) => Some(image.clone()),
            _ => None,
        });
        let Some(picture) = picture else { return cx.emit(CanvasEvent::PastedOther) };
        let session = self.session.downgrade();
        let read = cx.background_spawn(async move { nexmap_import::read_picture(picture.bytes()) });
        cx.spawn(async move |_, cx| {
            let read = read.await;
            let _ = session.update(cx, |session, cx| match read {
                Ok(picture) => {
                    let (width, height) = picture.on_canvas();
                    let area = Rect { x: at.x - width / 2., y: at.y - height / 2., width, height };
                    let Some(object) = CanvasObject::image(area, picture.href, Id::from("")) else { return };
                    session.add_object("Add picture", |layer_id| CanvasObject { layer_id, ..object }, cx);
                    if let Some(note) = picture.notes.into_iter().next() {
                        session.remark(note, cx);
                    }
                }
                Err(error) => session.remark(error.to_string(), cx),
            });
        })
        .detach();
    }

    fn look(&mut self, keyboard: bool, cx: &App) -> Look {
        let session = self.session.read(cx);
        Look {
            document: session.document().clone(),
            scene: self.scene.clone(),
            viewport: self.viewport,
            selection: session.selection().clone(),
            hovered: self.hovered.clone(),
            cursor: self.cursor.clone().filter(|_| keyboard),
            marquee: match self.gesture {
                Gesture::Marquee { from, to, .. } => Some(rect_between(from, to)),
                _ => None,
            },
            lasso: match &self.gesture {
                Gesture::Lasso { points, .. } => points.clone(),
                _ => Vec::new(),
            },
            connecting: match &self.gesture {
                Gesture::Connect { from, to } => Some((from.clone(), *to)),
                _ => None,
            },
            drafting: match self.gesture {
                Gesture::Zone { from, to } => Some(rect_between(from, to)),
                _ => None,
            },
            guides: self.guides.clone(),
            editing: self.editing.as_ref().map(|e| e.id.clone()),
            overlay: Overlay {
                colour: self.colour.clone(),
                picked: self.picked.clone(),
                stress: None,
                route: self.route.clone(),
                marks: self.marks.clone(),
                // Notes to oneself, which are not for whoever is shown the design.
                tasked: if self.chrome && watch::has_dots(cx) { self.tasked.clone() } else { Rc::default() },
                changed: self.changed.clone(),
                proposed: self.proposed.frame(cx.background_executor().now(), Motion::of(cx)).0,
            },
            blueprint: self.blueprint,
            hidden: Rc::default(),
            grows: None,
            veiled: 0.,
            marks: Marks::default(),
        }
    }

    /// Moves a glide on by one frame.
    fn advance(&mut self, now: Instant, motion: Motion, window: &mut Window) {
        let Some((from, to, start)) = self.glide else { return };
        let run = Run::new(Beat::Camera, start);
        if run.is_over(now, motion) {
            self.viewport = to;
            self.glide = None;
            return;
        }
        let ease = f64::from(run.way(now, motion));
        let mix = |a: f64, b: f64| a + (b - a) * ease;
        // Zoom evenly by ratio, or zooming out would seem to rush at the end.
        let scale = from.scale * (to.scale / from.scale).powf(ease);
        self.viewport = Viewport {
            scale,
            offset: Point { x: mix(from.offset.x, to.offset.x), y: mix(from.offset.y, to.offset.y) },
        };
        motion::go_on(window);
    }

    /// What a screen reader says about the canvas.
    fn spoken(&self, cx: &App) -> SharedString {
        let session = self.session.read(cx);
        let document = session.document();
        if let Some(d) = self.cursor.as_ref().and_then(|id| document.devices.get(id.as_str())) {
            let links = document.links.iter().filter(|l| l.touches(&d.id)).count();
            let chosen = if session.selection().contains(&d.id) { ", selected" } else { "" };
            let broken = if self.marks.broken.contains(&d.id) { ", breaks a rule" } else { "" };
            let holds = if self.marks.holds.contains_key(&d.id) { ", a rule depends on it" } else { "" };
            let tasks = if self.tasked.contains(&d.id) { ", has tasks" } else { "" };
            return format!(
                "{}, {}, {links} {}{broken}{holds}{tasks}{chosen}",
                nexmap_engine::topology::display_name(d),
                described(d),
                if links == 1 { "link" } else { "links" }
            )
            .into();
        }
        format!("{} devices, {} links", document.devices.len(), document.links.len()).into()
    }
}

/// An edit to run from a shortcut or button, with the sound it makes.
fn edit(
    edit: fn(&mut Session, &mut Context<Session>) -> bool,
    sound: Sound,
) -> impl FnOnce(&mut Canvas, &mut Context<Canvas>) {
    move |this, cx| this.change(sound, cx, edit)
}

/// Moves the edges a grip holds, never past the opposite ones.
fn resized(start: Rect, grip: (i8, i8), to: Point) -> Rect {
    const LEAST: f64 = 24.;
    let axis = |low: f64, long: f64, side: i8, to: f64| match side {
        -1 => {
            let high = low + long;
            let low = to.min(high - LEAST);
            (low, high - low)
        }
        1 => (low, (to - low).max(LEAST)),
        _ => (low, long),
    };
    let (x, width) = axis(start.x, start.width, grip.0, to.x);
    let (y, height) = axis(start.y, start.height, grip.1, to.y);
    Rect { x, y, width, height }
}

/// Which leg of a path is nearest a point.
fn nearest_leg(path: &[Point], p: Point) -> usize {
    let far = |a: Point, b: Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let square = (dx * dx + dy * dy).max(1e-9);
        let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / square).clamp(0., 1.);
        (a.x + dx * t - p.x).hypot(a.y + dy * t - p.y)
    };
    let legs = path.windows(2).enumerate().map(|(i, l)| (i, far(l[0], l[1])));
    legs.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(i, _)| i)
}

fn rect_between(a: Point, b: Point) -> Rect {
    Rect { x: a.x.min(b.x), y: a.y.min(b.y), width: (a.x - b.x).abs(), height: (a.y - b.y).abs() }
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renew_scene(cx);
        let now = cx.background_executor().now();
        let motion = Motion::of(cx);
        self.advance(now, motion, window);
        let focused = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let mut look = self.look(focused, cx);
        if let Some(stress) = &mut self.stress {
            let (frame, moving) = stress.frame(now, motion);
            look.overlay.stress = Some(frame);
            if moving {
                motion::go_on(window);
            }
        }
        let covered = self.covered;
        let document = look.document.clone();
        let frame = self.moves.frame(&document, &self.scene, now, motion);
        let ring = self.cursor.as_ref().and_then(|id| self.scene.node(id)).map(|n| n.tile);
        let links = self.route.as_ref().map_or(0, |r| r.links.len());
        let (marks, signing) = self.signs.frame(ring, links, now, motion);
        if frame.moving || signing || self.proposed.frame(now, motion).1 {
            motion::go_on(window);
        }
        look.marks = marks;
        let layers: Vec<(Look, Part, f32)> = frame
            .layers
            .into_iter()
            .map(|layer| {
                let part = Part { only: layer.only, scale: layer.scale };
                (
                    Look {
                        document: layer.document,
                        scene: layer.scene,
                        marks: look.marks.clone(),
                        ..self.look(focused, cx)
                    },
                    part,
                    layer.clear,
                )
            })
            .collect();
        (look.hidden, look.grows, look.veiled) = (frame.hidden, frame.grows, frame.veiled);
        if let Some(scene) = frame.scene {
            look.scene = scene;
        }
        // The view is only sure once the room is known, and what is drawn over must have the same.
        let view = Rc::new(Cell::new(self.viewport));
        let layers = layers.into_iter().map(|(mut look, part, clear)| {
            let (view, sprites) = (view.clone(), self.sprites.clone());
            let layer = canvas(
                move |_, _, _| {
                    look.viewport = view.get();
                    look
                },
                move |bounds, look, window, cx| {
                    if !covered {
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            paint_layer(&look, &part, &mut sprites.borrow_mut(), bounds, window, cx);
                        });
                    }
                },
            );
            div().absolute().inset_0().opacity(clear).child(layer.size_full())
        });
        let layers: Vec<_> = layers.collect();
        let known = self.bounds.clone();
        let (sprites, pictures) = (self.sprites.clone(), self.pictures.clone());
        let this = cx.weak_entity();

        let surface = div()
            .id("canvas")
            .debug_selector(|| "canvas".into())
            .key_context("Canvas")
            .track_focus(&self.focus)
            .role(Role::Canvas)
            .aria_label("Diagram")
            .aria_value(self.spoken(cx))
            .size_full()
            .overflow_hidden()
            .cursor(self.cursor_style(cx))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.drag(event, cx)))
            .map(|el| {
                [MouseButton::Left, MouseButton::Middle, MouseButton::Right].into_iter().fold(
                    el,
                    |el, button| {
                        el.on_mouse_up(
                            button,
                            cx.listener(|this, _, window, cx| this.release(Some(window), cx)),
                        )
                        .on_mouse_up_out(button, cx.listener(|this, _, _, cx| this.release(None, cx)))
                    },
                )
            })
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                let idle = matches!(this.gesture, Gesture::None);
                if !over && idle && this.hovered.take().is_some() {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event, _, cx| this.scroll(event, cx)))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                (this.glide, this.fitted_to) = (None, None);
                let (factor, at) = (1. + f64::from(event.delta), this.local(event.position));
                this.viewport.zoom(factor, at, this.least());
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "space" && !this.space_held {
                    (this.space_held, this.space_used) = (true, false);
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    this.space_held = false;
                    // Space held for a drag moves the view. Tapped, it is a click.
                    if !this.space_used {
                        this.take_cursor(cx);
                    }
                    cx.notify();
                }
            }))
            .map(|el| {
                macro_rules! on {
                    ($el:expr, $($action:ident => $run:expr;)*) => {
                        $el$(.on_action(cx.listener(|this, _: &$action, _, cx| {
                            #[allow(clippy::redundant_closure_call)]
                            ($run)(this, cx);
                        })))*
                    };
                }
                let el = on!(el,
                    Undo => edit(Session::undo, Sound::Undo);
                    Redo => edit(Session::redo, Sound::Redo);
                    Delete => Self::delete;
                    Duplicate => Self::duplicate;
                    Group => edit(Session::group, Sound::Toggle);
                    Ungroup => edit(Session::ungroup, Sound::Toggle);
                    ToggleLock => edit(Session::toggle_lock, Sound::Toggle);
                    BringToFront => edit(|s, cx| s.restack(true, cx), Sound::Press);
                    SendToBack => edit(|s, cx| s.restack(false, cx), Sound::Press);
                    TidyUp => |this: &mut Self, cx: &mut Context<Self>| this.rearrange(Session::tidy, cx);
                    ArrangeInRows => |this: &mut Self, cx: &mut Context<Self>| {
                        this.rearrange(Session::lay_out, cx);
                    };
                    AlignLeft => edit(|s, cx| s.align(Edge::Left, cx), Sound::Snap);
                    AlignCentre => edit(|s, cx| s.align(Edge::Centre, cx), Sound::Snap);
                    AlignRight => edit(|s, cx| s.align(Edge::Right, cx), Sound::Snap);
                    AlignTop => edit(|s, cx| s.align(Edge::Top, cx), Sound::Snap);
                    AlignMiddle => edit(|s, cx| s.align(Edge::Middle, cx), Sound::Snap);
                    AlignBottom => edit(|s, cx| s.align(Edge::Bottom, cx), Sound::Snap);
                    DistributeAcross => edit(|s, cx| s.distribute(Direction::Across, cx), Sound::Snap);
                    DistributeDown => edit(|s, cx| s.distribute(Direction::Down, cx), Sound::Snap);
                );
                let el = on!(el,
                    Cancel => Self::cancel;
                    Fit => Self::fit;
                    ZoomToSelection => Self::zoom_to_selection;
                    ToggleDevice => Self::take_cursor;
                    Paste => Self::paste;
                    ZoomIn => |this: &mut Self, cx: &mut Context<Self>| this.zoom(1.25, cx);
                    ZoomOut => |this: &mut Self, cx: &mut Context<Self>| this.zoom(0.8, cx);
                    ActualSize => |this: &mut Self, cx: &mut Context<Self>| this.zoom(1. / this.scale(), cx);
                    SelectAll => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |session, cx| session.select_all(cx));
                    };
                    Copy => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |session, cx| session.copy(cx));
                    };
                    Cut => |this: &mut Self, cx: &mut Context<Self>| {
                        if this.session.update(cx, |s, cx| s.copy(cx)) {
                            this.delete(cx);
                        }
                    };
                    SelectTool => |this: &mut Self, cx: &mut Context<Self>| this.choose_tool(Tool::Select, cx);
                    LassoTool => |this: &mut Self, cx: &mut Context<Self>| this.choose_tool(Tool::Lasso, cx);
                    PanTool => |this: &mut Self, cx: &mut Context<Self>| this.choose_tool(Tool::Pan, cx);
                    ConnectTool => |this: &mut Self, cx: &mut Context<Self>| this.choose_tool(Tool::Connect, cx);
                    NoteTool => |this: &mut Self, cx: &mut Context<Self>| this.choose_tool(Tool::Note, cx);
                    ZoneTool => |this: &mut Self, cx: &mut Context<Self>| this.choose_tool(Tool::Zone, cx);
                );
                on!(el,
                    NudgeLeft => |this: &mut Self, cx: &mut Context<Self>| this.nudge(-1., 0., cx);
                    NudgeRight => |this: &mut Self, cx: &mut Context<Self>| this.nudge(1., 0., cx);
                    NudgeUp => |this: &mut Self, cx: &mut Context<Self>| this.nudge(0., -1., cx);
                    NudgeDown => |this: &mut Self, cx: &mut Context<Self>| this.nudge(0., 1., cx);
                    ShoveLeft => |this: &mut Self, cx: &mut Context<Self>| this.nudge(-5., 0., cx);
                    ShoveRight => |this: &mut Self, cx: &mut Context<Self>| this.nudge(5., 0., cx);
                    ShoveUp => |this: &mut Self, cx: &mut Context<Self>| this.nudge(0., -5., cx);
                    ShoveDown => |this: &mut Self, cx: &mut Context<Self>| this.nudge(0., 5., cx);
                    AddTwin => |this: &mut Self, cx: &mut Context<Self>| {
                        let one = this.session.read(cx).selected_devices().next().map(|d| d.id.clone());
                        match one {
                            Some(id) => this.change(Sound::Place, cx, |s, cx| s.add_twin(&id, cx)),
                            None => this.session.update(cx, |s, cx| s.remark("Select a device first.", cx)),
                        }
                    };
                    AssignAddresses => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |s, cx| s.assign_addresses(cx));
                    };
                    SegmentSelection => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |s, cx| s.segment(cx));
                    };
                    AddressPorts => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |s, cx| s.address_ports(cx));
                    };
                    JoinTogether => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |s, cx| s.weave(cx));
                    };
                    JoinToHub => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |s, cx| s.join_to_hub(cx));
                    };
                    ConnectToInternet => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |s, cx| s.connect_to_internet(cx));
                    };
                    RouteAround => |this: &mut Self, cx: &mut Context<Self>| {
                        this.session.update(cx, |s, cx| s.route_around(cx));
                    };
                    ToggleIsometric => |this: &mut Self, cx: &mut Context<Self>| {
                        let plane = if this.plane == Plane::Iso { Plane::Flat } else { Plane::Iso };
                        this.set_plane(plane, cx);
                    };
                    ToggleRackGear => |this: &mut Self, cx: &mut Context<Self>| this.toggle_rack_gear(cx);
                    LeaveSite => |this: &mut Self, cx: &mut Context<Self>| {
                        if !this.session.update(cx, |s, cx| s.leave_focus(cx)) {
                            this.session.update(cx, |s, cx| s.remark("The whole design is shown already.", cx));
                        }
                    };
                    ToggleBlueprint => |this: &mut Self, cx: &mut Context<Self>| {
                        this.set_blueprint(!this.blueprint, cx);
                    };
                    ToggleStressTest => |this: &mut Self, cx: &mut Context<Self>| {
                        if this.stress.is_some() { this.end_stress_test(cx) } else { this.start_stress_test(cx) }
                    };
                    ToggleMinimap => |this: &mut Self, cx: &mut Context<Self>| {
                        let shown = !this.minimap;
                        settings::change(cx, |s| s.minimap = shown);
                    };
                    ToggleGridSnap => |this: &mut Self, cx: &mut Context<Self>| {
                        let snap = !this.grid_snap;
                        settings::change(cx, |s| s.snap = snap);
                    };
                )
            })
            .on_action(cx.listener(|this, _: &NextDevice, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousDevice, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &Rename, window, cx| {
                let chosen: Vec<Id> = this.session.read(cx).selection().iter().take(2).cloned().collect();
                match chosen.as_slice() {
                    [only] => this.edit_text(only, window, cx),
                    [] => {}
                    // The one it would name may be out of sight.
                    _ => this.session.update(cx, |session, cx| {
                        session.notice("Choose one thing only to change its name.", cx)
                    }),
                }
            }))
            .on_action(cx.listener(|this, _: &OpenMenu, window, cx| {
                let selection = this.session.read(cx).selection().clone();
                let area = this.scene.area_of(&selection);
                let at = area.map_or(this.centre(), |a| this.viewport.to_screen(a.center()));
                this.open_menu(at, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddDevice, window, cx| {
                this.open_add_beside(window, cx);
            }))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let before = known.replace(bounds);
                        if before.size != bounds.size && bounds.size.width > px(0.) {
                            // The room is known only now, so this frame is drawn right
                            // and the view is kept for the next one.
                            let size = (bounds.size.width.into(), bounds.size.height.into());
                            let view = this.read_with(cx, |this, _| match this.filled {
                                Some(area) => Some(Viewport::fill(area, size)),
                                None => Some(this.view_of(this.fitted_to?, size)),
                            });
                            if let Ok(Some(view)) = view {
                                look.viewport = view;
                                cx.defer(move |cx| {
                                    let _ = this.update(cx, |this, cx| {
                                        (this.viewport, this.glide) = (view, None);
                                        cx.notify();
                                    });
                                });
                            }
                        }
                        view.set(look.viewport);
                        look
                    },
                    move |bounds, look, window, cx| {
                        if covered {
                            return;
                        }
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            paint(
                                &look,
                                &mut sprites.borrow_mut(),
                                &pictures,
                                bounds,
                                window,
                                cx,
                            );
                        });
                    },
                )
                .size_full(),
            );

        // Fields and menus are beside the surface, not inside it, so that typing
        // in them never sets off a single-letter shortcut.
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(surface)
            .children(layers)
            .when(!self.moves.is_gliding(), |el| el.children(self.grips(cx)))
            .when(self.chrome && !covered && self.scene.is_empty() && self.at_rest(), |el| {
                el.child(self.welcome(cx))
            })
            .when(self.chrome && !covered, |el| el.children(self.floating(window, cx)))
            .children(self.editor_field(cx))
            .children(self.open_popup(cx))
            .when(focused, |el| {
                el.child(div().absolute().inset_0().border_2().border_color(cx.theme().ring.opacity(0.6)))
            })
    }
}

impl crate::beneath::Beneath for Canvas {
    fn something_at(&self, at: gpui_kit::Point<Pixels>, cx: &App) -> bool {
        let at = self.local(at);
        self.object_at(at, false).or_else(|| self.loose_picture_at(at, cx)).is_some()
    }

    fn is_framing(&self) -> bool {
        self.hovered.is_some()
    }

    fn carry(&mut self, by: gpui_kit::Point<Pixels>, cx: &mut Context<Self>) {
        self.viewport.pan(by.x.into(), by.y.into());
        (self.glide, self.fitted_to) = (None, None);
        cx.notify();
    }

    fn stands(&self, cx: &App) -> String {
        let session = self.session.read(cx);
        let mut chosen: Vec<_> = session.selection().iter().map(ToString::to_string).collect();
        chosen.sort();
        let failed = self.stress.as_ref().map_or(0, |s| s.failed.len());
        let revision = session.editor().revision();
        format!("{:?} {chosen:?} {failed} {revision:?} {}", self.viewport, self.popup.is_some())
    }
}
