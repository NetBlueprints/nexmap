//! Areas on the stage and beside it: racks put into rooms, rooms moved, closed and looked
//! at alone, and what is known about each.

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
use nexmap_model::{Document, Id, Location, LocationKind, Point, PostType, Rect};
use nexmap_plan::places;
use nexmap_rack::{
    areas::{self, AreaRow, NOWHERE},
    layout::{AISLE_MM, Shown, cabinet_size},
    mounting::{self, millimetres, on_wall},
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
    view::{Gesture, RackDesigner, RackEvent, Schedule},
    zones,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::Viewport,
    theme::MONO,
    ui::{Tone, eyebrow},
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
    inside: Option<Id>,
    colour: Option<&'static str>,
    /// The racks there are without an area, and any other that was asked for.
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
        let area = zones::at(&self.floor, self.work.as_deref(), view, self.cables, p)?;
        self.focused().is_none_or(|only| only == area).then_some(Hit::Area(area))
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
        let view = self.camera.borrow().view;
        let on_mark =
            zones::on_mark(&self.floor, self.work.as_deref(), view, self.cables, &zone, view.to_screen(at));
        if on_mark || (zone.closed && clicks == 2) {
            self.fold_area(zone.place, cx);
            return true;
        }
        if clicks == 2 {
            let now = self.zone.is_some();
            self.look_at_area((!now).then_some(zone.place), cx);
            return true;
        }
        audio::play(Sound::Select, cx);
        self.choose_area(zone.place, cx);
        false
    }

    fn landing(&self, x: f64, rack: usize) -> Option<Landing> {
        let areas = &self.floor.row.areas;
        let near = |a: &Rect| (a.x - x).max(x - a.x - a.width).max(0.);
        let area = match self.focused() {
            Some(area) => Some(area),
            None => (0..areas.len()).min_by(|a, b| near(&areas[*a].rect).total_cmp(&near(&areas[*b].rect))),
        };
        let zone = area.and_then(|i| areas.get(i));
        let range = zone.map_or(0..self.floor.racks.len(), |z| z.racks.clone());
        let mut last = None;
        for i in range.filter(|i| *i != rack) {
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
        let mut rooms = rooms.filter(|(_, a)| a.place.is_some() && !a.racks.is_empty());
        // One without racks has nothing to move.
        rooms.clone().find(|(i, _)| *i == area)?;
        let before = |(i, a): &(usize, &nexmap_rack::layout::Zone)| *i != area && a.rect.center().x < x;
        Some(rooms.by_ref().filter(before).count())
    }

    /// What the stage marks while a rack or an area is in the hand.
    pub(super) fn drop_mark(&self) -> Option<(Option<usize>, f64)> {
        match self.gesture {
            Gesture::Rack { rack, to, .. } => self.landing(to.x, rack).map(|l| (l.area, l.at)),
            Gesture::Area { area, to } => {
                let to = self.area_landing(to.x, area)?;
                let rooms = self.floor.row.areas.iter().enumerate();
                let rooms: Vec<Rect> = rooms
                    .filter(|(i, a)| *i != area && a.place.is_some() && !a.racks.is_empty())
                    .map(|(_, a)| a.rect)
                    .collect();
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
    pub(super) fn held(&self) -> Option<(Rect, SharedString)> {
        match self.gesture {
            Gesture::Rack { rack, grab, to } => {
                let model = self.floor.rack(rack)?;
                let (width, height) = cabinet_size(model);
                Some((Rect { x: to.x - grab.x, y: to.y - grab.y, width, height }, model.name.clone().into()))
            }
            Gesture::Area { area, to } => {
                let zone = self.floor.area(area)?;
                let (width, height) = (zone.rect.width.min(1200.), 260.);
                let name = areas::name(self.document(), zone.place.as_ref());
                Some((Rect { x: to.x - width / 2., y: to.y - height / 2., width, height }, name.into()))
            }
            _ => None,
        }
    }

    pub(super) fn drop_rack(&mut self, rack: usize, to: Point, cx: &mut Context<Self>) {
        let (Some(landing), Some(id)) = (self.landing(to.x, rack), self.floor.racks.get(rack).cloned())
        else {
            return;
        };
        let own = self.floor.row.area_of(rack);
        let place = landing.area.and_then(|a| self.floor.area(a)).and_then(|a| a.place.clone());
        let next = self.floor.racks.get(rack + 1).filter(|_| self.floor.row.area_of(rack + 1) == own);
        if landing.area == own && landing.before.as_ref() == next {
            return;
        }
        self.put_in_area(vec![id], place, landing.before, landing.area != own, cx);
    }

    pub(super) fn drop_area(&mut self, area: usize, to: Point, cx: &mut Context<Self>) {
        let Some(to) = self.area_landing(to.x, area) else { return };
        let Some(place) = self.floor.area(area).and_then(|a| a.place.clone()) else { return };
        self.edit("Move area", cx, |d| {
            areas::move_area(d, &place, to);
        });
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
        if !self.edit("Move rack", cx, |d| lost = areas::put(d, &racks, place.as_ref(), before.as_ref())) {
            return;
        }
        audio::play(Sound::Place, cx);
        if !moved {
            return;
        }
        let what = match racks.as_slice() {
            [one] => self.document().racks.get(one.as_str()).map_or("the rack".into(), |r| r.name.clone()),
            many => format!("{} racks", many.len()),
        };
        let to = match &place {
            Some(place) => format!("Moved {what} to {}.", areas::name(self.document(), Some(place))),
            None => format!("{what} is in no area now."),
        };
        let lengths = match lost {
            0 => String::new(),
            1 => " 1 cable now runs between areas, so its length is not known.".into(),
            n => format!(" {n} cables now run between areas, so their lengths are not known."),
        };
        self.say_done(format!("{to}{lengths}"), cx);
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
                "Areas close to their names in the flat view. In 3D, look at one alone.",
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
            let area = self.floor.area_with(place.as_ref()).and_then(|a| self.floor.area(a));
            let first =
                area.and_then(|a| Some((a.racks.clone(), self.floor.racks.get(a.racks.start)?.clone())));
            if let Some((racks, first)) = first
                && self.active().is_none_or(|i| !racks.contains(&i))
            {
                self.rack = Some(first);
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
    fn area_meant(&self) -> Option<Option<Id>> {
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
        self.refuse("There are no areas yet. Make one, and put racks in it.", cx);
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
            (n, 0) => Some(format!("{n} to other areas")),
            (n, m) => Some(format!("{n} to other areas, {m} without a length")),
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
                let count = match (row.racks.len(), row.on_wall) {
                    (1, 0) => "1 rack".to_owned(),
                    (1, _) => "1 rack, on the wall".to_owned(),
                    (n, 0) => format!("{n} racks"),
                    (n, w) => format!("{n} racks, {w} on a wall"),
                };
                let facts = format!(
                    "{}/{}U · {} · {:.0} kg",
                    row.used,
                    row.height,
                    kilowatts(row.watts),
                    row.weight_kg
                );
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

    /// The middle of an area's name, on the floor. Used by tests.
    pub fn area_point(&self, place: Option<&str>) -> Option<Point> {
        let zone = self.floor.area(self.floor.area_with(place.map(Id::from).as_ref())?)?;
        let view = self.camera.borrow().view;
        let frame = zones::frame(&self.floor, self.work.as_deref(), view, self.cables, zone);
        Some(view.to_scene(Point { x: frame.x + 60., y: frame.y + 20. }))
    }

    /// Where a rack is picked up, on the floor. Used by tests.
    pub fn plate_point(&self, rack: &str) -> Option<Point> {
        let cabinet = self.floor.cabinet(self.floor.place_of(&Id::from(rack))?)?;
        Some(Point { x: cabinet.center().x, y: cabinet.y + 12. })
    }

    // ---- a new area ------------------------------------------------------

    /// Asks for the name of a new area. The rack in hand goes into it if it has none.
    pub fn open_new_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.floor.racks.is_empty() {
            return self.refuse("Add a rack first, then an area to put it in.", cx);
        }
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Server room"));
        let events = cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.make_area(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        let active = self.rack.clone();
        let racks = self.floor.racks.iter().enumerate().filter_map(|(i, id)| {
            let own = self.area_of_rack(i).flatten();
            let is_active = active.as_ref() == Some(id);
            // What is in an area already is offered only when it is the one in hand.
            (own.is_none() || is_active).then(|| {
                let name = self.floor.rack(i).map(|r| r.name.clone()).unwrap_or_default();
                (id.clone(), name.into(), is_active && own.is_none())
            })
        });
        let racks: Vec<_> = racks.collect();
        // Beside the other rooms, if they are all in one place.
        let mut homes = self.floor.row.areas.iter().filter_map(|a| {
            Some(self.document().locations.get(a.place.as_ref()?.as_str())?.parent_id.clone())
        });
        let first = homes.next().flatten();
        let inside = first.filter(|p| homes.all(|h| h.as_ref() == Some(p)));
        name.update(cx, |name, cx| name.focus(window, cx));
        self.keep_fields(cx);
        self.dialog = Some(Dialog::Area(AreaForm { name, inside, colour: None, racks, _events: events }));
        audio::play(Sound::Open, cx);
        cx.notify();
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
        let name = form.name.read(cx).value().trim().chars().take(120).collect::<String>();
        if name.is_empty() {
            return self.refuse("Give the area a name first, such as Server room.", cx);
        }
        let racks: Vec<Id> = form.racks.iter().filter(|(.., on)| *on).map(|(id, ..)| id.clone()).collect();
        let (inside, colour) = (form.inside.clone(), form.colour.map(str::to_owned));
        let mut made = None;
        let mut lost = 0;
        let done = self.edit("New area", cx, |d| {
            let place = areas::make(d, &name, inside, colour);
            if !racks.is_empty() {
                lost = areas::put(d, &racks, Some(&place), None);
            }
            made = Some(place);
        });
        self.dialog = None;
        self.focus.focus(window, cx);
        let Some(place) = made.filter(|_| done) else { return };
        if racks.is_empty() {
            self.shown.empty.push(place.clone());
        }
        audio::play(Sound::Place, cx);
        self.zone = None;
        self.single = false;
        self.rearrange(cx);
        self.area = Some(Some(place));
        let hint = if racks.is_empty() { " Drag a rack into it by its name." } else { "" };
        let lengths = if lost > 0 { " Cables that now run between areas have no length." } else { "" };
        self.say_done(format!("Made {name}.{hint}{lengths}"), cx);
    }

    pub(super) fn render_area_form(&self, form: &AreaForm, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let muted = cx.theme().muted_foreground;
        let inside = form
            .inside
            .as_ref()
            .map_or("Nothing, it stands alone".into(), |id| places::path(self.document(), id));
        // A room in a room would be odd, so only what is larger is offered.
        let homes: Vec<(Id, String)> = places::paths(self.document())
            .into_iter()
            .filter(|(id, _)| self.document().locations.get(id.as_str()).is_some_and(is_larger))
            .take(MOST_PLACES)
            .collect();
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
                    .child(Input::new(&form.name).aria_label("Name of the area")),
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
            .when(!homes.is_empty(), |el| {
                el.child(
                    div().flex().flex_col().gap_1().child(eyebrow("Inside", cx)).child(
                        Button::new("area-inside")
                            .outline()
                            .small()
                            .w_full()
                            .justify_between()
                            .label(inside.clone())
                            .accessibility_label(format!("Inside: {inside}"))
                            .dropdown_caret(true)
                            .dropdown_menu(move |menu, _, _| {
                                let none = [(None, "Nothing, it stands alone".to_owned())];
                                let all = none
                                    .into_iter()
                                    .chain(homes.iter().map(|(id, p)| (Some(id.clone()), p.clone())));
                                all.fold(
                                    menu.max_h(px(300.)).scrollable(homes.len() > 8),
                                    |menu, (id, path)| {
                                        let this = this.clone();
                                        menu.item(PopupMenuItem::new(path).on_click(move |_, _, cx| {
                                            let id = id.clone();
                                            let _ = this.update(cx, |this, cx| {
                                                if let Some(Dialog::Area(form)) = &mut this.dialog {
                                                    form.inside = id;
                                                    cx.notify();
                                                }
                                            });
                                        }))
                                    },
                                )
                            }),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(eyebrow("Racks to put in it", cx))
                    .when(form.racks.is_empty(), |el| {
                        el.child(div().text_sm().text_color(muted).child(
                            "Every rack has an area. You can drag them into this one once it is there.",
                        ))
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
            .label("Make area")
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
                        .label("Show all areas")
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
        let (stand, built, target) = (this.clone(), this.clone(), id.clone());
        let to_area = own.clone();
        let chooser = Button::new("rack-area")
            .outline()
            .small()
            .w_full()
            .justify_between()
            .label(label.clone())
            .accessibility_label(format!("Area: {label}"))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let menu = menu.min_w(px(220.)).max_h(px(360.)).scrollable(rooms.len() > 9);
                let new = this.clone();
                let menu = menu.item(PopupMenuItem::new("New area\u{2026}").icon(icon(Icon::Plus)).on_click(
                    move |_, window, cx| {
                        let _ = new.update(cx, |this, cx| this.open_new_area(window, cx));
                    },
                ));
                let none = own.is_some().then(|| (None, "No area".to_owned()));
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
        let mut out = section("Where it is", cx)
            .child(div().flex().flex_col().gap_1().child(eyebrow("Area", cx)).child(
                div().flex().gap_1().child(div().flex_1().min_w_0().child(chooser)).when(
                    area.is_some(),
                    |el| {
                        el.child(
                            tool("rack-area-details", Icon::ArrowRight, "Show this area", false).on_click(
                                cx.listener(move |this, _, _, cx| this.choose_area(to_area.clone(), cx)),
                            ),
                        )
                    },
                ),
            ))
            .children(about.map(|w| div().text_xs().text_color(muted).child(w)))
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
                        &[(0u8, "Fixed"), (1, "Swings out"), (2, "Open")],
                        Some(match rack.post_type {
                            Some(PostType::WallSwing) => 1,
                            Some(PostType::WallOpen) => 2,
                            _ => 0,
                        }),
                        cx,
                        move |kind, _, cx| {
                            let _ = built.update(cx, |this, cx| {
                                this.build_rack(
                                    match kind {
                                        1 => PostType::WallSwing,
                                        2 => PostType::WallOpen,
                                        _ => PostType::Wall,
                                    },
                                    cx,
                                );
                            });
                        },
                    )
                    .w_full(),
                )
                .child(div().flex().gap_2().children(self.field(Field::Lift, "Above the floor, mm", cx)))
                .child(fact("Top edge", millimetres(mounting::lift(rack) + cabinet_size(rack).1), cx))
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
        if self.edit("Change rack kind", cx, |d| {
            d.racks.update(id.as_str(), |r| {
                if r.post_type.as_ref() != Some(&posts) {
                    (r.post_type, r.preset_id) = (Some(posts), None);
                }
            });
        }) {
            audio::play(Sound::Toggle, cx);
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
        let mut head = self.title(Icon::Location, area.name.clone(), count, cx);
        if let (Some(at), Some(step)) = (at, step) {
            let (left, right) = (step.clone(), step);
            head = head.child(
                div()
                    .flex()
                    .child(
                        tool("area-left", Icon::ArrowLeft, "Move left along the row", false)
                            .disabled(at == 0)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.edit("Move area", cx, |d| {
                                    areas::move_area(d, &left, at.saturating_sub(1));
                                });
                            })),
                    )
                    .child(
                        tool("area-right", Icon::ArrowRight, "Move right along the row", false)
                            .disabled(at + 1 >= rooms.len())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.edit("Move area", cx, |d| {
                                    areas::move_area(d, &right, at + 1);
                                });
                            })),
                    ),
            );
        }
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
            let (paint, clear) = (id.clone(), id);
            page = page.child(
                section("Area", cx)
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
                    .children((!area.within.is_empty()).then(|| fact("In", area.within.clone(), cx))),
            );
        } else {
            page = page.child(
                section("No area", cx).child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("These racks have no place yet. Drag each into an area by its name, or choose one in its details."),
                ),
            );
        }
        if !area.racks.is_empty() {
            let weight = format!("{:.0} kg", area.weight_kg);
            page = page.child(
                section("Holds", cx)
                    .child(fact("Units in use", format!("{} of {}", area.used, area.height), cx))
                    .child(fact("Power", kilowatts(area.watts), cx))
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
                            .child("Drag a rack here by its name. An empty area is not kept on this screen, but stays in Places."),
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
                section("Cables to other areas", cx)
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
        let export = place;
        page.child(
            div().px_4().py_3().child(
                Button::new("area-export")
                    .outline()
                    .small()
                    .icon(icon(Icon::Export))
                    .label("Export area")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(RackEvent::ExportArea { place: export.clone(), list: None });
                    })),
            ),
        )
    }

    fn colour_area(&mut self, id: &Id, colour: Option<&'static str>, cx: &mut Context<Self>) {
        self.edit("Colour area", cx, |d| {
            d.locations.update(id.as_str(), |l| l.color = colour.map(str::to_owned));
        });
    }

    /// The areas among the tabs of the racks.
    pub(super) fn area_tab(&self, rack: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let area = self.floor.row.area_of(rack)?;
        let zone = self.floor.area(area).filter(|a| a.racks.start == rack)?;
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
                .role(Role::Button)
                .aria_label(format!("Area {name}"))
                .tab_index(0)
                .cursor_pointer()
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .h_full()
                .pl_3()
                .pr_1()
                .when(rack > 0, |el| el.border_l_1().border_color(border))
                .font_family(MONO)
                .text_size(px(10.5))
                .text_color(if on { ink } else { muted })
                .hover(|el| el.text_color(ink))
                .focus_visible(|el| el.text_color(ink))
                .children(colour.map(|c| div().size(px(7.)).flex_none().rounded(px(1.)).bg(c)))
                .child(div().max_w(px(170.)).truncate().child(name.to_uppercase()))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_area(place.clone(), cx))),
        )
    }
}

fn is_larger(place: &Location) -> bool {
    matches!(place.kind, LocationKind::Site | LocationKind::Building | LocationKind::Floor)
}
