//! Rooms, or areas as the code calls them, on the stage and beside it: racks put into them, moved,
//! closed and looked at alone, and what is known about each.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::find::Target as Standing;
use nexmap_model::{Document, Id, LocationKind, Point, PostType, Rect};
use nexmap_plan::places;
use nexmap_rack::{
    areas::{self, AreaRow, NOWHERE},
    budget::{power_words, weight_words},
    layout::{AISLE_MM, Shown, cabinet_size},
    mounting::{self, Facing, millimetres, on_wall},
    power::kilowatts,
    schedules::Scope,
};

use super::{
    bits::{fact, key, row, section, segments, tool},
    dialogs::Dialog,
    floor::{Floor, Hit},
    inspector::Field,
    library::element_name,
    palette::hex,
    picture::RackRow,
    room_list::Home,
    rooms::{Later, Named, fill, lengths},
    view::{Gesture, RackDesigner, Schedule},
    zones,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::Viewport,
    theme::MONO,
    ui::{Tone, eyebrow, name_field},
};

/// More places than this are found in the Places panel instead.
const MOST_PLACES: usize = 200;

/// What the lists cover.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Covers {
    Rack(Id),
    Area(Option<Id>),
    All,
}

impl Covers {
    pub fn scope(&self) -> Scope<'_> {
        match self {
            Self::Rack(id) => Scope::Rack(id.as_str()),
            Self::Area(place) => Scope::Area(place.as_ref().map(Id::as_str)),
            Self::All => Scope::All,
        }
    }
}

/// A new area on its way.
pub struct AreaForm {
    name: Entity<InputState>,
    /// The place round it, when it is in one.
    pub(super) home: Home,
    colour: Option<&'static str>,
    /// The racks there are without a room, and any other that was asked for.
    racks: Vec<(Id, SharedString, bool)>,
    _events: Subscription,
}

/// One area in the overview.
pub(super) struct Card {
    row: AreaRow,
    picture: Rc<RackRow>,
}

/// Where something in the hand would go.
struct Landing {
    area: Option<usize>,
    before: Option<Id>,
    /// The place along the floor.
    at: f64,
}

impl RackDesigner {
    /// The racks as they stand now, with the areas that are closed or empty.
    pub(super) fn arrange(&self, cx: &App) -> Floor {
        Floor::arranged(self.session.read(cx).document(), &self.closed_now())
    }

    /// Which areas are closed. None in the room, which has walls instead.
    pub(super) fn closed_now(&self) -> Shown {
        if self.space.on { Shown::default() } else { self.shown.clone() }
    }

    /// The area that is looked at alone.
    pub(super) fn focused(&self) -> Option<usize> {
        self.floor.area_with(self.zone.as_ref()?.as_ref()).filter(|_| !self.single)
    }

    /// Whether a rack is on the stage.
    pub(super) fn sees(&self, rack: usize) -> bool {
        super::paint::shows(&self.floor, self.only(), self.focused(), rack)
    }

    /// The place of the area a rack is in.
    pub(super) fn area_of_rack(&self, rack: usize) -> Option<Option<Id>> {
        self.floor.row.area_of(rack).and_then(|a| self.floor.area(a)).map(|a| a.place.clone())
    }

    /// The name of an area or a rack at a place on the floor.
    pub(super) fn name_at(&self, at: Point, view: Viewport) -> Option<Hit> {
        let stage = self.camera.borrow().bounds.size.width.into();
        let p = view.to_screen(at);
        let floor_y = view.to_screen(Point { x: 0., y: self.floor.row.height }).y;
        if p.y > floor_y + 4. && p.y < floor_y + zones::FOOT_PX - 4. {
            let plate = (0..self.floor.racks.len()).filter(|i| self.sees(*i)).find(|i| {
                self.floor.cabinet(*i).is_some_and(|c| at.x >= c.x - 30. && at.x <= c.x + c.width + 30.)
            });
            if let Some(rack) = plate {
                return Some(Hit::Plate(rack));
            }
        }
        let (area, tool) = match self.focused() {
            // The others are not there while one is looked at alone.
            Some(only) => {
                let mut one = zones::at(&self.floor, self.work.as_deref(), view, self.cables, stage, p);
                one = one.filter(|(area, _)| *area == only);
                one?
            }
            None => zones::at(&self.floor, self.work.as_deref(), view, self.cables, stage, p)?,
        };
        Some(tool.map_or(Hit::Area(area), |tool| Hit::Tool(area, tool)))
    }

    /// The box of an area on the stage, in pixels.
    fn area_frame(&self, area: usize) -> Option<Rect> {
        let view = self.camera.borrow().view;
        Some(zones::frame(&self.floor, self.work.as_deref(), view, self.cables, self.floor.area(area)?))
    }

    /// The room under a place in the window, also between its racks.
    pub(super) fn room_under(&self, at: gpui_kit::Point<Pixels>) -> Option<Option<Id>> {
        let p = self.local(at);
        let area = if self.space.on {
            self.floor_area(p)
        } else {
            let mut areas = 0..self.floor.row.areas.len();
            areas.find(|i| {
                let shown = self.focused().is_none_or(|only| only == *i) && self.only().is_none();
                shown && self.area_frame(*i).is_some_and(|f| f.contains(p))
            })
        };
        self.floor.area(area?).map(|a| a.place.clone())
    }

    /// Brings the room whose details show onto the stage.
    pub(super) fn bring_room_into_view(&mut self) {
        let Some(area) = self.area.as_ref().and_then(|a| self.floor.area_with(a.as_ref())) else { return };
        let Some(frame) = self.area_frame(area) else { return };
        let mut camera = self.camera.borrow_mut();
        let width = f64::from(camera.bounds.size.width);
        if self.space.on || width <= 0. || (frame.x >= 0. && frame.x + frame.width <= width) {
            return;
        }
        // Its left edge, where the name is, matters most.
        let x = if frame.width + 48. > width { 24. } else { (width - frame.width) / 2. };
        camera.view.offset.x += x - frame.x;
    }

    // ---- the pointer -----------------------------------------------------

