//! What can be done with rooms and with the racks in them: the menus, names changed where
//! they stand, racks moved together, and rooms deleted, merged and copied.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::find::Target as Standing;
use nexmap_model::{Document, Id, Location, LocationKind, Point};
use nexmap_plan::places;
use nexmap_rack::{
    areas::{self, Fate, Holds, NOWHERE},
    budget::{power_words, rack_budget, weight_words},
    copy::{Copied, Goes, Stock},
    layout::Shown,
    mounting::on_wall,
    placement::remove_rack,
};

use super::{
    bits::{fact, key, row, section, tool},
    commands as act,
    dialogs::Dialog,
    floor::Hit,
    library::element_name,
    palette::hex,
    view::{RackDesigner, RackEvent, What},
    zones::{self, Tool},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    overlay,
    theme::{MONO, Signal},
    ui::{Held, Tone, name_field},
};

/// More rooms than this are chosen from a list that can be searched, not from a menu.
const MENU: usize = 12;

/// Something the pointer asked for that needs the window.
#[derive(Clone, Debug)]
pub(super) enum Later {
    /// A menu, at a place in the window.
    Menu(gpui_kit::Point<Pixels>),
    Tool(usize, Tool),
    /// A name was pressed twice.
    Name(Named),
    /// Gear was let go over a room without a rack.
    Offer(Option<Id>, What),
}

/// Something that has a name to change.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Named {
    Room(Id),
    Rack(Id),
    Row(Id),
    /// A building, a floor or a site.
    Home(Id),
    Device(Id),
    /// The label of a cable.
    Cable(Id),
    /// A row that is not there yet, for these racks.
    NewRow(Vec<Id>),
}

/// A name being changed where it stands.
pub(super) struct Renaming {
    pub what: Named,
    input: Entity<InputState>,
    shown: Held,
    _events: Subscription,
}

/// A name being changed in a window of its own.
pub struct NameForm {
    pub(super) what: Named,
    input: Entity<InputState>,
    shown: Held,
    _events: Subscription,
}

/// A room about to be deleted.
pub struct DeleteForm {
    place: Id,
    holds: Holds,
    fate: u8,
    /// The room its racks go to.
    to: Option<Id>,
}

/// What a room is being chosen for.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    Move(Vec<Id>),
    Merge(Id),
}

/// Choosing one room of many.
pub struct ChooseForm {
    why: Why,
    filter: Entity<InputState>,
    at: usize,
    _events: Subscription,
}

type Choice = (Option<Id>, String, String);

fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// "Row A and Row B", or how many there are when that is shorter.
fn listed(names: &[String], one: &str) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        many => count(many.len(), one),
    }
}

type Act = Rc<dyn Fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>)>;

/// One line of a menu, before there is a menu.
pub(super) enum Entry {
    Do { label: SharedString, glyph: Option<Icon>, key: Option<Box<dyn Action>>, on: bool, act: Act },
    Danger { label: SharedString, act: Act },
    Under { label: SharedString, glyph: Icon, entries: Vec<Entry> },
    Line,
}

impl Entry {
    fn new(
        label: impl Into<SharedString>,
        glyph: Icon,
        act: impl Fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>) + 'static,
    ) -> Self {
        Self::Do { label: label.into(), glyph: Some(glyph), key: None, on: false, act: Rc::new(act) }
    }

    /// One of several, of which the one that holds has a tick.
    fn choice(
        label: impl Into<SharedString>,
        on: bool,
        act: impl Fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>) + 'static,
    ) -> Self {
        Self::Do { label: label.into(), glyph: None, key: None, on, act: Rc::new(act) }
    }

    fn danger(
        label: impl Into<SharedString>,
        act: impl Fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>) + 'static,
    ) -> Self {
        Self::Danger { label: label.into(), act: Rc::new(act) }
    }

    fn under(label: impl Into<SharedString>, glyph: Icon, entries: Vec<Self>) -> Self {
        Self::Under { label: label.into(), glyph, entries }
    }

    /// With the keys that do the same shown beside it.
    fn keyed(mut self, action: impl Action) -> Self {
        if let Self::Do { key, .. } = &mut self {
            *key = Some(Box::new(action));
        }
        self
    }
}

/// Makes the menu that some lines describe.
pub(super) fn fill(
    menu: PopupMenu,
    entries: Vec<Entry>,
    this: &WeakEntity<RackDesigner>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    entries.into_iter().fold(menu, |menu, entry| match entry {
        Entry::Line => menu.separator(),
        Entry::Do { label, glyph, key, on, act } => {
            let mut item = PopupMenuItem::new(label).checked(on);
            if let Some(glyph) = glyph {
                item = item.icon(icon(glyph));
            }
            if let Some(key) = key {
                item = item.action(key);
            }
            menu.item(item.on_click(does(this, move |this, window, cx| act(this, window, cx))))
        }
        Entry::Danger { label, act } => {
            let item = PopupMenuItem::new(label).icon(icon(Icon::Trash)).danger();
            menu.item(item.on_click(does(this, move |this, window, cx| act(this, window, cx))))
        }
        Entry::Under { label, glyph, entries } => {
            let this = this.clone();
            // The library may ask for the lines again.
            let entries = std::cell::RefCell::new(Some(entries));
            menu.submenu_with_icon(Some(icon(glyph)), label, window, cx, move |menu, window, cx| {
                let menu = menu.min_w(px(180.)).max_h(px(360.)).scrollable(true);
                fill(menu, entries.borrow_mut().take().unwrap_or_default(), &this, window, cx)
            })
        }
    })
}

/// Runs something on the designer when a menu item is chosen.
fn does(
    this: &WeakEntity<RackDesigner>,
    act: impl Fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, window, cx| {
        let _ = this.update(cx, |this, cx| act(this, window, cx));
    }
}

impl ChooseForm {
    pub(super) fn why(&self) -> &Why {
        &self.why
    }
}

impl RackDesigner {
    /// Whether there is nothing to show: no rack, and no room that waits for one.
    pub(super) fn is_bare(&self) -> bool {
        self.floor.racks.is_empty() && self.floor.row.areas.is_empty()
    }

    /// Every room there is, with where it is. Those of the rack design come first, as they
    /// stand, then those that only the diagram uses.
    pub(super) fn rooms(&self) -> Vec<(Id, String, String)> {
        let d = self.document();
        let shown: Vec<Id> = self.floor.row.areas.iter().filter_map(|a| a.place.clone()).collect();
        let rest = d.locations.iter().filter(|l| l.kind == LocationKind::Room && !shown.contains(&l.id));
        let rest: Vec<Id> = rest.map(|l| l.id.clone()).collect();
        let all = shown.into_iter().chain(rest);
        all.map(|id| (id.clone(), areas::name(d, Some(&id)), areas::within(d, Some(&id)))).collect()
    }

    /// The same with the place round it where two have one name, for a menu.
    fn room_labels(&self) -> Vec<(Id, String)> {
        let rooms = self.rooms();
        let twice = |name: &str| rooms.iter().filter(|(_, n, _)| n == name).count() > 1;
        let label = |name: &str, within: &str| match twice(name) && !within.is_empty() {
            true => format!("{name}, {within}"),
            false => name.to_owned(),
        };
        rooms.iter().map(|(id, name, within)| (id.clone(), label(name, within))).collect()
    }

    fn rows_in(&self, room: &Id) -> Vec<(Id, String)> {
        let d = self.document();
        let rows = d.locations.iter().filter(|l| l.kind == LocationKind::Row);
        let rows = rows.filter(|l| l.parent_id.as_ref() == Some(room));
        rows.map(|l| (l.id.clone(), areas::name(d, Some(&l.id)))).collect()
    }

    // ---- racks chosen together -------------------------------------------

    /// The racks that commands are about: those chosen together, or the one in hand.
    pub(super) fn racks_meant(&self) -> Vec<Id> {
        match self.picked.is_empty() {
            true => self.rack.clone().into_iter().collect(),
            false => self.picked.clone(),
        }
    }

    pub(super) fn is_picked(&self, rack: usize) -> bool {
        self.floor.racks.get(rack).is_some_and(|id| self.picked.contains(id))
    }

    /// Chooses a rack by its name: alone, as one more, or with all up to the last one.
    pub(super) fn pick_rack(&mut self, index: usize, range: bool, add: bool, cx: &mut Context<Self>) {
        let Some(id) = self.floor.racks.get(index).cloned() else { return };
        // A group that is pressed on may be about to be dragged.
        if !range && !add && self.picked.len() > 1 && self.picked.contains(&id) {
            return self.go_to_rack(id, cx);
        }
        let mut picked = if range || add { self.picked.clone() } else { Vec::new() };
        let last = picked.last().and_then(|r| self.floor.place_of(r));
        self.clear_selection(cx);
        if let Some(last) = last.filter(|_| range) {
            let between = self.floor.racks[last.min(index)..=last.max(index)].iter();
            let new: Vec<Id> = between.filter(|r| !picked.contains(r)).cloned().collect();
            picked.extend(new);
            // The next one is counted from here.
            picked.retain(|r| *r != id);
            picked.push(id.clone());
        } else if let Some(at) = picked.iter().position(|r| *r == id).filter(|_| add) {
            picked.remove(at);
        } else {
            picked.push(id.clone());
        }
        self.picked = picked;
        self.go_to_rack(id, cx);
        cx.notify();
    }

    /// Chooses racks together.
    pub fn pick_racks(&mut self, racks: Vec<Id>, cx: &mut Context<Self>) {
        self.clear_selection(cx);
        if let Some(first) = racks.first().cloned() {
            self.go_to_rack(first, cx);
        }
        self.picked = racks;
        self.tab = super::view::Tab::Details;
        cx.notify();
    }

    /// The racks that are chosen together. Used by tests.
    pub fn picked_racks(&self) -> &[Id] {
        &self.picked
    }

    /// Chooses every rack of a room.
    fn pick_room(&mut self, place: Option<&Id>, cx: &mut Context<Self>) {
        let area = self.floor.area_with(place).and_then(|i| self.floor.area(i));
        let racks = area.and_then(|a| self.floor.racks.get(a.racks.clone())).unwrap_or_default().to_vec();
        if racks.is_empty() {
            return self.refuse("There are no racks in it yet.", cx);
        }
        self.pick_racks(racks, cx);
    }

    /// The racks that go along when one is dragged, from left to right.
    pub(super) fn in_hand(&self, rack: usize) -> Vec<usize> {
        if !self.is_picked(rack) {
            return vec![rack];
        }
        (0..self.floor.racks.len()).filter(|i| self.is_picked(*i)).collect()
    }

    /// Deletes racks. Their gear waits under Unplaced gear.
    pub(super) fn delete_racks(&mut self, racks: Vec<Id>, cx: &mut Context<Self>) {
        let own = |id: &Id| self.floor.place_of(id).and_then(|i| self.floor.gear.get(i)).map_or(0, Vec::len);
        let gear: usize = racks.iter().map(own).sum();
        let what = match racks.as_slice() {
            [] => return,
            [one] => self.document().racks.get(one.as_str()).map_or("the rack".into(), |r| r.name.clone()),
            many => count(many.len(), "rack"),
        };
        let label = if racks.len() == 1 { "Delete rack" } else { "Delete racks" };
        if self.edit(label, cx, |d| {
            areas::keeping_order(d, |d| {
                for id in &racks {
                    remove_rack(d, id.as_str());
                }
            });
        }) {
            audio::play(Sound::Delete, cx);
            let kept = match (gear, racks.len()) {
                (0, _) => "",
                (_, 1) => " Its gear is under Unplaced gear.",
                _ => " Their gear is under Unplaced gear.",
            };
            self.say_done(format!("Deleted {what}.{kept}"), cx);
        }
    }

    /// Puts racks in a row of their room, or in none.
    pub(super) fn put_in_row(&mut self, racks: Vec<Id>, row: Option<Id>, cx: &mut Context<Self>) {
        let room = racks.first().and_then(|r| self.floor.place_of(r)).and_then(|i| self.area_of_rack(i));
        let Some(room) = room.flatten() else {
            return self.refuse("Rows are parts of a room. Put the racks in a room first.", cx);
        };
        let name = row.as_ref().map(|r| areas::name(self.document(), Some(r)));
        let place = row.unwrap_or(room);
        if self.edit("Move to row", cx, |d| {
            areas::stand(d, &racks, Some(&place), None);
        }) {
            audio::play(Sound::Place, cx);
            let what = count(racks.len(), "rack");
            let text =
                name.map_or(format!("Took {what} out of the row."), |name| format!("Put {what} in {name}."));
            self.say_done(text, cx);
        }
    }