    /// A press on an area's name. Returns whether it is dealt with, rather than the start
    /// of a drag.
    pub(super) fn press_area(
        &mut self,
        area: usize,
        at: Point,
        clicks: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(zone) = self.floor.area(area).cloned() else { return true };
        let (view, stage) = {
            let camera = self.camera.borrow();
            (camera.view, f64::from(camera.bounds.size.width))
        };
        let frame = zones::frame(&self.floor, self.work.as_deref(), view, self.cables, &zone);
        if zones::on_mark(frame, &zone, stage, view.to_screen(at)) || (zone.closed && clicks == 2) {
            self.fold_area(zone.place, cx);
            return true;
        }
        if let (2, Some(place)) = (clicks, &zone.place) {
            // Once the button is up: a press gives the stage the keyboard.
            self.later = Some(Later::Name(Named::Room(place.clone())));
            return true;
        }
        audio::play(Sound::Select, cx);
        self.choose_area(zone.place, cx);
        false
    }

    fn landing(&self, x: f64, moving: &[usize]) -> Option<Landing> {
        let areas = &self.floor.row.areas;
        let near = |a: &Rect| (a.x - x).max(x - a.x - a.width).max(0.);
        let area = match self.focused() {
            Some(area) => Some(area),
            None => (0..areas.len()).min_by(|a, b| near(&areas[*a].rect).total_cmp(&near(&areas[*b].rect))),
        };
        let zone = area.and_then(|i| areas.get(i));
        let range = zone.map_or(0..self.floor.racks.len(), |z| z.racks.clone());
        let mut last = None;
        for i in range.filter(|i| !moving.contains(i)) {
            let Some(cabinet) = self.floor.cabinet(i) else { continue };
            if cabinet.center().x > x {
                let before = self.floor.racks.get(i).cloned();
                return Some(Landing { area, before, at: cabinet.x - AISLE_MM / 2. });
            }
            last = Some(cabinet.x + cabinet.width + AISLE_MM / 2.);
        }
        let at = last.or_else(|| Some(zone?.rect.center().x))?;
        Some(Landing { area, before: None, at })
    }

    /// Where an area let go at `x` comes to stand among the others.
    fn area_landing(&self, x: f64, area: usize) -> Option<usize> {
        let rooms = self.floor.row.areas.iter().enumerate();
        let mut rooms = rooms.filter(|(_, a)| a.place.is_some());
        rooms.clone().find(|(i, _)| *i == area)?;
        let before = |(i, a): &(usize, &nexmap_rack::layout::Zone)| *i != area && a.rect.center().x < x;
        Some(rooms.by_ref().filter(before).count())
    }

    /// What the stage marks while a rack or an area is in the hand.
    pub(super) fn drop_mark(&self) -> Option<(Option<usize>, f64)> {
        match self.gesture {
            Gesture::Rack { rack, to, .. } => self.landing(to.x, &self.in_hand(rack)).map(|l| (l.area, l.at)),
            Gesture::Area { area, to } => {
                let to = self.area_landing(to.x, area)?;
                let rooms = self.floor.row.areas.iter().enumerate();
                let rooms: Vec<Rect> =
                    rooms.filter(|(i, a)| *i != area && a.place.is_some()).map(|(_, a)| a.rect).collect();
                let half = nexmap_rack::layout::AREA_GAP_MM / 2.;
                let at = match rooms.get(to) {
                    Some(next) => next.x - half,
                    None => rooms.last().map(|r| r.x + r.width + half)?,
                };
                Some((None, at))
            }
            _ => None,
        }
    }

    /// The outline and the name of what is in the hand.
    pub(super) fn held(&self) -> Vec<(Rect, Option<SharedString>)> {
        match self.gesture {
            Gesture::Rack { rack, grab, to } => {
                let Some(model) = self.floor.rack(rack) else { return Vec::new() };
                let (width, height) = cabinet_size(model);
                let first = Rect { x: to.x - grab.x, y: to.y - grab.y, width, height };
                let many = self.in_hand(rack).len();
                let name = if many > 1 { format!("{many} racks") } else { model.name.clone() };
                // The others show as edges behind the one that is held.
                let more = (1..many.min(4)).map(|i| {
                    let by = i as f64 * 70.;
                    (Rect { x: first.x + by, y: first.y - by * 0.6, ..first }, None)
                });
                [(first, Some(name.into()))].into_iter().chain(more).collect()
            }
            Gesture::Area { area, to } => {
                let Some(zone) = self.floor.area(area) else { return Vec::new() };
                let (width, height) = (zone.rect.width.min(1200.), 260.);
                let name = areas::name(self.document(), zone.place.as_ref());
                let place = Rect { x: to.x - width / 2., y: to.y - height / 2., width, height };
                vec![(place, Some(name.into()))]
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn drop_rack(&mut self, rack: usize, to: Point, cx: &mut Context<Self>) {
        let moving = self.in_hand(rack);
        let Some(landing) = self.landing(to.x, &moving) else { return };
        let ids: Vec<Id> = moving.iter().filter_map(|i| self.floor.racks.get(*i).cloned()).collect();
        let own = self.floor.row.area_of(rack);
        let zone = landing.area.and_then(|a| self.floor.area(a));
        let place = zone.and_then(|a| a.place.clone());
        let next = self.floor.racks.get(rack + 1).filter(|_| self.floor.row.area_of(rack + 1) == own);
        if ids.len() == 1 && landing.area == own && landing.before.as_ref() == next {
            return;
        }
        let moved = moving.iter().any(|i| self.floor.row.area_of(*i) != landing.area);
        // Among racks that are in rows, it joins the row it is let go in.
        let rows = zone.is_some_and(|z| !z.rows.is_empty());
        let beside = landing.before.clone().or_else(|| {
            let range = zone?.racks.clone();
            range.rev().find(|i| !moving.contains(i)).and_then(|i| self.floor.racks.get(i).cloned())
        });
        let exact = beside.filter(|_| rows).and_then(|b| self.document().racks.get(b.as_str()));
        match exact.map(|r| r.location_id.clone()) {
            Some(exact) => self.put_exactly(ids, place, exact, landing.before, moved, cx),
            None => self.put_in_area(ids, place, landing.before, moved, cx),
        }
    }

    pub(super) fn drop_area(&mut self, area: usize, to: Point, cx: &mut Context<Self>) {
        let Some(to) = self.area_landing(to.x, area) else { return };
        let Some(place) = self.floor.area(area).and_then(|a| a.place.clone()) else { return };
        if self.edit("Move room", cx, |d| {
            areas::move_area(d, &place, to);
        }) {
            audio::play(Sound::Place, cx);
        }
    }

    // ---- what areas can do -----------------------------------------------

    /// Puts racks in an area, or in none. `moved` says so afterwards.
    pub(super) fn put_in_area(
        &mut self,
        racks: Vec<Id>,
        place: Option<Id>,
        before: Option<Id>,
        moved: bool,
        cx: &mut Context<Self>,
    ) {
        let mut lost = 0;
        if self.edit("Move rack", cx, |d| lost = areas::put(d, &racks, place.as_ref(), before.as_ref())) {
            self.say_moved(&racks, place, lost, moved, cx);
        }
    }

    /// Puts racks in one row of an area, or beside those that are in none.
    fn put_exactly(
        &mut self,
        racks: Vec<Id>,
        place: Option<Id>,
        exact: Option<Id>,
        before: Option<Id>,
        moved: bool,
        cx: &mut Context<Self>,
    ) {
        let mut lost = 0;
        if self.edit("Move rack", cx, |d| lost = areas::stand(d, &racks, exact.as_ref(), before.as_ref())) {
            self.say_moved(&racks, place, lost, moved, cx);
        }
    }

    fn say_moved(
        &mut self,
        racks: &[Id],
        place: Option<Id>,
        lost: usize,
        moved: bool,
        cx: &mut Context<Self>,
    ) {
        // The room they came from still shows, and the one they are in now has to.
        if self.zone.as_ref().is_some_and(|zone| *zone != place) {
            self.zone = None;
            self.refit(cx);
        }
        audio::play(Sound::Place, cx);
        if !moved {
            return;
        }
        let what = match racks {
            [one] => self.document().racks.get(one.as_str()).map_or("the rack".into(), |r| r.name.clone()),
            many => format!("{} racks", many.len()),
        };
        let to = match &place {
            Some(place) => format!("Moved {what} to {}.", areas::name(self.document(), Some(place))),
            None if racks.len() == 1 => format!("{what} is in no room now."),
            None => format!("{what} are in no room now."),
        };
        self.say_done(format!("{to}{}", lengths(lost)), cx);
    }

    /// Shows what is known about an area.
    pub fn choose_area(&mut self, place: Option<Id>, cx: &mut Context<Self>) {
        self.clear_selection(cx);
        self.area = Some(place);
        self.tab = super::view::Tab::Details;
        cx.notify();
    }

    /// Reads the row again after areas were opened, closed or made.
    pub(super) fn rearrange(&mut self, cx: &mut Context<Self>) {
        self.floor = std::rc::Rc::new(self.arrange(cx));
        self.hover = None;
        self.draw_overview();
        let mut camera = self.camera.borrow_mut();
        camera.auto = true;
        camera.glide = None;
        drop(camera);
        self.think(cx);
        cx.notify();
    }

    /// Closes an area to its name, or opens it.
    pub fn fold_area(&mut self, place: Option<Id>, cx: &mut Context<Self>) {
        if self.space.on {
            return self.say(
                "Rooms close to their names in the flat view. In 3D, look at one alone.",
                Tone::Info,
                cx,
            );
        }
        match self.shown.closed.iter().position(|p| *p == place) {
            Some(at) => drop(self.shown.closed.remove(at)),
            None => self.shown.closed.push(place),
        }
        audio::play(Sound::Toggle, cx);
        self.rearrange(cx);
    }

    /// Looks at one area, or at all of them.
    pub fn look_at_area(&mut self, place: Option<Option<Id>>, cx: &mut Context<Self>) {
        if let Some(place) = &place {
            self.shown.closed.retain(|p| p != place);
            // The rack in hand is one of those that show.
            let area = self.floor.area_with(place.as_ref());
            let first = area
                .and_then(|a| self.floor.area(a))
                .and_then(|a| Some((a.racks.clone(), self.floor.racks.get(a.racks.start)?.clone())));
            if let Some((racks, first)) = first
                && self.active().is_none_or(|i| !racks.contains(&i))
            {
                self.rack = Some(first);
            }
            if let Some(area) = area {
                self.show_tab_of(area);
            }
        }
        self.zone = place;
        self.single = false;
        self.whole = false;
        audio::play(Sound::Toggle, cx);
        self.rearrange(cx);
        self.refit(cx);
    }

    /// Makes room for a rack that is about to be looked at: opens its area, and leaves
    /// another that hides it.
    pub(super) fn uncover(&mut self, rack: &Id, cx: &mut Context<Self>) {
        if self.shows_cards() {
            self.whole = false;
            self.cards = None;
            self.refit(cx);
        }
        let Some(place) = self.floor.place_of(rack).and_then(|i| self.area_of_rack(i)) else { return };
        if self.zone.as_ref().is_some_and(|zone| *zone != place) {
            self.zone = Some(place.clone());
            self.refit(cx);
        }
        if !self.space.on && self.shown.closed.contains(&place) {
            self.fold_area(place, cx);
        }
    }

    /// Whether any rack has a place.
    pub(super) fn has_areas(&self) -> bool {
        !self.floor.row.areas.is_empty()
    }

    /// The area commands are about: the chosen one, or that of the rack in hand.
    pub(super) fn area_meant(&self) -> Option<Option<Id>> {
        self.area.clone().or_else(|| self.active().and_then(|i| self.area_of_rack(i)))
    }

    pub(super) fn toggle_focus(&mut self, cx: &mut Context<Self>) {
        match (self.zone.is_some(), self.area_meant()) {
            (true, _) => self.look_at_area(None, cx),
            (_, Some(place)) => self.look_at_area(Some(place), cx),
            _ => self.no_areas(cx),
        }
    }

    pub(super) fn toggle_fold(&mut self, cx: &mut Context<Self>) {
        match self.area_meant() {
            Some(place) => {
                self.zone = None;
                self.fold_area(place, cx);
            }
            None => self.no_areas(cx),
        }
    }

    fn no_areas(&mut self, cx: &mut Context<Self>) {
        self.refuse("There are no rooms yet. Make one, and put racks in it.", cx);
    }

    /// The areas as cards, made again when the design has changed.
    pub(super) fn draw_overview(&mut self) {
        if !self.shows_cards() {
            self.cards = None;
            return;
        }
        let document = self.floor.document.clone();
        let cards = areas::area_rows(&document).into_iter().map(|row| {
            let mut own = Document::new("");
            own.racks.extend(document.racks.iter().filter(|r| row.racks.contains(&r.id)).cloned());
            let inside =
                |d: &&nexmap_model::Device| d.rack_id.as_ref().is_some_and(|r| row.racks.contains(r));
            own.devices.extend(document.devices.iter().filter(inside).cloned());
            Card { row, picture: Rc::new(RackRow::new(&own, false)) }
        });
        self.cards = Some(cards.collect());
    }

    /// Whether the overview is cards, one for each area, rather than one long row.
    pub(super) fn shows_cards(&self) -> bool {
        self.whole && !self.single && !self.space.on && self.has_areas()
    }

    pub(super) fn render_cards(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let wide = f32::from(self.camera.borrow().bounds.size.width);
        let across = ((wide - 24.) / 250.).floor().max(1.);
        let theme = cx.theme();
        let (border, muted, hover) = (theme.border, theme.muted_foreground, theme.foreground.opacity(0.35));
        let page = theme.background;
        let runs = |row: &AreaRow| match (row.runs, row.unmeasured) {
            (0, _) => None,
            (n, 0) => Some(format!("{n} to other rooms")),
            (n, m) => Some(format!("{n} to other rooms, {m} without a length")),
        };
        let bounds = self.camera.clone();
        div()
            .id("rack-overview")
            .key_context("RackStage")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            // The cards count their columns by the width the stage had.
            .child(
                canvas(move |b, _, _| bounds.borrow_mut().bounds.size.width = b.size.width, |_, (), _, _| {})
                    .w_full()
                    .h(px(0.)),
            )
            .p_3()
            .pb(px(72.))
            .flex()
            .flex_wrap()
            .content_start()
            .children(self.cards.iter().flatten().enumerate().map(|(i, card)| {
                let row = &card.row;
                let place = row.place.clone();
                let tint = row.colour.as_deref().and_then(hex);
                let menu = row.place.clone();
                let count = match (row.racks.len(), row.on_wall) {
                    (0, _) => "No racks yet".to_owned(),
                    (1, 0) => "1 rack".to_owned(),
                    (1, _) => "1 rack, on the wall".to_owned(),
                    (n, 0) => format!("{n} racks"),
                    (n, w) => format!("{n} racks, {w} on a wall"),
                };
                let facts = match row.racks.len() {
                    0 => "Click it, then add a rack".to_owned(),
                    _ => {
                        let mut facts = vec![format!("{}/{}U", row.used, row.height)];
                        if row.watts > 0. {
                            facts.push(kilowatts(row.watts));
                        }
                        if row.weight_kg > 0. {
                            facts.push(weight_words(row.weight_kg, row.gear, None));
                        }
                        facts.join(" · ")
                    }
                };
                div().w(relative(1. / across)).p_1p5().child(
                    div()
                        .id(("rack-overview-area", i))
                        .debug_selector(|| format!("overview-{}", row.name))
                        .role(Role::Button)
                        .aria_label(format!("{}, {count}. Look at it alone", row.name))
                        .tab_index(0)
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(border)
                        .bg(page)
                        .overflow_hidden()
                        .hover(|el| el.border_color(hover))
                        .focus_visible(|el| el.border_color(hover))
                        .child(div().h(px(3.)).w_full().bg(tint.unwrap_or(gpui_kit::transparent_black())))
                        .child(
                            div()
                                .px_3()
                                .pt_2()
                                .child(
                                    div()
                                        .truncate()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(row.name.clone()),
                                )
                                .child(
                                    div()
                                        .h(px(16.))
                                        .truncate()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(row.within.clone()),
                                ),
                        )
                        .child(div().h(px(150.)).px_3().pt_2().child(card.picture.clone().picture(4.)))
                        .child(
                            div()
                                .px_3()
                                .py_2()
                                .border_t_1()
                                .border_color(border)
                                .text_xs()
                                .text_color(muted)
                                .child(div().truncate().child(count))
                                .child(div().truncate().font_family(MONO).text_size(px(10.5)).child(facts))
                                .child(div().h(px(16.)).truncate().children(runs(row))),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                this.area = Some(menu.clone());
                                let entries = this.room_entries(&menu, cx);
                                this.show_menu(event.position, entries, window, cx);
                            }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.look_at_area(Some(place.clone()), cx);
                            this.area = Some(place.clone());
                        })),
                )
            }))
    }