    /// Asks which room some racks go to.
    pub fn open_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let racks = self.racks_meant();
        if racks.is_empty() {
            return self.refuse("Choose a rack first.", cx);
        }
        self.open_choose(Why::Move(racks), window, cx);
    }

    // ---- what rooms can do -----------------------------------------------

    /// The room new racks go to unless another is chosen: the one in view.
    pub(super) fn room_in_view(&self) -> Option<Id> {
        let seen = self.area.clone().or_else(|| self.zone.clone());
        let areas = &self.floor.row.areas;
        seen.or_else(|| self.active().and_then(|i| self.area_of_rack(i))).unwrap_or_else(|| {
            // Without a rack in hand, the first that waits for one.
            areas.iter().find(|a| a.racks.is_empty()).or(areas.first()).and_then(|a| a.place.clone())
        })
    }

    pub(super) fn move_room(&mut self, place: &Id, by: isize, cx: &mut Context<Self>) {
        let Some(at) = areas::turn_of(self.document(), place) else { return };
        let Some(to) = at.checked_add_signed(by) else { return };
        if self.edit("Move room", cx, |d| {
            areas::move_area(d, place, to);
        }) {
            audio::play(Sound::Place, cx);
        }
    }

    /// Moves the chosen racks, or the chosen room, one place along the row.
    pub(super) fn shift_along(&mut self, by: isize, cx: &mut Context<Self>) {
        match self.area.clone() {
            Some(Some(place)) => self.move_room(&place, by, cx),
            Some(None) => self.say("Racks without a room stay at the end.", Tone::Info, cx),
            None => self.move_rack(by, cx),
        }
    }

    /// Another room like one, beside it.
    pub fn duplicate_room(&mut self, place: &Id, cx: &mut Context<Self>) {
        let mut made = None;
        if !self.edit("Duplicate room", cx, |d| made = areas::duplicate(d, place)) {
            return;
        }
        let Some(new) = made else { return };
        audio::play(Sound::Place, cx);
        // The document is only read again when the edit's event arrives.
        self.edited(cx);
        self.zone = None;
        self.choose_area(Some(new.clone()), cx);
        self.rearrange(cx);
        let holds = areas::holds(self.document(), &new);
        let name = areas::name(self.document(), Some(&new));
        let with = match holds.racks.len() {
            0 => String::new(),
            n => format!(", with {} and {}", count(n, "rack"), count(holds.gear, "device")),
        };
        self.say_done(format!("Made {name}{with}."), cx);
    }

    /// Puts all of one room in another.
    pub fn merge_rooms(&mut self, from: &Id, into: &Id, cx: &mut Context<Self>) {
        let (was, now) = (areas::name(self.document(), Some(from)), areas::name(self.document(), Some(into)));
        if self.edit("Merge rooms", cx, |d| areas::merge(d, from, into)) {
            audio::play(Sound::Place, cx);
            self.edited(cx);
            self.choose_area(Some(into.clone()), cx);
            self.say_done(format!("Everything in {was} is in {now} now."), cx);
        }
    }

    pub(super) fn export_room(&mut self, place: Option<Id>, cx: &mut Context<Self>) {
        cx.emit(RackEvent::ExportArea { place, list: None });
    }

    // ---- deleting a room -------------------------------------------------

    /// Deletes a room. Asks first what becomes of what is in it.
    pub fn delete_room(&mut self, place: &Id, window: &mut Window, cx: &mut Context<Self>) {
        let holds = areas::holds(self.document(), place);
        if holds.is_empty() {
            return self.remove_room(place, &Fate::Stay, window, cx);
        }
        let to = self.rooms().into_iter().map(|(id, ..)| id).find(|id| id != place);
        self.open_dialog(Dialog::Delete(DeleteForm { place: place.clone(), holds, fate: 0, to }), window, cx);
    }

    fn remove_room(&mut self, place: &Id, fate: &Fate, window: &mut Window, cx: &mut Context<Self>) {
        let name = areas::name(self.document(), Some(place));
        let racks = areas::holds(self.document(), place).racks.len();
        let to = match fate {
            Fate::Move(to) => areas::name(self.document(), Some(to)),
            _ => String::new(),
        };
        let done = self.edit("Delete room", cx, |d| areas::remove(d, place, fate));
        self.finish_dialog(window, cx);
        if !done {
            return;
        }
        audio::play(Sound::Delete, cx);
        let (its, have) = if racks == 1 { ("Its rack", "has") } else { ("Its racks", "have") };
        let racks = match (racks, fate) {
            (0, _) => String::new(),
            (_, Fate::Stay) => format!(" {its} {have} no room now."),
            (1, Fate::Move(_)) => format!(" Its rack is in {to}."),
            (_, Fate::Move(_)) => format!(" Its racks are in {to}."),
            (n, Fate::Delete) => format!(" {} went with it.", count(n, "rack")),
        };
        self.say_done(format!("Deleted {name}.{racks}"), cx);
    }

    /// Does what the open question says.
    pub fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Delete(form)) = &self.dialog else { return };
        let fate = match (form.fate, &form.to) {
            (1, Some(to)) => Fate::Move(to.clone()),
            (2, _) => Fate::Delete,
            _ => Fate::Stay,
        };
        let place = form.place.clone();
        self.remove_room(&place, &fate, window, cx);
    }

    /// Chooses what becomes of the racks, by its place in the list.
    fn choose_fate(&mut self, fate: u8, cx: &mut Context<Self>) {
        if let Some(Dialog::Delete(form)) = &mut self.dialog
            && (fate != 1 || form.to.is_some())
        {
            form.fate = fate;
            audio::play(Sound::Toggle, cx);
            cx.notify();
        }
    }

    /// The keys of the question: up and down choose, and Enter answers.
    pub(super) fn dialog_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        match &self.dialog {
            Some(Dialog::Delete(form)) if self.dialog_focus.is_focused(window) => {
                let ways: &[u8] = if form.to.is_some() { &[0, 1, 2] } else { &[0, 2] };
                let at = ways.iter().position(|w| *w == form.fate).unwrap_or(0);
                let some = !form.holds.racks.is_empty();
                match key {
                    "down" if some => self.choose_fate(ways[(at + 1).min(ways.len() - 1)], cx),
                    "up" if some => self.choose_fate(ways[at.saturating_sub(1)], cx),
                    "enter" => self.confirm_delete(window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }
            Some(Dialog::Choose(form)) if matches!(key, "up" | "down") => {
                let last = self.choices(form, cx).len().saturating_sub(1);
                if let Some(Dialog::Choose(form)) = &mut self.dialog {
                    form.at = if key == "down" { (form.at + 1).min(last) } else { form.at.saturating_sub(1) };
                }
                cx.stop_propagation();
                cx.notify();
            }
            Some(Dialog::Replace(_)) if matches!(key, "up" | "down") => {
                self.step_replacement(key == "down", cx);
                cx.stop_propagation();
            }
            Some(Dialog::Replace(_)) if key == "enter" && self.dialog_focus.is_focused(window) => {
                self.confirm_replace(window, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    pub(super) fn render_delete(&self, form: &DeleteForm, cx: &mut Context<Self>) -> Div {
        let d = self.document();
        let holds = &form.holds;
        let muted = cx.theme().muted_foreground;
        let up = areas::within(d, Some(&form.place));
        let racks = count(holds.racks.len(), "rack");
        let them = if holds.racks.len() == 1 { "it" } else { "them" };
        let mut also = Vec::new();
        let out = match (form.fate, &form.to) {
            (1, Some(to)) if !holds.racks.is_empty() => format!("to {}", areas::name(d, Some(to))),
            _ if up.is_empty() => String::new(),
            _ => format!("to {up}"),
        };
        if holds.others > 0 {
            let what = count(holds.others, "other device");
            let verb = if holds.others == 1 { "is" } else { "are" };
            let goes = match (out.is_empty(), holds.others) {
                (true, 1) => "It stays in the project, without a place.".to_owned(),
                (true, _) => "They stay in the project, without a place.".to_owned(),
                (_, 1) => format!("It moves {out}."),
                (..) => format!("They move {out}."),
            };
            also.push(format!(
                "{what} {verb} said to be in this room, on the diagram or waiting for a rack. {goes}"
            ));
        }
        if !holds.places.is_empty() {
            let names = listed(&holds.places, "place");
            let to = if up.is_empty() { "to the top of the places".to_owned() } else { format!("to {up}") };
            let verb = if holds.places.len() == 1 { "is" } else { "are" };
            let moves = if holds.places.len() == 1 { "moves" } else { "move" };
            also.push(format!("{names} {verb} inside it, and {moves} {to}."));
        }
        if !holds.rows.is_empty() {
            let names = listed(&holds.rows, "row");
            also.push(match form.fate {
                1 => format!("{names} in it: racks keep their rows in the other room."),
                _ => format!("{names} in it: deleted with the room."),
            });
        }
        let ways = [
            (0u8, format!("Leave {them} without a room"), format!("{racks}, with everything in {them}.")),
            (1, format!("Move {them} to another room"), String::new()),
            (
                2,
                format!("Delete {them} too"),
                format!(
                    "{racks}, {} and {}.{}{}",
                    count(holds.gear, "device"),
                    count(holds.cables, "cable"),
                    match holds.drawn {
                        0 => String::new(),
                        n if n == holds.gear => " The devices go from the diagram as well.".to_owned(),
                        1 => " 1 of the devices is on the diagram, and goes from there as well.".to_owned(),
                        n => format!(" {n} of the devices are on the diagram, and go from there as well."),
                    },
                    holds.running.as_ref().map(|words| format!(" {words}")).unwrap_or_default()
                ),
            ),
        ];
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when(!holds.racks.is_empty(), |el| {
                let ways = ways.into_iter().filter(|(way, ..)| *way != 1 || form.to.is_some());
                el.child(
                    div()
                        .id("room-fates")
                        .role(Role::RadioGroup)
                        .aria_label("What happens to its racks")
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(ways.map(|(way, name, about)| self.fate(form, way, name, about, cx))),
                )
            })
            .children(also.into_iter().map(|line| div().text_sm().text_color(muted).child(line)))
    }

    fn fate(
        &self,
        form: &DeleteForm,
        way: u8,
        name: String,
        about: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let spark = Signal::of(cx).spark;
        let (muted, border) = (theme.muted_foreground, theme.border);
        let on = form.fate == way;
        let dot = div()
            .mt(px(3.))
            .size(px(14.))
            .flex_none()
            .rounded_full()
            .border_1()
            .border_color(if on { spark } else { muted })
            .flex()
            .items_center()
            .justify_center()
            .when(on, |el| el.child(div().size(px(6.)).rounded_full().bg(spark)));
        let rooms = self.room_labels();
        let own = form.place.clone();
        let to = form.to.clone();
        let this = cx.entity().downgrade();
        let chooser = (way == 1).then(|| {
            let label = to.as_ref().and_then(|to| rooms.iter().find(|(id, _)| id == to));
            let label = label.map_or(String::new(), |(_, name)| name.clone());
            Button::new("room-fate-to")
                .debug_selector(|| "room-fate-to".into())
                .outline()
                .small()
                .w_full()
                .justify_between()
                .label(label.clone())
                .accessibility_label(format!("Move them to: {label}"))
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    let rooms = rooms.iter().filter(|(id, _)| *id != own);
                    let menu = menu.min_w(px(240.)).max_h(px(300.)).scrollable(true);
                    rooms.fold(menu, |menu, (id, name)| {
                        let (id, on) = (id.clone(), Some(id) == to.as_ref());
                        menu.item(PopupMenuItem::new(name.clone()).checked(on).on_click(does(
                            &this,
                            move |this, _, cx| {
                                if let Some(Dialog::Delete(form)) = &mut this.dialog {
                                    (form.to, form.fate) = (Some(id.clone()), 1);
                                    cx.notify();
                                }
                            },
                        )))
                    })
                })
        });
        div()
            .id(("room-fate", usize::from(way)))
            .debug_selector(move || format!("room-fate-{way}"))
            .role(Role::RadioButton)
            .aria_label(name.clone())
            .aria_selected(on)
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .items_start()
            .gap_3()
            .px_3()
            .py_2p5()
            .rounded(px(5.))
            .border_1()
            .border_color(if on { spark } else { border })
            .focus_visible(|el| el.border_color(spark))
            .child(dot)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .when(way == 2, |el| el.text_color(Tone::Bad.colour(cx)))
                            .child(name),
                    )
                    .when(!about.is_empty(), |el| el.child(div().text_xs().text_color(muted).child(about)))
                    .children(chooser.map(|button| div().pt_1p5().child(button))),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.choose_fate(way, cx)))
    }

    pub(super) fn delete_words(&self, form: &DeleteForm) -> String {
        let name = areas::name(self.document(), Some(&form.place));
        match form.holds.racks.len() {
            0 => format!("{name} has no racks, but something else is in it."),
            1 => format!("{name} has a rack in it. What happens to it?"),
            n => format!("{name} has {n} racks in it. What happens to them?"),
        }
    }

    pub(super) fn delete_action(&self, form: &DeleteForm, cx: &mut Context<Self>) -> Button {
        let label = if form.fate == 2 && !form.holds.racks.is_empty() {
            "Delete room and racks"
        } else {
            "Delete room"
        };
        Button::new("room-delete-confirm")
            .danger()
            .label(label)
            .on_click(cx.listener(|this, _, window, cx| this.confirm_delete(window, cx)))
    }

    // ---- choosing a room -------------------------------------------------

    pub(super) fn open_choose(&mut self, why: Why, window: &mut Window, cx: &mut Context<Self>) {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Find a room"));
        let events =
            cx.subscribe_in(&filter, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.confirm_choice(None, window, cx),
                InputEvent::Change => {
                    if let Some(Dialog::Choose(form)) = &mut this.dialog {
                        form.at = 0;
                    }
                    cx.notify();
                }
                _ => {}
            });
        self.open_dialog(
            Dialog::Choose(ChooseForm { why, filter: filter.clone(), at: 0, _events: events }),
            window,
            cx,
        );
        filter.update(cx, |filter, cx| filter.focus(window, cx));
    }

    /// The rooms on offer that match what is typed. No room is offered to racks that have one.
    fn choices(&self, form: &ChooseForm, cx: &App) -> Vec<Choice> {
        let text = form.filter.read(cx).value().trim().to_lowercase();
        let has = |name: &str, within: &str| {
            text.is_empty() || format!("{within} {name}").to_lowercase().contains(&text)
        };
        let from: Vec<Option<Id>> = match &form.why {
            Why::Merge(room) => vec![Some(room.clone())],
            Why::Move(racks) => racks
                .iter()
                .filter_map(|r| self.floor.place_of(r))
                .filter_map(|i| self.area_of_rack(i))
                .collect(),
        };
        // Where all of them are already is no choice.
        let same = from.first().filter(|f| from.iter().all(|x| x == *f)).cloned();
        let mut out: Vec<Choice> = self
            .rooms()
            .into_iter()
            .filter(|(id, name, within)| same != Some(Some(id.clone())) && has(name, within))
            .map(|(id, name, within)| (Some(id), name, within))
            .collect();
        let none = matches!(form.why, Why::Move(_)) && same != Some(None) && self.has_areas();
        if none && has("no room", "") {
            out.push((None, "No room".into(), String::new()));
        }
        out
    }

    fn confirm_choice(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Choose(form)) = &self.dialog else { return };
        let choices = self.choices(form, cx);
        let why = form.why.clone();
        let Some((place, ..)) = choices.into_iter().nth(at.unwrap_or(form.at)) else {
            return self.refuse("No room is called that.", cx);
        };
        self.finish_dialog(window, cx);
        match (why, place) {
            (Why::Move(racks), place) => self.put_in_area(racks, place, None, true, cx),
            (Why::Merge(from), Some(into)) => self.merge_rooms(&from, &into, cx),
            _ => {}
        }
    }

    pub(super) fn render_choose(&self, form: &ChooseForm, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let choices = self.choices(form, cx);
        let racks = |place: &Option<Id>| {
            let area = self.floor.area_with(place.as_ref()).and_then(|i| self.floor.area(i));
            area.map_or(0, |a| a.racks.len())
        };
        let new = match &form.why {
            Why::Move(racks) => Some(racks.clone()),
            Why::Merge(_) => None,
        };
        let colour = |place: &Option<Id>| {
            let place = place.as_ref().and_then(|id| self.document().locations.get(id.as_str()));
            place.and_then(|l| hex(l.color.as_deref()?))
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(Input::new(&form.filter).aria_label("Find a room"))
            .child(
                div()
                    .id("room-choices")
                    .flex()
                    .flex_col()
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .when(choices.is_empty(), |el| {
                        el.child(
                            div().p_2().text_sm().text_color(muted).child("No other room is called that."),
                        )
                    })
                    .children(choices.iter().enumerate().map(|(i, (place, name, within))| {
                        row(("room-choice", i), format!("{name} {within}"), i == form.at, cx)
                            .debug_selector(|| format!("room-choice-{name}"))
                            .child(
                                div()
                                    .size(px(8.))
                                    .flex_none()
                                    .rounded(px(2.))
                                    .bg(colour(place).unwrap_or(muted.opacity(0.3))),
                            )
                            .child(div().flex_none().max_w(px(220.)).truncate().text_sm().child(name.clone()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(within.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(MONO)
                                    .text_xs()
                                    .text_color(muted)
                                    .child(count(racks(place), "rack")),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_choice(Some(i), window, cx)
                            }))
                    })),
            )
            .children(new.map(|racks| {
                Button::new("room-choice-new")
                    .outline()
                    .small()
                    .icon(icon(Icon::Plus))
                    .label("New room\u{2026}")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_new_room(Some(racks.clone()), window, cx);
                    }))
            }))
    }

    pub(super) fn choose_words(&self, why: &Why) -> (&'static str, String) {
        match why {
            Why::Move(racks) => {
                let what = match racks.as_slice() {
                    [one] => {
                        self.document().racks.get(one.as_str()).map_or("the rack".into(), |r| r.name.clone())
                    }
                    many => count(many.len(), "rack"),
                };
                ("Move to room", format!("Where {} {what} go?", if racks.len() == 1 { "does" } else { "do" }))
            }
            Why::Merge(room) => (
                "Merge into another room",
                format!(
                    "The racks, rows and note of {} go there, and the room is gone.",
                    areas::name(self.document(), Some(room))
                ),
            ),
        }
    }

    // ---- names -----------------------------------------------------------

    pub(super) fn name_of(&self, what: &Named) -> String {
        let d = self.document();
        match what {
            Named::Room(id) | Named::Row(id) | Named::Home(id) => {
                d.locations.get(id.as_str()).map(|l| l.name.clone()).unwrap_or_default()
            }
            Named::Rack(id) => d.racks.get(id.as_str()).map(|r| r.name.clone()).unwrap_or_default(),
            Named::Device(id) => self.floor.device(id).map(|d| d.name.clone()).unwrap_or_default(),
            Named::Cable(id) => {
                d.rack_cables.get(id.as_str()).and_then(|c| c.label.clone()).unwrap_or_default()
            }
            Named::NewRow(racks) => {
                let room =
                    racks.first().and_then(|r| self.floor.place_of(r)).and_then(|i| self.area_of_rack(i));
                let taken = room.flatten().map(|room| self.rows_in(&room)).unwrap_or_default();
                let mut names = ('A'..='Z').map(|c| format!("Row {c}"));
                names.find(|n| taken.iter().all(|(_, t)| t != n)).unwrap_or_default()
            }
        }
    }

    /// Changes the name of what is chosen: a device, a cable or a room, and otherwise of the rack in
    /// hand.
    pub fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.session.read(cx).selection();
        let mut chosen = chosen.iter().filter(|id| self.floor.device(id).is_some()).cloned();
        match (chosen.next(), chosen.next(), self.cable.clone()) {
            (Some(one), None, _) => return self.start_naming(Named::Device(one), window, cx),
            (Some(_), Some(_), _) => return self.refuse("Choose one device to give it another name.", cx),
            (None, _, Some(_)) if !self.beside.is_empty() => {
                return self
                    .refuse("Choose one cable to give it another label, or number them together.", cx);
            }
            (None, _, Some(cable)) => return self.start_naming(Named::Cable(cable), window, cx),
            _ => {}
        }
        let what = match (&self.area, self.picked.first().or(self.rack.as_ref())) {
            (Some(Some(place)), _) => Named::Room(place.clone()),
            (Some(None), _) => {
                return self.refuse("These racks have no room. Make one of them to give it a name.", cx);
            }
            (None, Some(rack)) => Named::Rack(rack.clone()),
            _ => return self.refuse("Choose a room or a rack first.", cx),
        };
        self.start_naming(what, window, cx);
    }

    /// Opens a field over the name where it stands, or a small window when it is not on
    /// the stage.
    pub(super) fn start_naming(&mut self, what: Named, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.name_of(&what);
        let input = cx.new(|cx| name_field(InputState::new(window, cx).default_value(value)));
        let shown = Held::in_field(&input, cx);
        let in_place = self.dialog.is_none() && self.naming_place(&what).is_some();
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.finish_naming(true, window, cx),
            InputEvent::Blur if this.renaming.is_some() => this.finish_naming(true, window, cx),
            _ => {}
        });
        if in_place {
            self.keep_fields(cx);
            self.renaming = Some(Renaming { what, input: input.clone(), shown, _events: events });
        } else {
            self.open_dialog(
                Dialog::Name(NameForm { what, input: input.clone(), shown, _events: events }),
                window,
                cx,
            );
        }
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    /// Stores the name that is typed, or leaves the old one.
    pub(super) fn finish_naming(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (what, input, shown, own) = match (self.renaming.take(), &self.dialog) {
            (Some(renaming), _) => (renaming.what, renaming.input, renaming.shown, false),
            (None, Some(Dialog::Name(form))) => {
                (form.what.clone(), form.input.clone(), form.shown.clone(), true)
            }
            _ => return,
        };
        let text = input.read(cx).value().trim().to_owned();
        if keep && text.is_empty() && own {
            return self.refuse("Type a name first.", cx);
        }
        if own {
            self.finish_dialog(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
        if !keep {
            return;
        }
        if text.is_empty() {
            return self.refuse("It needs a name. The old one is kept.", cx);
        }
        // The name of a new row is only offered.
        if shown.typed(&input, cx).is_none() && !matches!(what, Named::NewRow(_)) {
            return;
        }
        match what {
            Named::Room(id) => self.name_place("Rename room", &id, &text, cx),
            Named::Row(id) => self.name_place("Rename row", &id, &text, cx),
            Named::Home(id) => self.name_place("Rename place", &id, &text, cx),
            Named::Rack(id) => {
                self.edit("Rename rack", cx, |d| {
                    d.racks.update(id.as_str(), |r| r.name = text);
                });
            }
            Named::Device(id) => {
                self.edit("Rename device", cx, |d| {
                    d.devices.update(id.as_str(), |d| d.name = text);
                });
            }
            Named::Cable(id) => {
                self.edit("Label cable", cx, |d| {
                    d.rack_cables.update(id.as_str(), |c| c.label = Some(text));
                });
            }
            Named::NewRow(racks) => {
                let room =
                    racks.first().and_then(|r| self.floor.place_of(r)).and_then(|i| self.area_of_rack(i));
                let Some(room) = room.flatten() else { return };
                if self.edit("New row", cx, |d| {
                    let row = areas::row_in(d, &room, &Location::new(text.clone(), LocationKind::Row));
                    areas::stand(d, &racks, Some(&row), None);
                }) {
                    audio::play(Sound::Place, cx);
                    self.say_done(format!("Put {} in {text}.", count(racks.len(), "rack")), cx);
                }
            }
        }
    }

    fn name_place(&mut self, label: &str, id: &Id, text: &str, cx: &mut Context<Self>) {
        self.edit(label, cx, |d| {
            d.locations.update(id.as_str(), |l| l.name = text.to_owned());
        });
    }

    /// Types into the field over a name. Used by tests and pictures.
    pub fn is_naming(&self) -> bool {
        self.renaming.is_some()
    }

    /// Where the field over a name goes on the stage.
    fn naming_place(&self, what: &Named) -> Option<(Point, f64)> {
        if self.space.on || self.shows_cards() || (self.only().is_some() && !matches!(what, Named::Rack(_))) {
            return None;
        }
        let camera = self.camera.borrow();
        let (view, size) = (camera.view, camera.bounds.size);
        let stage = (f64::from(size.width), f64::from(size.height));
        match what {
            Named::Room(id) => {
                let zone = self.floor.area(self.floor.area_with(Some(id))?)?;
                let frame = zones::frame(&self.floor, self.work.as_deref(), view, self.cables, zone);
                let head = zones::head_box(frame, stage.0);
                let wide = (head.width - 20.).clamp(140., 280.);
                (head.x + 60. < stage.0 && head.x + head.width > 60.)
                    .then_some((Point { x: head.x + 10., y: head.y + 5. }, wide))
            }
            Named::Rack(id) => {
                let index = self.floor.place_of(id)?;
                if self.only().is_some_and(|only| only != index) {
                    return None;
                }
                let (cabinet, foot) = (self.floor.cabinet(index)?, self.name_under(index, view)?);
                let wide = (cabinet.width * view.scale + 40.).clamp(140., 260.);
                let left = foot.x - wide / 2.;
                (left > 0. && left + wide < stage.0 && foot.y + 20. < stage.1)
                    .then_some((Point { x: left, y: foot.y - 13. }, wide))
            }
            _ => None,
        }
    }

    pub(super) fn render_renaming(&self, cx: &mut Context<Self>) -> Option<Div> {
        let renaming = self.renaming.as_ref()?;
        let (at, wide) = self.naming_place(&renaming.what)?;
        let label =
            if matches!(renaming.what, Named::Rack(_)) { "Name of the rack" } else { "Name of the room" };
        Some(
            div()
                .absolute()
                .left(px(at.x as f32))
                .top(px(at.y as f32))
                .w(px(wide as f32))
                .occlude()
                .rounded(px(4.))
                .bg(cx.theme().background)
                .shadow_md()
                .child(Input::new(&renaming.input).small().aria_label(label)),
        )
    }

    pub(super) fn render_name_form(&self, form: &NameForm) -> Div {
        div().child(Input::new(&form.input).aria_label("Name"))
    }

    pub(super) fn name_words(&self, what: &Named) -> (&'static str, String) {
        match what {
            Named::Room(_) => ("Rename room", "Labels and lists use this name.".into()),
            Named::Rack(_) => ("Rename rack", "Labels and lists use this name.".into()),
            Named::Row(_) => ("Rename row", "Labels and lists use this name.".into()),
            Named::Device(_) => ("Rename device", "The diagram, labels and lists use this name.".into()),
            Named::Cable(_) => ("Label of the cable", "Labels and lists use it.".into()),
            Named::Home(_) => ("Rename", "Every room in it says where it is with this name.".into()),
            Named::NewRow(racks) => ("New row", format!("For {} of this room.", count(racks.len(), "rack"))),
        }
    }

    pub(super) fn name_action(&self, form: &NameForm, cx: &mut Context<Self>) -> Button {
        let label = if matches!(form.what, Named::NewRow(_)) { "Make row" } else { "Rename" };
        Button::new("rack-name-confirm")
            .primary()
            .label(label)
            .on_click(cx.listener(|this, _, window, cx| this.finish_naming(true, window, cx)))
    }

    // ---- menus -----------------------------------------------------------

    /// Does what the pointer asked for, now that the window is at hand.
    pub(super) fn after_release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.later.take() {
            Some(Later::Menu(at)) => self.open_menu_at(at, window, cx),
            Some(Later::Name(what)) => self.start_naming(what, window, cx),
            Some(Later::Tool(area, tool)) => self.use_tool(area, tool, window, cx),
            Some(Later::Offer(room, what)) => self.open_add(room, Some(what), window, cx),
            None => {}
        }
    }

    fn use_tool(&mut self, area: usize, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.floor.area(area).map(|a| a.place.clone()) else { return };
        match tool {
            Tool::Add => self.open_add(place, None, window, cx),
            Tool::Alone => {
                let now = self.zone.is_some();
                self.look_at_area((!now).then_some(place), cx);
            }
            Tool::More => {
                let at = self.tool_point(area, Tool::More).unwrap_or(self.pointer);
                self.choose_area(place.clone(), cx);
                self.show_menu(at, self.room_entries(&place, cx), window, cx);
            }
        }
    }

    /// Where one of the buttons of a room is in the window.
    fn tool_point(&self, area: usize, tool: Tool) -> Option<gpui_kit::Point<Pixels>> {
        let zone = self.floor.area(area)?;
        let camera = self.camera.borrow();
        let frame = zones::frame(&self.floor, self.work.as_deref(), camera.view, self.cables, zone);
        let head = zones::head_box(frame, camera.bounds.size.width.into());
        let at = zones::tools(head).find(|(t, _)| *t == tool)?.1.center();
        Some(camera.bounds.origin + point(px(at.x as f32), px(at.y as f32)))
    }

    /// The middle of a button of a room, in the window. Used by tests.
    pub fn room_tool(&self, place: Option<&str>, name: &str) -> Option<gpui_kit::Point<Pixels>> {
        let tool = Tool::ALL.into_iter().find(|t| t.label() == name)?;
        self.tool_point(self.floor.area_with(place.map(Id::from).as_ref())?, tool)
    }

    /// Opens the menu of what is chosen, for the keyboard.
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stage = self.camera.borrow().bounds;
        let on_stage = |at: Option<gpui_kit::Point<Pixels>>| {
            at.filter(|p| stage.contains(p)).unwrap_or_else(|| stage.center())
        };
        if let Some(place) = self.area.clone() {
            let at = self.floor.area_with(place.as_ref()).and_then(|i| self.tool_point(i, Tool::More));
            return self.show_menu(on_stage(at), self.room_entries(&place, cx), window, cx);
        }
        let rack = self.active().and_then(|i| self.floor.cabinet(i)).filter(|_| !self.space.on);
        let at = rack.map(|c| self.window_point(Point { x: c.center().x, y: c.y + c.height * 0.4 }));
        let entries = match (self.chosen(cx).is_empty(), self.rack.is_some()) {
            (false, _) => self.gear_entries(cx),
            (_, true) => self.rack_entries(cx),
            _ => self.ground_entries(),
        };
        self.show_menu(on_stage(at), entries, window, cx);
    }

    /// The menu of what is under a place in the window.
    fn open_menu_at(&mut self, at: gpui_kit::Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let hit = self.under_window(at, cx);
        // In a port that is in use the cable is meant, as it is for a click. The gear is not far.
        let gear = match &hit {
            Some(Hit::Port(port)) => {
                self.floor.device(&port.device_id).map(|d| (d.id.clone(), d.name.clone()))
            }
            _ => None,
        };
        let hit = self.cable_meant(hit.as_ref()).map(Hit::Cable).or(hit);
        let mut entries = match hit {
            Some(Hit::Plate(index) | Hit::Cabinet(index)) => {
                if !self.is_picked(index) {
                    self.pick_rack(index, false, false, cx);
                }
                self.rack_entries(cx)
            }
            Some(Hit::Device(id)) => self.choose_for_menu(id, cx),
            Some(Hit::Port(port)) => self.choose_for_menu(port.device_id, cx),
            Some(Hit::Cable(cable)) if self.is_chosen(&cable) && !self.beside.is_empty() => vec![
                Entry::new("Estimate the lengths anew\u{2026}", Icon::Measure, Self::open_lengths),
                Entry::new("Number them\u{2026}", Icon::Tag, Self::open_numbers),
                Entry::danger("Delete cables", |this, _, cx| this.delete(cx)),
            ],
            Some(Hit::Cable(cable)) => {
                self.choose_cable(cable, cx);
                vec![Entry::danger("Delete cable", |this, _, cx| this.delete(cx))]
            }
            Some(Hit::Note(note)) => {
                self.choose_note(note, cx);
                vec![Entry::danger("Delete note", |this, _, cx| this.delete(cx))]
            }
            _ => match self.room_under(at) {
                Some(place) => {
                    self.choose_area(place.clone(), cx);
                    self.room_entries(&place, cx)
                }
                None => self.ground_entries(),
            },
        };
        if let Some((id, name)) = gear.filter(|_| self.cable.is_some()) {
            entries.insert(
                0,
                Entry::new(format!("Choose {name}"), Icon::Rack, move |this, _, cx| {
                    this.session.update(cx, |s, cx| s.select([id.clone()].into(), false, cx));
                }),
            );
        }
        self.show_menu(at, entries, window, cx);
    }

    fn choose_for_menu(&mut self, id: Id, cx: &mut Context<Self>) -> Vec<Entry> {
        if !self.session.read(cx).selection().contains(&id) {
            self.session.update(cx, |s, cx| s.select([id].into(), false, cx));
        }
        self.gear_entries(cx)
    }

    pub(super) fn show_menu(
        &mut self,
        at: gpui_kit::Point<Pixels>,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (this, focus) = (cx.entity().downgrade(), self.focus.clone());
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            fill(menu.action_context(focus).min_w(px(220.)), entries, &this, window, cx)
        });
        let gone = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.popup = None;
            // The choice may have opened a field or a window, which now has the keyboard.
            if this.dialog.is_none() && this.renaming.is_none() {
                this.focus.focus(window, cx);
            }
            cx.notify();
        });
        let key = overlay::closes_with_a_key(&menu, &self.focus, cx, |this| this.popup = None);
        menu.focus_handle(cx).focus(window, cx);
        self.popup = Some((at, menu, Subscription::join(gone, key)));
        self.hover = None;
        cx.notify();
    }

    /// Whether a menu is open on the stage. Used by tests.
    pub fn has_menu(&self) -> bool {
        self.popup.is_some()
    }

    pub(super) fn render_popup(&self) -> Option<AnyElement> {
        let (at, menu, _) = self.popup.as_ref()?;
        let floating = anchored().position(*at).snap_to_window_with_margin(px(8.));
        Some(
            deferred(
                floating.child(div().debug_selector(|| "rack-menu".into()).occlude().child(menu.clone())),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn ground_entries(&self) -> Vec<Entry> {
        vec![
            Entry::new("Add a rack\u{2026}", Icon::Plus, |this, window, cx| this.open_templates(window, cx))
                .keyed(act::AddRack),
            Entry::new("New room\u{2026}", Icon::Location, |this, window, cx| {
                this.open_new_room(None, window, cx);
            })
            .keyed(act::NewArea),
            Entry::new("All rooms\u{2026}", Icon::Table, |this, window, cx| this.open_rooms(window, cx))
                .keyed(act::ShowRooms),
            Entry::Line,
            Entry::new("Show everything", Icon::Fit, |this, _, cx| this.refit(cx)).keyed(act::Fit),
        ]
    }

    /// The way to where something stands, for whoever has floors.
    fn floor_entry(&self, target: Standing, cx: &App) -> Option<Entry> {
        crate::between::has_floors(self.document(), cx).then(|| {
            Entry::new(crate::between::show_words(), Icon::Location, move |_, _, cx| {
                cx.emit(RackEvent::ShowOnFloor(target.clone()));
            })
        })
    }

    /// Everything a room can do.
    pub(super) fn room_entries(&self, place: &Option<Id>, cx: &App) -> Vec<Entry> {
        let (add, alone, fold, export) = (place.clone(), place.clone(), place.clone(), place.clone());
        let area = self.floor.area_with(place.as_ref()).and_then(|i| self.floor.area(i));
        let some = area.is_some_and(|a| !a.racks.is_empty());
        let looking = self.zone.is_some() && self.zone.as_ref() == Some(place);
        let closed = self.shown.closed.contains(place);
        let mut out = vec![Entry::new("Add a rack\u{2026}", Icon::Plus, move |this, window, cx| {
            this.open_add(add.clone(), None, window, cx);
        })];
        if some {
            let all = place.clone();
            out.push(Entry::new("Choose its racks", Icon::Select, move |this, _, cx| {
                this.finish_list();
                this.pick_room(all.as_ref(), cx);
            }));
        }
        if place.is_none() {
            let racks = area.and_then(|a| self.floor.racks.get(a.racks.clone())).unwrap_or_default().to_vec();
            out.push(Entry::new("Make a room of these\u{2026}", Icon::Location, move |this, window, cx| {
                this.open_new_room(Some(racks.clone()), window, cx);
            }));
        }
        out.push(Entry::Line);
        if let Some(id) = place {
            let id = id.clone();
            out.push(
                Entry::new("Rename", Icon::Edit, move |this, window, cx| {
                    this.start_naming(Named::Room(id.clone()), window, cx);
                })
                .keyed(act::Rename),
            );
        }
        if let Some(room) = place {
            out.extend(self.floor_entry(Standing::Room(room.clone()), cx));
        }
        if area.is_some() {
            let label = if looking { "Show all rooms" } else { "Look at it alone" };
            out.push(Entry::new(label, Icon::Focus, move |this, _, cx| {
                this.finish_list();
                this.look_at_area((!looking).then(|| alone.clone()), cx);
                this.area = Some(alone.clone());
            }));
        }
        if some && !self.space.on {
            let label = if closed { "Open" } else { "Close to its name" };
            let glyph = if closed { Icon::ChevronDown } else { Icon::ChevronUp };
            out.push(Entry::new(label, glyph, move |this, _, cx| this.fold_area(fold.clone(), cx)));
        }
        let Some(id) = place.clone() else {
            if some {
                out.push(Entry::new("Export its racks", Icon::Export, move |this, _, cx| {
                    this.export_room(export.clone(), cx);
                }));
            }
            return out;
        };
        out.push(Entry::Line);
        let twin = id.clone();
        out.push(
            Entry::new("Duplicate", Icon::Duplicate, move |this, window, cx| {
                this.duplicate_room(&twin, cx);
                this.finish_dialog(window, cx);
            })
            .keyed(act::Duplicate),
        );
        out.extend(self.merge_entry(&id));
        let home = id.clone();
        out.push(Entry::new("Building or floor\u{2026}", Icon::Building, move |this, window, cx| {
            this.open_home(&home, window, cx);
        }));
        let turn = area.and_then(|_| areas::turn_of(self.document(), &id));
        let last = self.floor.row.areas.iter().filter(|a| a.place.is_some()).count();
        if let Some(turn) = turn {
            if turn > 0 {
                let id = id.clone();
                out.push(Entry::new("Move left", Icon::ArrowLeft, move |this, _, cx| {
                    this.move_room(&id, -1, cx)
                }));
            }
            if turn + 1 < last {
                let id = id.clone();
                out.push(Entry::new("Move right", Icon::ArrowRight, move |this, _, cx| {
                    this.move_room(&id, 1, cx);
                }));
            }
        }
        if some {
            out.push(Entry::new("Export room", Icon::Export, move |this, _, cx| {
                this.export_room(export.clone(), cx);
            }));
        }
        out.push(Entry::Line);
        out.push(Entry::danger("Delete room", move |this, window, cx| this.delete_room(&id, window, cx)));
        out
    }

    fn merge_entry(&self, id: &Id) -> Option<Entry> {
        let rooms: Vec<_> = self.room_labels().into_iter().filter(|(other, _)| other != id).collect();
        if rooms.is_empty() {
            return None;
        }
        if rooms.len() > MENU {
            let id = id.clone();
            return Some(Entry::new("Merge into\u{2026}", Icon::Group, move |this, window, cx| {
                this.open_choose(Why::Merge(id.clone()), window, cx);
            }));
        }
        let into = rooms.into_iter().map(|(into, name)| {
            let from = id.clone();
            Entry::choice(name, false, move |this, window, cx| {
                this.merge_rooms(&from, &into, cx);
                this.finish_dialog(window, cx);
            })
        });
        Some(Entry::under("Merge into", Icon::Group, into.collect()))
    }

    /// The rooms that racks can go to.
    fn move_entry(&self, racks: &[Id]) -> Entry {
        let rooms = self.room_labels();
        if rooms.len() > MENU {
            return Entry::new("Move to room\u{2026}", Icon::Location, |this, window, cx| {
                this.open_move(window, cx);
            })
            .keyed(act::MoveToRoom);
        }
        let at = |id: &Id| self.floor.place_of(id).and_then(|i| self.area_of_rack(i)).flatten();
        let first = racks.first().and_then(at);
        let same = racks.iter().all(|id| at(id) == first);
        let mut entries: Vec<Entry> = rooms
            .into_iter()
            .map(|(room, name)| {
                let (racks, on) = (racks.to_vec(), same && first.as_ref() == Some(&room));
                Entry::choice(name, on, move |this, _, cx| {
                    this.put_in_area(racks.clone(), Some(room.clone()), None, true, cx);
                })
            })
            .collect();
        if !(same && first.is_none()) {
            let racks = racks.to_vec();
            entries.push(Entry::choice("No room", false, move |this, _, cx| {
                this.put_in_area(racks.clone(), None, None, true, cx);
            }));
        }
        if !entries.is_empty() {
            entries.push(Entry::Line);
        }
        let racks = racks.to_vec();
        entries.push(Entry::new("New room\u{2026}", Icon::Plus, move |this, window, cx| {
            this.open_new_room(Some(racks.clone()), window, cx);
        }));
        Entry::under("Move to room", Icon::Location, entries)
    }

    /// The rows of the room some racks are in, when all are in one room.
    pub(super) fn row_entries(&self, racks: &[Id]) -> Option<Vec<Entry>> {
        let at = |id: &Id| self.floor.place_of(id).and_then(|i| self.area_of_rack(i)).flatten();
        let room = racks.first().and_then(at)?;
        let kind = self.document().locations.get(room.as_str()).map(|l| l.kind.clone());
        if kind != Some(LocationKind::Room) || racks.iter().any(|id| at(id).as_ref() != Some(&room)) {
            return None;
        }
        let own = |id: &Id| self.document().racks.get(id.as_str()).and_then(|r| r.location_id.clone());
        let first = racks.first().and_then(own);
        let same = racks.iter().all(|id| own(id) == first);
        let rows = self.rows_in(&room);
        let mut out = Vec::new();
        if !rows.is_empty() {
            let (racks, on) = (racks.to_vec(), same && first.as_ref() == Some(&room));
            out.push(Entry::choice("No row", on, move |this, _, cx| {
                this.put_in_row(racks.clone(), None, cx)
            }));
        }
        out.extend(rows.into_iter().map(|(row, name)| {
            let (racks, on) = (racks.to_vec(), same && first.as_ref() == Some(&row));
            Entry::choice(name, on, move |this, _, cx| {
                this.put_in_row(racks.clone(), Some(row.clone()), cx);
            })
        }));
        if !out.is_empty() {
            out.push(Entry::Line);
        }
        let racks = racks.to_vec();
        out.push(Entry::new("New row\u{2026}", Icon::Plus, move |this, window, cx| {
            this.start_naming(Named::NewRow(racks.clone()), window, cx);
        }));
        Some(out)
    }

    /// Everything the chosen racks can do.
    fn rack_entries(&self, cx: &App) -> Vec<Entry> {
        let racks = self.racks_meant();
        let many = racks.len() > 1;
        let mut out = Vec::new();
        if !many {
            out.push(
                Entry::new("Rename", Icon::Edit, |this, window, cx| this.rename(window, cx))
                    .keyed(act::Rename),
            );
        }
        out.push(self.move_entry(&racks));
        if many {
            let racks = racks.clone();
            out.push(Entry::new("Make a room of these\u{2026}", Icon::Location, move |this, window, cx| {
                this.open_new_room(Some(racks.clone()), window, cx);
            }));
        }
        out.extend(self.row_entries(&racks).map(|rows| Entry::under("Row", Icon::Rack, rows)));
        out.push(Entry::Line);
        out.push(
            Entry::new("Add a rack beside it\u{2026}", Icon::Plus, |this, window, cx| {
                this.open_templates(window, cx);
            })
            .keyed(act::AddRack),
        );
        let label = if many { "Duplicate them" } else { "Clone rack" };
        out.push(Entry::new(label, Icon::Duplicate, |this, _, cx| this.duplicate(cx)).keyed(act::Duplicate));
        out.push(Entry::new("Copy", Icon::Copy, |this, _, cx| this.copy(cx)).keyed(act::Copy));
        out.push(Entry::new("Paste", Icon::Paste, |this, _, cx| this.paste(cx)).keyed(act::Paste));
        if !many {
            out.push(Entry::Line);
            let (label, single) = if self.single { ("Show the row", false) } else { ("Show it alone", true) };
            out.push(
                Entry::new(label, Icon::Focus, move |this, _, cx| this.show_single(single, cx))
                    .keyed(act::ToggleRow),
            );
            if let Some(rack) = racks.first() {
                out.extend(
                    self.floor_entry(Standing::Thing(nexmap_model::SpotThing::rack(rack.clone())), cx),
                );
            }
            out.push(Entry::new("Export rack", Icon::Export, |this, _, cx| {
                cx.emit(RackEvent::Export { rack: this.rack.clone(), list: None });
            }));
        }
        out.push(Entry::Line);
        let label = if many { format!("Delete {} racks", racks.len()) } else { "Delete rack".into() };
        out.push(Entry::danger(label, move |this, _, cx| this.delete_racks(racks.clone(), cx)));
        out
    }

    fn gear_entries(&self, cx: &App) -> Vec<Entry> {
        let chosen = self.chosen(cx);
        let one = (chosen.len() == 1).then(|| chosen.first().map(|d| d.id.clone())).flatten();
        let drawn = one.as_ref().and_then(|id| self.floor.device(id)).is_some_and(|d| !d.is_parked());
        let mut out = vec![
            Entry::new("Copy", Icon::Copy, |this, _, cx| this.copy(cx)).keyed(act::Copy),
            Entry::new("Duplicate", Icon::Duplicate, |this, _, cx| this.duplicate(cx)).keyed(act::Duplicate),
            Entry::new("Add a note", Icon::Note, |this, window, cx| this.add_note(window, cx))
                .keyed(act::AddNote),
        ];
        if let Some(id) = one.clone() {
            out.push(
                Entry::new("Ports and parts", Icon::Port, move |_, _, cx| {
                    cx.emit(RackEvent::EditPorts(id.clone()));
                })
                .keyed(act::EditPorts),
            );
        }
        let stands = one.clone();
        if let Some(id) = one.filter(|_| drawn) {
            out.push(Entry::new("Show on diagram", Icon::Topology, move |_, _, cx| {
                cx.emit(RackEvent::ShowOnDiagram(id.clone()));
            }));
        }
        out.extend(
            stands
                .map(|id| self.floor_entry(Standing::Thing(nexmap_model::SpotThing::device(id)), cx))
                .into_iter()
                .flatten(),
        );
        out.push(
            Entry::new("Take out of the rack", Icon::Export, |this, _, cx| this.unmount_selection(cx))
                .keyed(act::Unmount),
        );
        out.push(Entry::Line);
        out.push(Entry::danger("Delete", |this, _, cx| this.delete(cx)));
        out
    }

    // ---- several racks ---------------------------------------------------

    /// Details of racks that are chosen together.
    pub(super) fn render_racks_together(&mut self, ids: &[Id], cx: &mut Context<Self>) -> Div {
        let d = self.document();
        let racks: Vec<_> = ids.iter().filter_map(|id| d.racks.get(id.as_str())).cloned().collect();
        let (mut used, mut height, mut watts, mut weight, mut devices) = (0, 0, 0., 0., 0);
        for rack in &racks {
            let gear = self.floor.place_of(&rack.id).and_then(|i| self.floor.gear.get(i));
            let gear: Vec<_> = gear.into_iter().flatten().filter_map(|id| self.floor.device(id)).collect();
            let budget = rack_budget(rack, &gear);
            (used, height) = (used + budget.used, height + budget.height);
            (watts, weight) = (watts + budget.watts, weight + budget.weight_kg);
            devices += gear.len();
        }
        let at = |id: &Id| self.floor.place_of(id).and_then(|i| self.area_of_rack(i)).flatten();
        let first = ids.first().and_then(at);
        let one = ids.iter().all(|id| at(id) == first);
        let room = match (one, &first) {
            (false, _) => "Several rooms".to_owned(),
            (_, Some(room)) => areas::name(d, Some(room)),
            _ => NOWHERE.to_owned(),
        };
        let muted = cx.theme().muted_foreground;
        let rows = self.row_entries(ids).is_some();
        let (this, them) = (cx.entity().downgrade(), ids.to_vec());
        let (make, twin) = (ids.to_vec(), ids.to_vec());
        div()
            .flex()
            .flex_col()
            .child(self.title(Icon::Rack, format!("{} racks", racks.len()), count(devices, "device"), cx))
            .child(
                section("Together", cx)
                    .child(fact("Units in use", format!("{used} of {height}"), cx))
                    .child(fact("Power", power_words(watts, devices, None), cx))
                    .child(fact("Weight", weight_words(weight, devices, None), cx)),
            )
            .child(
                section("Where they are", cx)
                    .child(fact("Room", room, cx))
                    .child(
                        Button::new("racks-move")
                            .outline()
                            .small()
                            .w_full()
                            .icon(icon(Icon::Location))
                            .label("Move to room")
                            .on_click(cx.listener(|this, _, window, cx| this.open_move(window, cx))),
                    )
                    .child(
                        Button::new("racks-make-room")
                            .outline()
                            .small()
                            .w_full()
                            .icon(icon(Icon::Plus))
                            .label("Make a room of these")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_new_room(Some(make.clone()), window, cx);
                            })),
                    )
                    .when(rows, |el| {
                        el.child(self.row_button("racks-row", "Put them in a row".into(), them, this, cx))
                    }),
            )
            .child(section("Selected", cx).child(div().flex().flex_col().mx(px(-8.)).children(
                racks.iter().take(200).map(|r| {
                    let id = r.id.clone();
                    let units = format!("{}U", r.ru_height);
                    row(key("racks-row", element_name(&id)), format!("{}, {units}", r.name), false, cx)
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(r.name.clone()))
                        .when(on_wall(r), |el| el.child(div().text_xs().text_color(muted).child("wall")))
                        .child(div().flex_none().font_family(MONO).text_xs().text_color(muted).child(units))
                        .on_click(cx.listener(move |this, _, _, cx| this.show_rack(id.clone(), cx)))
                }),
            )))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .child(
                        Button::new("racks-duplicate")
                            .outline()
                            .small()
                            .icon(icon(Icon::Duplicate))
                            .label("Duplicate")
                            .on_click(cx.listener(|this, _, _, cx| this.duplicate(cx))),
                    )
                    .child(
                        Button::new("racks-delete")
                            .outline()
                            .small()
                            .icon(icon(Icon::Trash))
                            .label("Delete racks")
                            .on_click(cx.listener(move |this, _, _, cx| this.delete_racks(twin.clone(), cx))),
                    ),
            )
    }

    /// A button that opens the rows some racks can go in.
    pub(super) fn row_button(
        &self,
        id: &'static str,
        label: SharedString,
        racks: Vec<Id>,
        this: WeakEntity<Self>,
        _: &App,
    ) -> impl IntoElement + use<> {
        Button::new(id)
            .outline()
            .small()
            .w_full()
            .justify_between()
            .accessibility_label(format!("Row: {label}"))
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu(move |menu, window, cx| {
                let entries = this.upgrade().and_then(|t| t.read(cx).row_entries(&racks));
                fill(menu.min_w(px(200.)), entries.unwrap_or_default(), &this, window, cx)
            })
    }

    /// The rows of a room, with what can be done with each.
    pub(super) fn render_rows(&self, room: &Id, cx: &mut Context<Self>) -> Option<Div> {
        let rows = self.rows_in(room);
        if rows.is_empty() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let held =
            |row: &Id| self.document().racks.iter().filter(|r| r.location_id.as_ref() == Some(row)).count();
        Some(section(format!("Rows · {}", rows.len()), cx).child(div().flex().flex_col().children(
            rows.into_iter().map(|(id, name)| {
                let (edit, gone) = (id.clone(), id.clone());
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().min_w_0().truncate().text_sm().child(name.clone()))
                    .child(
                        div()
                            .flex_none()
                            .font_family(MONO)
                            .text_xs()
                            .text_color(muted)
                            .child(count(held(&id), "rack")),
                    )
                    .child(
                        tool(
                            key("row-rename", element_name(&id)),
                            Icon::Edit,
                            format!("Rename {name}"),
                            false,
                        )
                        .xsmall()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_naming(Named::Row(edit.clone()), window, cx);
                        })),
                    )
                    .child(
                        tool(
                            key("row-delete", element_name(&id)),
                            Icon::Trash,
                            format!("Delete {name}. Its racks stay in the room"),
                            false,
                        )
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.edit("Delete row", cx, |d| {
                                areas::keeping_order(d, |d| places::remove(d, &gone))
                            }) {
                                audio::play(Sound::Delete, cx);
                                this.say_done("Deleted the row. Its racks are still in the room.", cx);
                            }
                        })),
                    )
            }),
        )))
    }

    /// Copies of whole racks, put where the person is looking.
    pub(super) fn put_racks(&mut self, copied: &Copied, label: &str, beside: bool, cx: &mut Context<Self>) {
        let room = self.room_in_view().filter(|id| self.document().locations.contains(id.as_str()));
        let in_room = |id: &Id| {
            let at = self.floor.place_of(id).and_then(|i| self.area_of_rack(i));
            at.unwrap_or_default() == room
        };
        // A clone stands beside the last of the originals, and a paste beside the rack in hand.
        let after = match beside {
            true => self.floor.racks.iter().rfind(|id| copied.racks.iter().any(|r| r.id == **id)).cloned(),
            false => self.rack.clone().filter(in_room),
        };
        let mut made = Vec::new();
        let before = Stock::of(self.document());
        if !self.edit(label, cx, |d| {
            let to = if beside { Goes::Same } else { Goes::Room(room.as_ref()) };
            made = copied.paste_racks(d, &to, after.as_ref());
        }) {
            return;
        }
        let Some(first) = made.first().cloned() else { return };
        self.arrive(first.clone(), cx);
        if made.len() > 1 {
            self.picked = made.clone();
        }
        let d = self.document();
        let place = d.racks.get(first.as_str()).and_then(|r| areas::area_of(d, r));
        let to = place.map_or(String::new(), |l| format!(" to {}", areas::name(d, Some(&l.id))));
        let came = Stock::of(d).since(before);
        let text = match made.as_slice() {
            [one] => {
                let name = d.racks.get(one.as_str()).map(|r| r.name.clone()).unwrap_or_default();
                format!("Added {name}{to}, with {came}.")
            }
            _ => format!("Added {came}{to}."),
        };
        self.say_done(text, cx);
    }

    /// Rooms that lost their last rack just now and that only the diagram or a floor plan has a use for.
    /// They go on showing until the project is closed.
    pub(super) fn keep_shown(&self, before: &[Option<Id>], document: &Document) -> Shown {
        let mut shown = self.shown.clone();
        let is_room =
            |id: &&Id| document.locations.get(id.as_str()).is_some_and(|l| l.kind == LocationKind::Room);
        for id in before.iter().flatten().filter(is_room) {
            if !shown.empty.contains(id) {
                shown.empty.push(id.clone());
            }
        }
        shown.empty.retain(|id| is_room(&id));
        shown.closed.retain(|p| p.as_ref().is_none_or(|id| document.locations.contains(id.as_str())));
        shown
    }
}