    /// Everything at once, however small, and back.
    pub(super) fn toggle_overview(&mut self, cx: &mut Context<Self>) {
        let whole = !self.whole || self.single || self.zone.is_some();
        self.single = false;
        self.zone = None;
        self.whole = whole;
        self.draw_overview();
        audio::play(Sound::Toggle, cx);
        self.refit(cx);
    }

    /// The area that is looked at alone, by its place. Used by tests.
    pub fn area_in_view(&self) -> Option<&Option<Id>> {
        self.zone.as_ref()
    }

    /// The area whose name was pressed. Used by tests.
    pub fn chosen_area(&self) -> Option<&Option<Id>> {
        self.area.as_ref()
    }

    /// The middle of an area's name, on the floor. Used by tests.
    pub fn area_point(&self, place: Option<&str>) -> Option<Point> {
        let area = self.floor.area_with(place.map(Id::from).as_ref())?;
        let head = zones::head_box(self.area_frame(area)?, self.camera.borrow().bounds.size.width.into());
        Some(self.camera.borrow().view.to_scene(Point { x: head.x + 60., y: head.y + 20. }))
    }

    /// Where a rack is picked up, on the floor. Used by tests.
    pub fn plate_point(&self, rack: &str) -> Option<Point> {
        let cabinet = self.floor.cabinet(self.floor.place_of(&Id::from(rack))?)?;
        Some(Point { x: cabinet.center().x, y: cabinet.y + 12. })
    }

    // ---- a new area ------------------------------------------------------

    /// Asks for the name of a new room. The rack in hand goes into it if it has none.
    pub fn open_new_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let some = (self.picked.len() > 1).then(|| self.picked.clone());
        self.open_new_room(some, window, cx);
    }

    /// Asks for the name of a new room for these racks, or for the one in hand if it has
    /// none.
    pub(super) fn open_new_room(
        &mut self,
        some: Option<Vec<Id>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = cx.new(|cx| name_field(InputState::new(window, cx).placeholder("Server room")));
        let events = cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.make_area(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        let active = self.rack.clone();
        let racks = self.floor.racks.iter().enumerate().filter_map(|(i, id)| {
            let own = self.area_of_rack(i).flatten();
            let is_active = active.as_ref() == Some(id);
            let on = match &some {
                Some(some) => some.contains(id),
                None => is_active && own.is_none(),
            };
            // What is in a room already is offered only when it was asked for.
            (own.is_none() || is_active || on).then(|| {
                let name = self.floor.rack(i).map(|r| r.name.clone()).unwrap_or_default();
                (id.clone(), name.into(), on)
            })
        });
        let racks: Vec<_> = racks.collect();
        // Beside the other rooms, if they are all in one place.
        let mut homes = self.floor.row.areas.iter().filter_map(|a| {
            Some(self.document().locations.get(a.place.as_ref()?.as_str())?.parent_id.clone())
        });
        let first = homes.next().flatten();
        let inside = first.filter(|p| homes.all(|h| h.as_ref() == Some(p)));
        let home = Home::new(inside, window, cx);
        let form = AreaForm { name: name.clone(), home, colour: None, racks, _events: events };
        self.open_dialog(Dialog::Area(form), window, cx);
        name.update(cx, |name, cx| name.focus(window, cx));
    }

    /// Types the new area's name. Used by tests and pictures.
    pub fn name_new_area(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Area(form)) = &self.dialog {
            let (name, text) = (form.name.clone(), text.to_owned());
            name.update(cx, |name, cx| name.set_value(text, window, cx));
        }
    }

    /// Makes the area the open form describes.
    pub fn make_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Area(form)) = &self.dialog else { return };
        let name = form.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return self.refuse("Give the room a name first, such as Server room.", cx);
        }
        let racks: Vec<Id> = form.racks.iter().filter(|(.., on)| *on).map(|(id, ..)| id.clone()).collect();
        if form.home.lacks_name(cx) {
            return self.refuse("Give the new building or floor a name too, or choose another place.", cx);
        }
        let (inside, home) = (form.home.inside.clone(), form.home.made(cx));
        let colour = form.colour.map(str::to_owned);
        let mut made = None;
        let mut lost = 0;
        let done = self.edit("New room", cx, |d| {
            let home = home.map(|place| {
                let id = place.id.clone();
                d.locations.insert(place);
                id
            });
            let place = areas::make(d, &name, home.or(inside), colour);
            if !racks.is_empty() {
                lost = areas::put(d, &racks, Some(&place), None);
            }
            made = Some(place);
        });
        self.finish_dialog(window, cx);
        let Some(place) = made.filter(|_| done) else { return };
        audio::play(Sound::Place, cx);
        // The document is only read again when the edit's event arrives.
        self.edited(cx);
        self.zone = None;
        self.single = false;
        self.rearrange(cx);
        if self.dialog.is_none() {
            self.choose_area(Some(place), cx);
        }
        let hint = if racks.is_empty() { " Now add a rack to it, or drag one in." } else { "" };
        let lengths = if lost > 0 { " Cables that now run between rooms have no length." } else { "" };
        self.say_done(format!("Made {name}.{hint}{lengths}"), cx);
    }

    pub(super) fn render_area_form(&self, form: &AreaForm, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(eyebrow("Name", cx))
                    .child(Input::new(&form.name).aria_label("Name of the room")),
            )
            .child(div().flex().flex_col().gap_1p5().child(eyebrow("Colour, if you like", cx)).child(
                self.colours(
                    form.colour.unwrap_or_default(),
                    |this, value, cx| {
                        if let Some(Dialog::Area(form)) = &mut this.dialog {
                            form.colour = (form.colour != Some(value)).then_some(value);
                            cx.notify();
                        }
                    },
                    cx,
                ),
            ))
            .child(self.render_home(&form.home, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(eyebrow("Racks to put in it", cx))
                    .when(form.racks.is_empty(), |el| {
                        el.child(div().text_sm().text_color(muted).child(if self.floor.racks.is_empty() {
                            "There are none yet. You can add them once the room is there."
                        } else {
                            "Every rack has a room. You can drag them into this one once it is there."
                        }))
                    })
                    .child(div().flex().flex_wrap().gap_1p5().children(form.racks.iter().take(60).map(
                        |(id, name, on)| {
                            let at = id.clone();
                            Button::new(key("area-rack", element_name(id)))
                                .xsmall()
                                .map(|b| if *on { b.primary() } else { b.outline() })
                                .toggled(*on)
                                .label(name.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(Dialog::Area(form)) = &mut this.dialog {
                                        form.racks.iter_mut().filter(|r| r.0 == at).for_each(|r| r.2 = !r.2);
                                        cx.notify();
                                    }
                                }))
                        },
                    ))),
            )
    }

    /// The button that makes what the form says.
    pub(super) fn area_action(&self, form: &AreaForm, cx: &mut Context<Self>) -> Button {
        let empty = form.name.read(cx).value().trim().is_empty();
        Button::new("area-make")
            .primary()
            .label("Make room")
            .disabled(empty)
            .on_click(cx.listener(|this, _, window, cx| this.make_area(window, cx)))
    }

    // ---- beside the stage ------------------------------------------------

    /// Says that only one area shows, with the way back.
    pub(super) fn render_focus_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let zone = self.floor.area(self.focused()?)?;
        let theme = cx.theme();
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .pl_3()
                .pr_1p5()
                .py_1()
                .rounded(px(5.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .text_sm()
                .debug_selector(|| "rack-focus".into())
                .occlude()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(areas::name(self.document(), zone.place.as_ref())),
                )
                .child(
                    Button::new("rack-all-areas")
                        .outline()
                        .xsmall()
                        .label("Show all rooms")
                        .on_click(cx.listener(|this, _, _, cx| this.look_at_area(None, cx))),
                ),
        )
    }

    /// Where a rack is: its area, and the floor or the wall.
    pub(super) fn render_whereabouts(&self, id: &Id, cx: &mut Context<Self>) -> Div {
        let Some(rack) = self.document().racks.get(id.as_str()) else { return div() };
        let area = areas::area_of(self.document(), rack);
        let label = area.map_or(NOWHERE.to_owned(), |l| areas::name(self.document(), Some(&l.id)));
        let own = area.map(|l| l.id.clone());
        let this = cx.entity().downgrade();
        let mut rooms: Vec<(Id, String)> = places::paths(self.document());
        // Rooms first, as that is what an area mostly is.
        let is_room = |id: &Id| {
            self.document().locations.get(id.as_str()).is_some_and(|l| l.kind == LocationKind::Room)
        };
        rooms.retain(|(id, _)| {
            self.document().locations.get(id.as_str()).is_some_and(|l| l.kind != LocationKind::Row)
        });
        rooms.sort_by_key(|(id, _)| !is_room(id));
        rooms.truncate(MOST_PLACES);
        let about = area.map(|l| areas::within(self.document(), Some(&l.id))).filter(|w| !w.is_empty());
        let wall = on_wall(rack);
        let (stand, built, turned, target) = (this.clone(), this.clone(), this.clone(), id.clone());
        let to_area = own.clone();
        let chooser = Button::new("rack-area")
            .outline()
            .small()
            .w_full()
            .justify_between()
            .label(label.clone())
            .accessibility_label(format!("Room: {label}"))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let menu = menu.min_w(px(220.)).max_h(px(360.)).scrollable(rooms.len() > 9);
                let (new, fresh) = (this.clone(), target.clone());
                let menu = menu.item(PopupMenuItem::new("New room\u{2026}").icon(icon(Icon::Plus)).on_click(
                    move |_, window, cx| {
                        let some = vec![fresh.clone()];
                        let _ = new.update(cx, |this, cx| this.open_new_room(Some(some), window, cx));
                    },
                ));
                let none = own.is_some().then(|| (None, "No room".to_owned()));
                let all = none.into_iter().chain(rooms.iter().map(|(id, p)| (Some(id.clone()), p.clone())));
                all.fold(menu.separator(), |menu, (place, name)| {
                    let (this, rack) = (this.clone(), target.clone());
                    menu.item(PopupMenuItem::new(name).checked(place == own).on_click(move |_, _, cx| {
                        let (rack, place) = (rack.clone(), place.clone());
                        let _ =
                            this.update(cx, |this, cx| this.put_in_area(vec![rack], place, None, true, cx));
                    }))
                })
            });
        let muted = cx.theme().muted_foreground;
        let weak = cx.entity().downgrade();
        // A row says something only where racks stand together.
        let in_row = areas::row_of(self.document(), rack).map(|l| areas::name(self.document(), Some(&l.id)));
        let zone = self.floor.place_of(id).and_then(|i| self.floor.row.area_of(i));
        let with_others = area.is_some_and(|l| l.kind == LocationKind::Room)
            && zone.and_then(|a| self.floor.area(a)).is_some_and(|a| a.racks.len() > 1);
        let mut out = section("Where it is", cx)
            .child(div().flex().flex_col().gap_1().child(eyebrow("Room", cx)).child(
                div().flex().gap_1().child(div().flex_1().min_w_0().child(chooser)).when(
                    area.is_some(),
                    |el| {
                        el.child(
                            tool("rack-area-details", Icon::ArrowRight, "Show this room", false).on_click(
                                cx.listener(move |this, _, _, cx| this.choose_area(to_area.clone(), cx)),
                            ),
                        )
                    },
                ),
            ))
            .children(about.map(|w| div().text_xs().text_color(muted).child(w)))
            .when(in_row.is_some() || with_others, |el| {
                let label = in_row.clone().unwrap_or_else(|| "No row".into());
                let button = self.row_button("rack-row", label.into(), vec![id.clone()], weak, cx);
                el.child(div().flex().flex_col().gap_1().child(eyebrow("Row", cx)).child(button))
            })
            .child(
                segments(
                    "rack-stands",
                    "Floor or wall",
                    &[(false, "On the floor"), (true, "On a wall")],
                    Some(wall),
                    cx,
                    move |wall, _, cx| {
                        let _ = stand.update(cx, |this, cx| this.stand_rack(wall, cx));
                    },
                )
                .w_full(),
            );
        if wall {
            let load = self
                .work
                .as_ref()
                .and_then(|w| w.analysis.rack(id.as_str()))
                .map_or(0., |r| r.budget.weight_kg);
            let whole = load + mounting::own_weight(rack);
            out = out
                .child(
                    segments(
                        "rack-built",
                        "How it is built",
                        &[(0u8, "Fixed"), (1, "Swings out"), (2, "Open"), (3, "Bracket")],
                        Some(match rack.post_type {
                            Some(PostType::WallSwing) => 1,
                            Some(PostType::WallOpen) => 2,
                            _ if mounting::bracket(rack).is_some() => 3,
                            _ => 0,
                        }),
                        cx,
                        move |kind, _, cx| {
                            let _ = built.update(cx, |this, cx| {
                                this.build_rack(
                                    match kind {
                                        1 => PostType::WallSwing,
                                        2 => PostType::WallOpen,
                                        3 => PostType::BracketUp,
                                        _ => PostType::Wall,
                                    },
                                    cx,
                                );
                            });
                        },
                    )
                    .w_full(),
                )
                .when_some(mounting::bracket(rack), |el, facing| {
                    let ways = Facing::ALL.map(|f| (f, f.label()));
                    el.child(
                        div().flex().flex_col().gap_1().child(eyebrow("Ports face", cx)).child(
                            segments("rack-faces", "Which way the ports face", &ways, Some(facing), cx, {
                                move |facing, _, cx| {
                                    let _ =
                                        turned.update(cx, |this, cx| this.build_rack(facing.post_type(), cx));
                                }
                            })
                            .w_full(),
                        ),
                    )
                })
                .child(div().flex().gap_2().children(self.field(Field::Lift, "Above the floor, mm", cx)))
                .child(fact("Top edge", millimetres(mounting::lift(rack) + mounting::tall(rack)), cx))
                .child(fact("The wall holds about", format!("{whole:.0} kg, rack and gear"), cx));
        }
        out
    }

    /// Moves the rack in hand between the floor and the wall.
    pub(super) fn stand_rack(&mut self, wall: bool, cx: &mut Context<Self>) {
        let Some(id) = self.rack.clone() else { return };
        let Some(rack) = self.document().racks.get(id.as_str()).cloned() else { return };
        if on_wall(&rack) == wall {
            return;
        }
        let label = if wall { "Hang rack on the wall" } else { "Stand rack on the floor" };
        if self.edit(label, cx, |d| {
            d.racks.update(id.as_str(), |r| mounting::stand(r, wall));
        }) {
            audio::play(Sound::Place, cx);
            if wall && rack.ru_height > 18 {
                self.say(
                    format!("{}U is more than usually hangs on a wall. Ask the maker first.", rack.ru_height),
                    Tone::Warning,
                    cx,
                );
            } else if wall {
                self.say_done("It hangs on the wall now. Say how high under Above the floor.", cx);
            }
        }
    }

    pub(super) fn build_rack(&mut self, posts: PostType, cx: &mut Context<Self>) {
        let Some(id) = self.rack.clone() else { return };
        let was = self.document().racks.get(id.as_str()).cloned();
        // What is said against it is known before anything changes.
        let mut after = self.document().clone();
        if let Err(why) = mounting::build(&mut after, id.as_str(), posts.clone()) {
            return self.refuse(why.to_string(), cx);
        }
        if self.edit("Change rack kind", cx, |d| {
            let _ = mounting::build(d, id.as_str(), posts);
        }) {
            audio::play(Sound::Toggle, cx);
            let now = self.document().racks.get(id.as_str()).cloned();
            if let (Some(was), Some(now)) = (was, now)
                && was.ru_height != now.ru_height
            {
                let words =
                    format!("It has {}U now, the most a bracket holds. All its gear fits.", now.ru_height);
                self.say_done(words, cx);
            }
        }
    }

    /// Everything about one area.
    pub(super) fn render_area(&mut self, place: Option<Id>, cx: &mut Context<Self>) -> Div {
        let rows = areas::area_rows(self.document());
        let blank = || AreaRow {
            place: place.clone(),
            name: areas::name(self.document(), place.as_ref()),
            within: areas::within(self.document(), place.as_ref()),
            ..AreaRow::default()
        };
        let area = rows.iter().find(|r| r.place == place).cloned().unwrap_or_else(blank);
        let muted = cx.theme().muted_foreground;
        let count = match area.racks.len() {
            0 => "No racks yet".to_owned(),
            1 => "1 rack".to_owned(),
            n => format!("{n} racks"),
        };
        let count = if area.on_wall > 0 { format!("{count}, {} on a wall", area.on_wall) } else { count };
        let closed = self.shown.closed.contains(&place);
        let rooms: Vec<_> = rows.iter().filter(|r| r.place.is_some()).map(|r| r.place.clone()).collect();
        let at = rooms.iter().position(|p| *p == place);
        let (fold, look, step) = (place.clone(), place.clone(), place.clone());
        let looking = self.zone.is_some();
        let (add, more, this) = (place.clone(), place.clone(), cx.entity().downgrade());
        let mut head = self.title(Icon::Location, area.name.clone(), count, cx);
        let menu = tool("area-more", Icon::More, "More for this room", false)
            .debug_selector(|| "area-more".into())
            .dropdown_menu(move |menu, window, cx| {
                let entries = this.upgrade().map(|t| t.read(cx).room_entries(&more, cx));
                fill(menu.min_w(px(210.)), entries.unwrap_or_default(), &this, window, cx)
            });
        if let (Some(at), Some(step)) = (at, step) {
            let (left, right) = (step.clone(), step);
            head = head.child(
                div()
                    .flex()
                    .child(
                        tool("area-left", Icon::ArrowLeft, "Move left along the row", false)
                            .disabled(at == 0)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.move_room(&left, -1, cx);
                            })),
                    )
                    .child(
                        tool("area-right", Icon::ArrowRight, "Move right along the row", false)
                            .disabled(at + 1 >= rooms.len())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.move_room(&right, 1, cx);
                            })),
                    ),
            );
        }
        let head = head.child(menu);
        let mut page = div().flex().flex_col().child(head).child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    Button::new("area-add")
                        .debug_selector(|| "area-add".into())
                        .when(area.racks.is_empty(), |b| b.primary())
                        .when(!area.racks.is_empty(), |b| b.outline())
                        .small()
                        .icon(icon(Icon::Plus))
                        .label("Add a rack")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_add(add.clone(), None, window, cx);
                        })),
                )
                .child(
                    Button::new("area-focus")
                        .outline()
                        .small()
                        .icon(icon(Icon::Focus))
                        .label(if looking { "Show all" } else { "Look at it alone" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.look_at_area((!looking).then(|| look.clone()), cx);
                            this.area = Some(look.clone());
                        })),
                )
                .when(!area.racks.is_empty(), |el| {
                    el.child(
                        Button::new("area-fold")
                            .outline()
                            .small()
                            .label(if closed { "Open" } else { "Close" })
                            .on_click(cx.listener(move |this, _, _, cx| this.fold_area(fold.clone(), cx))),
                    )
                }),
        );
        if let Some(id) = place.clone() {
            let colour = area
                .colour
                .clone()
                .or_else(|| self.document().locations.get(id.as_str()).and_then(|l| l.color.clone()));
            let (paint, clear, home, rows) = (id.clone(), id.clone(), id.clone(), id);
            let within =
                if area.within.is_empty() { "Nothing, it stands alone".into() } else { area.within.clone() };
            page = page.child(
                section("Room", cx)
                    .children(self.field(Field::AreaName, "Name", cx))
                    .children(self.field(Field::AreaNote, "Note: key, hours, the way there", cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(div().flex().justify_between().child(eyebrow("Colour", cx)).when(
                                colour.is_some(),
                                |el| {
                                    el.child(
                                        Button::new("area-no-colour")
                                            .ghost()
                                            .xsmall()
                                            .label("None")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.colour_area(&clear, None, cx);
                                            })),
                                    )
                                },
                            ))
                            .child(self.colours(
                                &colour.unwrap_or_default(),
                                move |this, value, cx| this.colour_area(&paint, Some(value), cx),
                                cx,
                            )),
                    )
                    .child(
                        div().flex().flex_col().gap_1().child(eyebrow("Inside", cx)).child(
                            Button::new("area-home")
                                .debug_selector(|| "area-home".into())
                                .outline()
                                .small()
                                .w_full()
                                .justify_between()
                                .accessibility_label(format!("Inside: {within}. Change it"))
                                .label(within)
                                .dropdown_caret(true)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_home(&home, window, cx);
                                })),
                        ),
                    ),
            );
            page = page.children(self.render_rows(&rows, cx));
        } else {
            page = page.child(section("No room", cx).child(div().text_sm().text_color(muted).child(
                "These racks have no room yet. Drag them into one by their names, or make a room of them.",
            )));
        }
        if !area.racks.is_empty() {
            let weight = weight_words(area.weight_kg, area.gear, None);
            page = page.child(
                section("Holds", cx)
                    .child(fact("Units in use", format!("{} of {}", area.used, area.height), cx))
                    .child(fact("Power", power_words(area.watts, area.gear, None), cx))
                    .child(fact("Weight", weight, cx)),
            );
        }
        let racks: Vec<_> = area
            .racks
            .iter()
            .filter_map(|id| Some((id.clone(), self.document().racks.get(id.as_str())?)))
            .map(|(id, r)| (id, r.name.clone(), format!("{}U", r.ru_height), on_wall(r)))
            .collect();
        page = page.child(
            section(format!("Racks · {}", racks.len()), cx)
                .when(racks.is_empty(), |el| {
                    el.child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child("None yet. Add one, or drag one here by its name. The room stays until you delete it."),
                    )
                })
                .child(div().flex().flex_col().mx(px(-8.)).children(racks.into_iter().take(200).map(
                    |(id, name, units, wall)| {
                        let to = id.clone();
                        row(key("area-rack-row", element_name(&id)), format!("{name}, {units}"), false, cx)
                            .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                            .when(wall, |el| el.child(div().text_xs().text_color(muted).child("wall")))
                            .child(div().flex_none().font_family(MONO).text_xs().text_color(muted).child(units))
                            .on_click(cx.listener(move |this, _, _, cx| this.show_rack(to.clone(), cx)))
                    },
                ))),
        );
        let runs = self
            .floor
            .area_with(place.as_ref())
            .and_then(|i| self.work.as_ref()?.runs.get(i).cloned())
            .unwrap_or_default();
        if !runs.is_empty() {
            page = page.child(
                section("Cables to other rooms", cx)
                    .children(runs.iter().take(12).map(|run| {
                        let to = if run.rack == run.area {
                            run.area.clone()
                        } else {
                            format!("{}, {}", run.rack, run.area)
                        };
                        fact(to, run.count.to_string(), cx)
                    }))
                    .when(area.unmeasured > 0, |el| {
                        el.child(div().text_xs().text_color(Tone::Warning.colour(cx)).child(
                            "Some have no length. The drawing cannot tell it: measure the way they take.",
                        ))
                    })
                    .child(Button::new("area-runs").outline().small().label("List them").on_click(
                        cx.listener(|this, _, _, cx| this.show_schedule(Some(Schedule::Between), cx)),
                    )),
            );
        }
        let on_floor = place.clone().filter(|_| crate::between::has_floors(self.document(), cx));
        let (export, twin, gone) = (place.clone(), place.clone(), place);
        page.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .px_4()
                .py_3()
                .when_some(twin, |el, id| {
                    el.child(
                        Button::new("area-duplicate")
                            .outline()
                            .small()
                            .icon(icon(Icon::Duplicate))
                            .label("Duplicate room")
                            .on_click(cx.listener(move |this, _, _, cx| this.duplicate_room(&id, cx))),
                    )
                })
                .when_some(on_floor, |el, room| {
                    el.child(
                        Button::new("area-show-floor")
                            .debug_selector(|| "area-show-floor".into())
                            .outline()
                            .small()
                            .icon(icon(Icon::Location))
                            .label(crate::between::show_words())
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(super::view::RackEvent::ShowOnFloor(Standing::Room(room.clone())));
                            })),
                    )
                })
                .when(!area.racks.is_empty(), |el| {
                    el.child(
                        Button::new("area-export")
                            .outline()
                            .small()
                            .icon(icon(Icon::Export))
                            .label("Export room")
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.export_room(export.clone(), cx)),
                            ),
                    )
                })
                .when_some(gone, |el, id| {
                    el.child(
                        Button::new("area-delete")
                            .debug_selector(|| "area-delete".into())
                            .outline()
                            .small()
                            .icon(icon(Icon::Trash))
                            .label("Delete room")
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.delete_room(&id, window, cx)),
                            ),
                    )
                }),
        )
    }

    fn colour_area(&mut self, id: &Id, colour: Option<&'static str>, cx: &mut Context<Self>) {
        self.edit("Colour room", cx, |d| {
            d.locations.update(id.as_str(), |l| l.color = colour.map(str::to_owned));
        });
    }

    /// The areas among the tabs of the racks.
    pub(super) fn area_tab(&self, area: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let zone = self.floor.area(area)?;
        let place = zone.place.clone();
        let name = areas::name(self.document(), place.as_ref());
        let location = place.as_ref().and_then(|id| self.document().locations.get(id.as_str()));
        let colour = location.and_then(|l| hex(l.color.as_deref()?));
        let theme = cx.theme();
        let (muted, ink, border) = (theme.muted_foreground, theme.foreground, theme.border);
        let on = self.area.as_ref() == Some(&place);
        let id = place.as_ref().map_or_else(|| "none".into(), |id| element_name(id).to_string());
        Some(
            div()
                .id(key("rack-area-tab", id))
                .debug_selector(|| format!("room-tab-{name}"))
                .role(Role::Button)
                .aria_label(format!("Room {name}"))
                .tab_index(0)
                .cursor_pointer()
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .h_full()
                .pl_3()
                .pr(px(if zone.racks.is_empty() { 12. } else { 4. }))
                .when(area > 0, |el| el.border_l_1().border_color(border))
                .font_family(MONO)
                .text_size(px(10.5))
                .text_color(if on { ink } else { muted })
                .hover(|el| el.text_color(ink))
                .focus_visible(|el| el.text_color(ink))
                .children(colour.map(|c| div().size(px(7.)).flex_none().rounded(px(1.)).bg(c)))
                .child(div().max_w(px(170.)).truncate().child(name.to_uppercase()))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.back_to_drawing(event, window, cx);
                    this.go_to_room(place.clone(), cx);
                })),
        )
    }
}
