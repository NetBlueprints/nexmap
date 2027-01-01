//! Details of whatever is chosen: a rack, a device, several devices or a cable.

use std::{collections::HashSet, time::Duration};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{LengthUnit, fit::check_ports, topology::Belongs};
use nexmap_ground::find::Target as Standing;
use nexmap_model::{
    Airflow, Device, DeviceType, Id, Interface, Lifecycle, Mount, PortRef, PowerFeed, Rack, RackAccessory,
};
use nexmap_rack::{
    Fleet, Side, Width, areas,
    budget::power_words,
    catalogue::{RACK_KINDS, RackKind},
    gear::{
        is_cable_manager, is_full_depth, is_pdu, is_rack_ups, is_transfer_switch, needs_power_cord,
        passes_through,
    },
    models::{Model, apply_model, models_for},
    mounting::{self, MOST_LIFT_MM, millimetres, on_wall, usual_lift},
    placement::{Fixing, Slot, belongs_in_a_rack, place, resize_rack},
    power::{kilowatts, strip_rating},
    trace::{unwired, wired_through},
};

use super::{
    bits::{fact, key, meter, row, section, segments, tool},
    connect::wire_words,
    library::element_name,
    palette::hex,
    view::{RackDesigner, RackEvent},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::fields::{TALL, TextField, is_date},
    motion,
    theme::MONO,
    ui::{Held, Tone, eyebrow, name_field, put_name, tab_leaves},
    watch,
};

/// The most ports or devices listed at once.
const LONGEST: usize = 200;

/// The heading of a list, with how many it has and how many of them are shown.
fn listed(name: &str, all: usize) -> String {
    if all > LONGEST { format!("{name} · {LONGEST} of {all}") } else { format!("{name} · {all}") }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Target {
    #[default]
    Nothing,
    Rack(Id),
    Device(Id),
    Several(Vec<Id>),
    /// Racks chosen together.
    Racks(Vec<Id>),
    Cable(Id),
    /// Cables chosen together.
    Cables(Vec<Id>),
    /// An area, by its place. `None` is for the racks without one.
    Area(Option<Id>),
    /// A note has fields of its own, as its text runs over several lines.
    Note(Id),
}

impl Target {
    /// Whether this field is the name of a room or a rack.
    fn names(&self, field: Field) -> bool {
        field == Field::AreaName || field == Field::Name && matches!(self, Self::Rack(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Role,
    Vendor,
    Model,
    Watts,
    Weight,
    Depth,
    Span,
    Amps,
    Volts,
    Output,
    Owner,
    AssetTag,
    Serial,
    Warranty,
    Notes,
    Height,
    MaxWatts,
    MaxWeight,
    Label,
    Length,
    FirstTag,
    /// How far a rack on a wall is above the floor.
    Lift,
    AreaName,
    AreaNote,
}

/// How long somebody has to stop typing before what they typed is stored.
const PAUSE: Duration = Duration::from_millis(700);

impl Field {
    /// Whether half of it can stand in the design for a moment, as half a word can and half a
    /// figure cannot.
    fn is_words(self) -> bool {
        matches!(
            self,
            Self::Name
                | Self::Role
                | Self::Vendor
                | Self::Model
                | Self::Owner
                | Self::AssetTag
                | Self::Serial
                | Self::Notes
                | Self::Label
                | Self::AreaName
                | Self::AreaNote
        )
    }

    /// Whether this value of it takes several lines: a note, and what else has some already.
    fn needs_lines(self, value: &str) -> bool {
        let is_name = matches!(self, Self::Name | Self::AreaName);
        matches!(self, Self::Notes | Self::AreaNote)
            || self.is_words() && !is_name && value.contains(['\n', '\r', '\t'])
    }
}

struct Entry {
    field: Field,
    input: TextField,
    /// What the document said when the field was last filled in.
    known: String,
    /// What the field held then, or when it was last stored. Nothing is typed until it holds
    /// something else.
    shown: Held,
    /// What the document said when somebody came to the field, for Esc.
    before: String,
    _events: Subscription,
}

/// The text fields on show, and what they belong to. They remember it, so text
/// typed for one device can never be stored on the next one.
#[derive(Default)]
pub struct Fields {
    target: Target,
    entries: Vec<Entry>,
}

fn number(value: Option<f64>) -> String {
    value.filter(|v| v.is_finite()).map_or(String::new(), |v| v.to_string())
}

/// An empty field clears the figure. Anything else must be a number from 0 up.
fn figure(text: &str) -> Result<Option<f64>, String> {
    let text = text.trim().replace(',', "");
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() && (0. ..=1e9).contains(&value) => Ok(Some(value)),
        _ => Err(format!("“{text}” is not a number. The old value is kept.")),
    }
}

/// A length as typed, in feet as files hold it. A unit written after the number counts,
/// and a comma may stand before the decimals, as it does where metres are used.
fn length(text: &str, unit: LengthUnit) -> Result<Option<f64>, String> {
    let lower = text.trim().to_lowercase();
    let (number, unit) = [("ft", LengthUnit::Feet), ("m", LengthUnit::Metres)]
        .into_iter()
        .find_map(|(word, unit)| Some((lower.strip_suffix(word)?, unit)))
        .unwrap_or((&lower, unit));
    let decimal =
        matches!(number.trim().split_once(','), Some((_, d)) if d.len() < 3 && !number.contains('.'));
    let number = if decimal { number.replace(',', ".") } else { number.to_owned() };
    Ok(figure(&number)?.map(|length| unit.to_feet(length)))
}

fn words(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A note keeps its spaces and blank lines, as it does beside the diagram.
fn note(text: &str) -> Option<String> {
    words(text).map(|_| text.to_owned())
}

/// Counts a tag up: "A-0099" gives "A-0100". A tag without a number gets one.
pub(super) fn count_up(first: &str, by: usize) -> String {
    let digits = first.chars().rev().take_while(char::is_ascii_digit).count().min(15);
    let (head, tail) = first.split_at(first.len() - digits);
    match tail.parse::<u64>() {
        Ok(start) => format!("{head}{:0width$}", start + by as u64, width = digits),
        Err(_) if by == 0 => first.to_owned(),
        Err(_) => format!("{first}-{}", by + 1),
    }
}

/// The units that these take in racks. What hangs on a wall takes none.
fn units_taken(devices: &[Device]) -> i64 {
    let slots = devices.iter().filter(|d| nexmap_rack::gear::has_slot(d)).map(Slot::of);
    slots.filter(|s| s.fixing == Fixing::Rack).map(|s| i64::from(s.span)).sum()
}

/// "1U · 350 W · 5 kg · 449 mm"
fn figures(model: &Model) -> String {
    let mut parts = vec![format!("{}U", model.span)];
    parts.extend(model.watts.map(|w| format!("{w} W")));
    parts.extend(model.output_watts.map(|w| format!("{w} W output")));
    parts.push(format!("{} kg", model.weight_kg));
    parts.extend(model.depth_mm.map(|d| format!("{d} mm")));
    parts.join(" · ")
}

impl RackDesigner {
    fn target(&self, cx: &App) -> Target {
        if let Some(cable) = &self.cable {
            if !self.beside.is_empty() {
                return Target::Cables(self.chosen_cables());
            }
            return Target::Cable(cable.clone());
        }
        if let Some(note) = &self.note {
            return Target::Note(note.clone());
        }
        if let Some(place) = &self.area {
            return Target::Area(place.clone());
        }
        let chosen = self.chosen(cx);
        match chosen.as_slice() {
            [] if self.picked.len() > 1 => Target::Racks(self.picked.clone()),
            [] => self.rack.clone().map_or(Target::Nothing, Target::Rack),
            [one] => Target::Device(one.id.clone()),
            many => Target::Several(many.iter().map(|d| d.id.clone()).collect()),
        }
    }

    fn fields_of(&self, target: &Target) -> Vec<Field> {
        use Field::*;
        match target {
            Target::Nothing | Target::Note(_) => vec![],
            Target::Area(None) | Target::Racks(_) | Target::Cables(_) => vec![],
            Target::Area(Some(_)) => vec![AreaName, AreaNote],
            Target::Rack(id) => {
                let mut fields = vec![Name, Height, MaxWatts, MaxWeight, Depth, Notes];
                if self.document().racks.get(id.as_str()).is_some_and(on_wall) {
                    fields.push(Lift);
                }
                fields
            }
            Target::Cable(_) => vec![Label, Length, Notes],
            Target::Several(_) => vec![Owner, FirstTag],
            Target::Device(id) => {
                let mut fields = vec![Name, Vendor, Model, Role, Watts, Weight, Depth, Span];
                if let Some(device) = self.floor.device(id) {
                    if is_pdu(device) {
                        fields.extend([Amps, Volts]);
                    } else if is_rack_ups(device) {
                        fields.push(Output);
                    }
                }
                fields.extend([Owner, AssetTag, Serial, Warranty, Notes]);
                fields
            }
        }
    }

    fn stored(&self, target: &Target, field: Field) -> String {
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        match target {
            Target::Rack(id) => {
                let Some(rack) = self.document().racks.get(id.as_str()) else { return String::new() };
                match field {
                    Field::Name => rack.name.clone(),
                    Field::Height => rack.ru_height.to_string(),
                    Field::MaxWatts => number(rack.max_watts),
                    Field::MaxWeight => number(rack.max_weight_kg),
                    Field::Depth => number(rack.depth_mm),
                    Field::Lift => number(rack.floor_mm),
                    Field::Notes => text(&rack.notes),
                    _ => String::new(),
                }
            }
            Target::Area(place) => {
                let place = place.as_ref().and_then(|id| self.document().locations.get(id.as_str()));
                match (field, place) {
                    (Field::AreaName, Some(place)) => place.name.clone(),
                    (Field::AreaNote, Some(place)) => text(&place.notes),
                    _ => String::new(),
                }
            }
            Target::Cable(id) => {
                let Some(cable) = self.document().rack_cables.get(id.as_str()) else { return String::new() };
                match field {
                    Field::Label => text(&cable.label),
                    Field::Length => cable.length_ft.map_or(String::new(), |feet| self.unit.number(feet)),
                    Field::Notes => text(&cable.notes),
                    _ => String::new(),
                }
            }
            Target::Device(id) => {
                let Some(d) = self.floor.device(id) else { return String::new() };
                match field {
                    Field::Name => d.name.clone(),
                    Field::Vendor => text(&d.vendor),
                    Field::Model => text(&d.model),
                    Field::Role => text(&d.role),
                    Field::Watts => number(d.watts),
                    Field::Weight => number(d.weight_kg),
                    Field::Depth => number(d.depth_mm),
                    Field::Span => Slot::of(d).span.to_string(),
                    Field::Amps => number(d.rated_amps),
                    Field::Volts => number(d.rated_volts),
                    Field::Output => number(d.rated_watts),
                    Field::Owner => text(&d.owner),
                    Field::AssetTag => text(&d.asset_tag),
                    Field::Serial => text(&d.serial),
                    Field::Warranty => text(&d.warranty_expiry),
                    Field::Notes => text(&d.notes),
                    _ => String::new(),
                }
            }
            Target::Several(ids) if field == Field::Owner => {
                let mut owners = ids.iter().filter_map(|id| Some(text(&self.floor.device(id)?.owner)));
                let first = owners.next().unwrap_or_default();
                if owners.all(|o| o == first) { first } else { String::new() }
            }
            _ => String::new(),
        }
    }

    /// Brings the text fields in line with what is chosen and what it says now.
    pub(super) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_note(window, cx);
        let target = self.target(cx);
        let wanted = self.fields_of(&target);
        let same = self.fields.target == target
            && self.fields.entries.iter().map(|e| e.field).eq(wanted.iter().copied());
        if !same {
            // Until somebody measures it, a rack hangs at the usual height.
            let usual = match &target {
                Target::Rack(id) => self.document().racks.get(id.as_str()).map(usual_lift),
                _ => None,
            };
            let lift = usual.map_or(String::new(), |mm| format!("Usually {mm}"));
            let entries = wanted
                .into_iter()
                .map(|field| {
                    let known = self.stored(&target, field);
                    let hint = match field {
                        Field::Warranty => "2027-01-31",
                        Field::FirstTag => "A-0100",
                        Field::Role => "core, access",
                        Field::Lift => lift.as_str(),
                        Field::Owner if matches!(target, Target::Several(_)) => "Same for all",
                        _ => "",
                    };
                    let value = known.clone();
                    let hint = hint.to_owned();
                    let is_name = target.names(field);
                    let several = field.needs_lines(&value);
                    let heard = move |this: &mut Self, event: &InputEvent, cx: &mut Context<Self>| match event
                    {
                        InputEvent::PressEnter { .. } if several => {}
                        InputEvent::Blur | InputEvent::PressEnter { .. } => this.keep_fields(cx),
                        InputEvent::Focus => this.came_to(field),
                        InputEvent::Change if field.is_words() => this.keep_soon(cx),
                        _ => {}
                    };
                    let (input, events) = if several {
                        let area = cx
                            .new(|cx| TextareaState::new(window, cx).placeholder(hint).default_value(value));
                        let events = cx.subscribe(&area, move |this, _, event, cx| heard(this, event, cx));
                        (TextField::Area(area), events)
                    } else {
                        let line = cx.new(|cx| {
                            let input = InputState::new(window, cx).placeholder(hint).default_value(value);
                            if is_name { name_field(input) } else { input }
                        });
                        let events = cx.subscribe(&line, move |this, _, event, cx| heard(this, event, cx));
                        (TextField::Line(line), events)
                    };
                    let shown = Held::new(input.value(cx));
                    Entry { field, input, before: known.clone(), known, shown, _events: events }
                })
                .collect();
            self.fields = Fields { target, entries };
            return;
        }
        for i in 0..self.fields.entries.len() {
            let now = self.stored(&self.fields.target, self.fields.entries[i].field);
            let is_name = self.fields.target.names(self.fields.entries[i].field);
            let entry = &mut self.fields.entries[i];
            if entry.known != now {
                // Somebody is still at it, and a space at the end is on its way to a next word.
                let typing = entry.input.focus_handle(cx).is_focused(window)
                    && entry.input.value(cx).trim() == now.as_str();
                entry.known = now.clone();
                if !typing {
                    match &entry.input {
                        TextField::Line(input) if is_name => put_name(input, now, window, cx),
                        input => input.set(now, window, cx),
                    }
                    entry.shown = Held::new(entry.input.value(cx));
                }
            }
        }
    }

    /// Types into the name field on show, as a person would. Used by tests.
    pub fn type_name(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.fields.entries.iter().find(|e| e.field == Field::Name) {
            let text = text.to_owned();
            entry.input.set(text, window, cx);
        }
    }

    /// Puts the cursor in the name field on show. Used by tests.
    pub fn enter_name(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.enter(Field::Name, window, cx);
    }

    /// Puts the cursor in the notes on show. Used by tests.
    pub fn enter_notes(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.enter(Field::Notes, window, cx);
    }

    fn enter(&self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.fields.entries.iter().find(|e| e.field == field) {
            entry.input.focus_handle(cx).focus(window, cx);
        }
    }

    /// Types how high a rack hangs, and leaves the field. Used by tests.
    pub fn type_height(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.fields.entries.iter().find(|e| e.field == Field::Lift) {
            let text = text.to_owned();
            entry.input.set(text, window, cx);
        }
        self.keep_fields(cx);
    }

    /// Stores what stands in the fields, before the design is saved or left.
    pub fn keep_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.is_some() {
            self.finish_naming(true, window, cx);
        }
        self.keep_stock(window, cx);
        self.keep_fields(cx);
    }

    /// Stores words after a pause in typing, so that nothing is lost if the app stops. What cannot
    /// be stored is not spoken of before the field is left.
    fn keep_soon(&mut self, cx: &mut Context<Self>) {
        self.pausing = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| {
                let target = this.fields.target.clone();
                if matches!(target, Target::Several(_)) {
                    return;
                }
                for i in 0..this.fields.entries.len() {
                    let entry = &this.fields.entries[i];
                    let (field, value) = (entry.field, entry.input.value(cx));
                    let Some(value) = entry.shown.changed(value).filter(|_| field.is_words()) else {
                        continue;
                    };
                    if value.trim() != entry.known && this.store(&target, field, &value, cx).is_ok() {
                        let entry = &mut this.fields.entries[i];
                        (entry.known, entry.shown) = (value.to_string(), Held::new(value));
                    }
                }
            });
        });
    }

    fn came_to(&mut self, field: Field) {
        let now = self.stored(&self.fields.target, field);
        if let Some(entry) = self.fields.entries.iter_mut().find(|e| e.field == field) {
            entry.before = now;
        }
        self.unseen.set(Some(field));
    }

    /// Scrolls to a field once the keyboard is in it, as Tab may lead below the edge.
    fn in_sight(&self, field: Field) -> impl IntoElement + use<> {
        let (unseen, scroll) = (self.unseen.clone(), self.details.clone());
        canvas(
            move |spot, window, _| {
                if unseen.get() != Some(field) {
                    return;
                }
                unseen.set(None);
                let shown = scroll.bounds();
                let by = (spot.top() - px(12.) - shown.top()).min(px(0.))
                    + (spot.bottom() + px(12.) - shown.bottom()).max(px(0.));
                if by != px(0.) {
                    scroll.set_offset(scroll.offset() - point(px(0.), by));
                    motion::once_more(window);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// Gives the field that somebody types in what it said before. A note of several lines keeps what
    /// was typed, which would be much to lose for one key.
    pub(super) fn put_back_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let entries = &self.fields.entries;
        let Some(i) = entries.iter().position(|e| e.input.focus_handle(cx).is_focused(window)) else {
            return false;
        };
        let entry = &self.fields.entries[i];
        let (field, before, target) = (entry.field, entry.before.clone(), self.fields.target.clone());
        if matches!(entry.input, TextField::Area(_))
            || entry.shown.changed(entry.input.value(cx)).is_none() && self.stored(&target, field) == before
        {
            return true;
        }
        self.pausing = Task::ready(());
        // A pause in typing may have stored some of it.
        if self.stored(&target, field) != before {
            let _ = self.store(&target, field, &before, cx);
        }
        let now = self.stored(&target, field);
        let entry = &mut self.fields.entries[i];
        match &entry.input {
            TextField::Line(input) if target.names(field) => put_name(input, now.clone(), window, cx),
            input => input.set(now.clone(), window, cx),
        }
        (entry.known, entry.shown) = (now, Held::new(entry.input.value(cx)));
        true
    }

    /// Stores what has been typed since the fields were filled in.
    pub(super) fn keep_fields(&mut self, cx: &mut Context<Self>) {
        // A note is stored as it is typed. This ends the step.
        self.session.update(cx, |session, cx| session.finish_typing(cx));
        let target = self.fields.target.clone();
        let entries = self.fields.entries.iter().enumerate();
        let typed: Vec<(usize, Field, SharedString)> =
            entries.filter_map(|(i, e)| Some((i, e.field, e.shown.changed(e.input.value(cx))?))).collect();
        for (i, field, value) in typed {
            let entry = &mut self.fields.entries[i];
            (entry.known, entry.shown) = (value.to_string(), Held::new(value.clone()));
            if let Err(why) = self.store(&target, field, &value, cx) {
                // Not the stored value, so the next pass puts that back.
                self.fields.entries[i].known = "\u{0}".into();
                self.refuse(why, cx);
            }
        }
    }

    fn store(
        &mut self,
        target: &Target,
        field: Field,
        value: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match target {
            Target::Nothing | Target::Note(_) | Target::Racks(_) | Target::Cables(_) => {}
            Target::Rack(id) => {
                let id = id.clone();
                let value = value.to_owned();
                let number = match field {
                    Field::Name | Field::Notes => None,
                    _ => figure(&value)?,
                };
                if field == Field::Name && value.trim().is_empty() {
                    return Err("A rack needs a name. The old one is kept.".into());
                }
                if field == Field::Lift && number.is_some_and(|mm| mm > MOST_LIFT_MM) {
                    return Err(format!(
                        "That is more than {} above the floor. The old height is kept.",
                        millimetres(MOST_LIFT_MM)
                    ));
                }
                let mut got = None;
                self.edit("Edit rack", cx, |d| {
                    if field == Field::Height {
                        got = number.and_then(|n| resize_rack(d, id.as_str(), n as i32));
                        return;
                    }
                    d.racks.update(id.as_str(), |r: &mut Rack| match field {
                        Field::Name => r.name = value.trim().to_owned(),
                        Field::Notes => r.notes = note(&value),
                        Field::MaxWatts => r.max_watts = number,
                        Field::MaxWeight => r.max_weight_kg = number,
                        Field::Depth => r.depth_mm = number,
                        Field::Lift => r.floor_mm = number,
                        _ => {}
                    });
                });
                if field == Field::Height {
                    let asked = number.map(|n| n as i32);
                    match got {
                        Some(got) if asked.is_some_and(|asked| asked > got) => {
                            return Err(format!("A rack like this has {got}U at most."));
                        }
                        Some(got) if asked != Some(got) => {
                            return Err(format!("The rack is {got}U, which is as low as its gear allows."));
                        }
                        None => return Err("A rack needs a height in units.".into()),
                        _ => {}
                    }
                }
            }
            Target::Area(place) => {
                let Some(id) = place else { return Ok(()) };
                if field == Field::AreaName && value.trim().is_empty() {
                    return Err("A room needs a name. The old one is kept.".into());
                }
                self.edit("Edit room", cx, |d| {
                    d.locations.update(id.as_str(), |l| match field {
                        Field::AreaName => l.name = value.trim().to_owned(),
                        _ => l.notes = note(value),
                    });
                });
            }
            Target::Cable(id) => {
                let number = if field == Field::Length { length(value, self.unit)? } else { None };
                self.edit("Edit cable", cx, |d| {
                    d.rack_cables.update(id.as_str(), |c| match field {
                        Field::Label => c.label = words(value),
                        Field::Notes => c.notes = note(value),
                        _ => c.give_length(number),
                    });
                });
            }
            Target::Several(ids) => match field {
                Field::Owner => {
                    self.edit("Set owner", cx, |d| {
                        for id in ids {
                            d.devices.update(id.as_str(), |d| d.owner = words(value));
                        }
                    });
                }
                Field::FirstTag => {
                    let Some(first) = words(value) else { return Ok(()) };
                    let tagged = self.edit("Number asset tags", cx, |d| {
                        for (i, id) in ids.iter().enumerate() {
                            d.devices.update(id.as_str(), |d| d.asset_tag = Some(count_up(&first, i)));
                        }
                    });
                    if !tagged {
                        return Ok(());
                    }
                    self.say_done(
                        format!(
                            "Tagged {} devices, {first} to {}.",
                            ids.len(),
                            count_up(&first, ids.len() - 1)
                        ),
                        cx,
                    );
                }
                _ => {}
            },
            Target::Device(id) => {
                let number = match field {
                    Field::Watts
                    | Field::Weight
                    | Field::Depth
                    | Field::Span
                    | Field::Amps
                    | Field::Volts
                    | Field::Output => figure(value)?,
                    _ => None,
                };
                if field == Field::Name && value.trim().is_empty() {
                    return Err("A device needs a name. The old one is kept.".into());
                }
                if field == Field::Warranty && !value.trim().is_empty() && !is_date(value.trim()) {
                    return Err("Write the date as 2027-03-31. The old one is kept.".into());
                }
                if field == Field::Span {
                    let span = number.map_or(0, |n| n as i32);
                    let is_rail = self
                        .document()
                        .devices
                        .get(id.as_str())
                        .is_some_and(|d| d.mount == Some(Mount::Rail));
                    if span < 1 {
                        return Err("Height is at least 1U.".into());
                    }
                    if span > Device::MAX_UNITS && !is_rail {
                        return Err(format!("Height is at most {}U.", Device::MAX_UNITS));
                    }
                    return self.replace(id, |slot| slot.span = span, cx);
                }
                self.edit("Edit device", cx, |d| {
                    d.devices.update(id.as_str(), |d: &mut Device| match field {
                        Field::Name => d.name = value.trim().to_owned(),
                        Field::Vendor => d.vendor = words(value),
                        Field::Model => d.model = words(value),
                        Field::Role => d.role = words(value),
                        Field::Watts => d.watts = number,
                        Field::Weight => d.weight_kg = number,
                        Field::Depth => d.depth_mm = number,
                        Field::Amps => d.rated_amps = number,
                        Field::Volts => d.rated_volts = number,
                        Field::Output => d.rated_watts = number,
                        Field::Owner => d.owner = words(value),
                        Field::AssetTag => d.asset_tag = words(value),
                        Field::Serial => d.serial = words(value),
                        Field::Warranty => d.warranty_expiry = words(value),
                        Field::Notes => d.notes = note(value),
                        _ => {}
                    });
                });
            }
        }
        Ok(())
    }

    /// Changes how a device sits in its rack, if there is room for it that way.
    fn replace(
        &mut self,
        id: &Id,
        change: impl FnOnce(&mut Slot),
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(device) = self.floor.device(id) else { return Ok(()) };
        let mut slot = Slot::of(device);
        change(&mut slot);
        let rack = device.rack_id.clone().filter(|_| device.ru.is_some());
        let mut result = Ok(());
        self.edit("Move", cx, |d| match &rack {
            Some(rack) => {
                result = place(d, id.as_str(), rack.as_str(), &slot).map_err(|e| e.to_string());
            }
            None => {
                d.devices.update(id.as_str(), |d| d.ru_span = Some(slot.span));
            }
        });
        result
    }

    fn set_slot(&mut self, id: &Id, change: impl FnOnce(&mut Slot), cx: &mut Context<Self>) {
        match self.replace(id, change, cx) {
            Ok(()) => audio::play(Sound::Snap, cx),
            Err(why) => self.refuse(why, cx),
        }
    }

    // ---- drawing ---------------------------------------------------------

    pub(super) fn field(&self, field: Field, label: &'static str, cx: &App) -> Option<Div> {
        let entry = self.fields.entries.iter().find(|e| e.field == field)?;
        let input = match &entry.input {
            TextField::Line(state) => Input::new(state).small().aria_label(label).into_any_element(),
            TextField::Area(state) => {
                tab_leaves(Textarea::new(state).h(TALL).aria_label(label).text_sm()).into_any_element()
            }
        };
        Some(
            div()
                .debug_selector(move || format!("field-{label}"))
                .relative()
                .child(self.in_sight(field))
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(eyebrow(label, cx))
                .child(input),
        )
    }

    fn pair(&self, a: Option<Div>, b: Option<Div>) -> Div {
        div().flex().gap_2().children(a).children(b)
    }

    pub(super) fn render_details(&mut self, cx: &mut Context<Self>) -> Div {
        match self.fields.target.clone() {
            Target::Nothing => section("Rooms and racks", cx).child(
                div().text_sm().text_color(cx.theme().muted_foreground).child(
                    "Nothing is chosen. Click a room to see what is known about it, or add a rack to it.",
                ),
            ),
            Target::Racks(ids) => self.render_racks_together(&ids, cx),
            Target::Rack(id) => self.render_rack(&id, cx),
            Target::Area(place) => self.render_area(place, cx),
            Target::Device(id) => self.render_device(&id, cx),
            Target::Several(ids) => self.render_several(&ids, cx),
            Target::Cable(id) => self.render_cable(&id, cx),
            Target::Cables(ids) => self.render_cables(&ids, cx),
            Target::Note(id) => self.render_note(&id, cx),
        }
    }

    pub(super) fn title(&self, glyph: Icon, name: String, about: String, cx: &App) -> Div {
        let theme = cx.theme();
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(34.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme.border)
                    .child(icon(glyph).small()),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(
                        div()
                            .truncate()
                            .font_family(MONO)
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground)
                            .child(about),
                    ),
            )
    }

    fn render_rack(&mut self, id: &Id, cx: &mut Context<Self>) -> Div {
        let Some(rack) = self.document().racks.get(id.as_str()).cloned() else { return div() };
        let index = self.active().unwrap_or(0);
        let racks = self.floor.racks.len();
        let report = self.work.as_ref().and_then(|w| w.analysis.rack(id.as_str())).cloned();
        let kind = RACK_KINDS.iter().find(|k| Some(k.key) == rack.preset_id.as_deref());
        // The kinds are named by their height, and somebody may have typed another one.
        let kind = kind.filter(|k| k.height == rack.ru_height);
        let gear: Vec<(Id, String, String, bool)> = self
            .floor
            .top_down(index)
            .into_iter()
            .map(|d| (d.id.clone(), d.name.clone(), Slot::of(d).units(), Slot::of(d).side == Side::Rear))
            .collect();
        let this = cx.entity().downgrade();
        let muted = cx.theme().muted_foreground;
        let (wall, flat) = (on_wall(&rack), mounting::bracket(&rack).is_some());

        let mut out = self.title(
            Icon::Rack,
            rack.name.clone(),
            kind.map_or_else(
                || format!("{}U · {}", rack.ru_height, mounting::describe(&rack)),
                |k| k.label.to_owned(),
            ),
            cx,
        );
        out = out.child(
            div()
                .flex()
                .child(
                    tool("rack-left", Icon::ArrowLeft, "Move left in the row", false)
                        .when(index == 0, |b| component::Disableable::disabled(b, true))
                        .on_click(cx.listener(|this, _, _, cx| this.move_rack(-1, cx))),
                )
                .child(
                    tool("rack-right", Icon::ArrowRight, "Move right in the row", false)
                        .when(index + 1 >= racks, |b| component::Disableable::disabled(b, true))
                        .on_click(cx.listener(|this, _, _, cx| this.move_rack(1, cx))),
                ),
        );
        let mut page = div().flex().flex_col().child(out);
        if let Some(report) = &report {
            let budget = &report.budget;
            let share = |used: f64, most: Option<f64>| most.filter(|m| *m > 0.).map(|m| used / m);
            let tone = |over: bool, share: Option<f64>| match share {
                _ if over => Tone::Bad,
                Some(share) if share > 0.8 => Tone::Warning,
                _ => Tone::Neutral,
            };
            let (watts, weight) =
                (share(budget.watts, budget.max_watts), share(budget.weight_kg, budget.max_weight_kg));
            page = page.child(
                section("Capacity", cx)
                    .child(meter(
                        "Space",
                        format!("{} / {}U", budget.used, budget.height),
                        Some(budget.fullness()),
                        tone(false, Some(budget.fullness() - 0.1)),
                        cx,
                    ))
                    .child(meter(
                        "Power",
                        budget.power_words().replace(" of ", " / "),
                        watts,
                        tone(budget.over_watts(), watts),
                        cx,
                    ))
                    .child(meter(
                        "Weight",
                        budget.weight_words().replace(" of ", " / "),
                        weight,
                        tone(budget.over_weight(), weight),
                        cx,
                    ))
                    .children(
                        budget.power_missing().map(|words| div().text_xs().text_color(muted).child(words)),
                    ),
            );
            page = page.child(self.render_health(report, cx));
        }
        page.child(self.render_whereabouts(id, cx))
            .child(
                section("Rack", cx)
                    .children(self.field(Field::Name, "Name", cx))
                    .child(
                        div().flex().flex_col().gap_1().child(eyebrow("Kind", cx)).child(
                            Button::new("rack-kind")
                                .outline()
                                .small()
                                .w_full()
                                .label(kind.map_or(mounting::describe(&rack), |k| k.label))
                                .dropdown_caret(true)
                                .dropdown_menu(move |menu, _, _| {
                                    // Those that go where the rack is, floor or wall.
                                    let same = |kind: &&'static RackKind| on_wall(&kind.rack("")) == wall;
                                    RACK_KINDS.iter().filter(same).fold(menu, |menu, kind| {
                                        let this = this.clone();
                                        menu.item(PopupMenuItem::new(kind.label).on_click(move |_, _, cx| {
                                            let _ = this.update(cx, |this, cx| this.set_kind(kind, cx));
                                        }))
                                    })
                                }),
                        ),
                    )
                    .child(self.pair(
                        self.field(Field::Height, "Height, U", cx),
                        self.field(Field::Depth, if flat { "Length, mm" } else { "Depth, mm" }, cx),
                    ))
                    .child(self.pair(
                        self.field(Field::MaxWatts, "Power cap, W", cx),
                        self.field(Field::MaxWeight, "Weight cap, kg", cx),
                    ))
                    .children(self.field(Field::Notes, "Notes", cx)),
            )
            .child(self.render_notes(id, cx))
            .child(
                section(listed("Gear", gear.len()), cx)
                    .when(gear.is_empty(), |el| {
                        el.child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child("Nothing here yet. Pick something from the library, then a lit slot."),
                        )
                    })
                    .child(div().flex().flex_col().mx(px(-8.)).children(gear.into_iter().take(LONGEST).map(
                        |(id, name, units, rear)| {
                            let to = id.clone();
                            row(
                                key("rack-gear-row", element_name(&id)),
                                format!("{name}, {units}"),
                                false,
                                cx,
                            )
                            .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                            .when(rear, |el| el.child(div().text_xs().text_color(muted).child("rear")))
                            .child(
                                div().flex_none().font_family(MONO).text_xs().text_color(muted).child(units),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.reveal(&to, cx)))
                        },
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .child(
                        Button::new("rack-clone")
                            .outline()
                            .small()
                            .icon(icon(Icon::Duplicate))
                            .label("Clone rack")
                            .tooltip("Another rack like this, with its gear, its cables and its notes")
                            .on_click(cx.listener(|this, _, _, cx| this.clone_rack(cx))),
                    )
                    .child(
                        Button::new("rack-export-one")
                            .outline()
                            .small()
                            .icon(icon(Icon::Export))
                            .label("Export rack")
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.emit(RackEvent::Export { rack: this.rack.clone(), list: None });
                            })),
                    )
                    .child(
                        Button::new("rack-delete")
                            .outline()
                            .small()
                            .icon(icon(Icon::Trash))
                            .label("Delete rack")
                            .on_click(cx.listener(|this, _, _, cx| this.delete_current_rack(cx))),
                    ),
            )
    }

    fn set_kind(&mut self, kind: &'static nexmap_rack::catalogue::RackKind, cx: &mut Context<Self>) {
        let Some(id) = self.rack.clone() else { return };
        let mut after = self.document().clone();
        let got = match mounting::set_kind(&mut after, id.as_str(), kind) {
            Ok(got) => got,
            Err(why) => return self.refuse(why.to_string(), cx),
        };
        self.edit("Change rack kind", cx, |d| {
            let _ = mounting::set_kind(d, id.as_str(), kind);
        });
        if got != kind.height {
            self.say(
                format!("The rack stays {got}U, which is as low as its gear allows."),
                Tone::Warning,
                cx,
            );
        }
    }

    fn render_device(&mut self, id: &Id, cx: &mut Context<Self>) -> Div {
        let Some(device) = self.floor.device(id).cloned() else { return div() };
        let slot = Slot::of(&device);
        let mounted = device.ru.is_some()
            && device.rack_id.as_ref().is_some_and(|r| self.document().racks.contains(r.as_str()));
        let about = if mounted { slot.describe() } else { "Not in a rack".into() };
        let glyph = Icon::from_slug(device.device_type.as_str()).unwrap_or(Icon::Generic);
        let mut page = div().flex().flex_col().child(self.title(glyph, device.name.clone(), about, cx));
        let tasks = watch::list(self.tasks.as_ref(), Some(id), cx);
        if !tasks.is_empty() {
            page = page.child(section("Tasks", cx).children(tasks));
        }
        page = page.child(
            section("Device", cx)
                .children(self.field(Field::Name, "Name", cx))
                .child(
                    self.pair(self.field(Field::Vendor, "Make", cx), self.field(Field::Model, "Model", cx)),
                )
                .children(self.model_menu(&device, cx))
                .children(self.look_menu(&device, cx))
                .children(self.field(Field::Role, "Role", cx)),
        );
        page = page.child(self.render_placement(id, &slot, mounted, cx));
        page = page.child(self.render_power(&device, cx));
        page = page.child(
            section("Hardware", cx)
                .child(self.pair(
                    self.field(Field::Weight, "Weight, kg", cx),
                    self.field(Field::Depth, "Depth, mm", cx),
                ))
                .children(self.airflow_choice(&device, cx))
                .children(self.accessory_choice(&device, cx)),
        );
        page = page.child(
            section("Asset", cx)
                .child(self.status_menu(vec![id.clone()], device.status.clone(), cx))
                .child(self.belongs_menu(std::slice::from_ref(&device), cx))
                .child(self.pair(
                    self.field(Field::Owner, "Owner", cx),
                    self.field(Field::AssetTag, "Asset tag", cx),
                ))
                .child(self.pair(
                    self.field(Field::Serial, "Serial", cx),
                    self.field(Field::Warranty, "Warranty until", cx),
                ))
                .children(self.field(Field::Notes, "Notes", cx)),
        );
        page = page.child(self.render_ports(&device, cx));
        let on_diagram = !nexmap_rack::gear::is_parked(&device);
        let target = id.clone();
        page.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .px_4()
                .py_3()
                .when(mounted, |el| {
                    el.child(
                        Button::new("rack-unmount")
                            .outline()
                            .small()
                            .label("Unmount")
                            .on_click(cx.listener(|this, _, _, cx| this.unmount_selection(cx))),
                    )
                })
                .when(on_diagram, |el| {
                    el.child(
                        Button::new("rack-show-diagram").outline().small().label("Show on diagram").on_click(
                            cx.listener(move |_, _, _, cx| {
                                cx.emit(RackEvent::ShowOnDiagram(target.clone()));
                            }),
                        ),
                    )
                })
                .when(crate::between::has_floors(self.document(), cx), |el| {
                    let what = Standing::Thing(nexmap_model::SpotThing::device(id.clone()));
                    el.child(
                        Button::new("rack-show-floor")
                            .debug_selector(|| "rack-show-floor".into())
                            .outline()
                            .small()
                            .label(crate::between::show_words())
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(RackEvent::ShowOnFloor(what.clone()));
                            })),
                    )
                })
                .when(!on_diagram && !self.alone, |el| {
                    let id = id.clone();
                    el.child(
                        Button::new("rack-put-diagram")
                            .debug_selector(|| "rack-put-diagram".into())
                            .outline()
                            .small()
                            .label("Put on the diagram")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.put_on_diagram(std::slice::from_ref(&id), cx);
                            })),
                    )
                })
                .when(mounted, |el| {
                    el.child(
                        Button::new("rack-duplicate")
                            .outline()
                            .small()
                            .label("Duplicate")
                            .on_click(cx.listener(|this, _, _, cx| this.duplicate(cx))),
                    )
                    .child(
                        Button::new("rack-note-device")
                            .outline()
                            .small()
                            .label("Add a note")
                            .on_click(cx.listener(|this, _, window, cx| this.add_note(window, cx))),
                    )
                })
                .when(self.can_replace(id), |el| {
                    let id = id.clone();
                    el.child(
                        Button::new("rack-replace")
                            .debug_selector(|| "rack-replace".into())
                            .outline()
                            .small()
                            .label("Replace\u{2026}")
                            .tooltip("Other gear in its place, with its name, cables and notes")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_replace(&id, false, window, cx);
                            })),
                    )
                })
                .child(
                    Button::new("rack-delete-device")
                        .outline()
                        .small()
                        .label("Delete")
                        .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                ),
        )
    }

    /// Changes one property of a device from a choice, as one step.
    fn choose_for(&mut self, label: &str, id: &Id, change: impl FnOnce(&mut Device), cx: &mut Context<Self>) {
        self.edit(label, cx, |d| {
            d.devices.update(id.as_str(), change);
        });
        audio::play(Sound::Toggle, cx);
    }

    /// The models whose figures are known, for this kind of gear.
    fn model_menu(&self, device: &Device, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut known = models_for(device).peekable();
        known.peek()?;
        let known: Vec<&'static Model> = known.collect();
        let (this, id) = (cx.entity().downgrade(), device.id.clone());
        Some(
            Button::new("rack-model")
                .outline()
                .small()
                .w_full()
                .label("Fill in from a known model")
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    known.iter().fold(menu.scrollable(true).max_h(px(320.)), |menu, &model| {
                        let (this, id) = (this.clone(), id.clone());
                        menu.item(
                            PopupMenuItem::new(format!("{} · {}", model.name, figures(model))).on_click(
                                move |_, _, cx| {
                                    let _ = this.update(cx, |this, cx| this.fill_model(&id, model, cx));
                                },
                            ),
                        )
                    })
                })
                .into_any_element(),
        )
    }

    /// Which form of its kind it is, among those made for a rack.
    fn look_menu(&self, device: &Device, cx: &mut Context<Self>) -> Option<Div> {
        let kind = &device.device_type;
        let made = kind.looks().iter().filter(|look| look.units > 0).chain(kind.rack_looks());
        let looks: Vec<&'static nexmap_model::Look> = made.collect();
        if looks.len() < 2 {
            return None;
        }
        let now = device.look_word().map(|_| device.known_look());
        let shown: SharedString = match now {
            None => "Usual".into(),
            Some(Some(look)) => look.label.into(),
            Some(None) => "Set by a newer version".into(),
        };
        let now = now.flatten();
        let (this, id) = (cx.entity().downgrade(), device.id.clone());
        let button = Button::new("rack-look")
            .outline()
            .small()
            .w_full()
            .justify_between()
            .label(shown.clone())
            .accessibility_label(format!("Look: {shown}"))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                looks.iter().fold(menu.scrollable(true).max_h(px(320.)), |menu, &look| {
                    let (this, id) = (this.clone(), id.clone());
                    menu.item(PopupMenuItem::new(look.label).checked(now == Some(look)).on_click(
                        move |_, _, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.choose_for("Set look", &id, |d| d.set_look(look.key), cx);
                            });
                        },
                    ))
                })
            });
        Some(div().flex().flex_col().gap_1().child(eyebrow("Look", cx)).child(button))
    }

    fn fill_model(&mut self, id: &Id, model: &'static Model, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        if self.attempt("Fill in model", cx, |d| apply_model(d, id.as_str(), model)).is_some() {
            audio::play(Sound::Snap, cx);
            self.say_done(format!("Filled in the figures of the {}.", model.name), cx);
        }
    }

    /// Which way air goes through. Thin parts have no fans to ask about.
    fn airflow_choice(&self, device: &Device, cx: &mut Context<Self>) -> Option<Div> {
        if !is_full_depth(&device.device_type) || device.mount == Some(Mount::Rail) {
            return None;
        }
        let now = match device.airflow {
            Some(Airflow::RearToFront) => 1,
            Some(Airflow::Side) => 2,
            None | Some(Airflow::FrontToRear) => 0,
            // A word from a newer version is kept until another is chosen.
            Some(_) => 3,
        };
        let (this, id) = (cx.entity().downgrade(), device.id.clone());
        Some(div().flex().flex_col().gap_1().child(eyebrow("Airflow", cx)).child(segments(
            "rack-airflow",
            "Airflow",
            &[(0u8, "Front to rear"), (1, "Rear to front"), (2, "Side")],
            Some(now),
            cx,
            move |choice, _, cx| {
                let way = match choice {
                    1 => Airflow::RearToFront,
                    2 => Airflow::Side,
                    _ => Airflow::FrontToRear,
                };
                let _ = this.update(cx, |this, cx| {
                    this.choose_for("Set airflow", &id, |d| d.airflow = Some(way), cx);
                });
            },
        )))
    }

    /// Whether a plain part is a cable manager, which patch cords run through.
    fn accessory_choice(&self, device: &Device, cx: &mut Context<Self>) -> Option<Div> {
        if device.device_type != DeviceType::Generic {
            return None;
        }
        let (this, id) = (cx.entity().downgrade(), device.id.clone());
        Some(div().flex().flex_col().gap_1().child(eyebrow("Accessory", cx)).child(segments(
            "rack-accessory",
            "Accessory",
            &[(false, "None"), (true, "Cable manager")],
            Some(is_cable_manager(device)),
            cx,
            move |on, _, cx| {
                let what = if on { RackAccessory::CableManager } else { RackAccessory::None };
                let _ = this.update(cx, |this, cx| {
                    this.choose_for("Set accessory", &id, |d| d.rack_accessory = Some(what), cx);
                });
            },
        )))
    }

    /// One phase or three. A three-phase rating is given line to line.
    fn phase_choice(&self, device: &Device, cx: &mut Context<Self>) -> Div {
        let (this, id) = (cx.entity().downgrade(), device.id.clone());
        let three = device.rated_phases == Some(3);
        let whole = strip_rating(device).map(|w| format!("{} in all", kilowatts(w)));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(eyebrow("Circuit", cx))
            .child(segments(
                "rack-phases",
                "Circuit",
                &[(false, "Single-phase"), (true, "Three-phase")],
                Some(three),
                cx,
                move |three, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        let phases = Some(if three { 3 } else { 1 });
                        this.choose_for("Set circuit", &id, |d| d.rated_phases = phases, cx);
                    });
                },
            ))
            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(match (whole, three) {
                (Some(whole), true) => format!("{whole}. Volts are between two lines."),
                (Some(whole), false) => format!("{whole}."),
                (None, true) => "Volts are between two lines.".into(),
                (None, false) => "Fill in amps and volts to check its load.".into(),
            }))
    }

    fn render_placement(&self, id: &Id, slot: &Slot, mounted: bool, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let across = this.clone();
        let (face_id, width_id) = (id.clone(), id.clone());
        let rail = slot.fixing == Fixing::Rail;
        let choices: &'static [(Width, &'static str)] = if rail {
            &[(Width::Left, "Left rail"), (Width::Right, "Right rail")]
        } else {
            &[(Width::Full, "Full"), (Width::Left, "Left half"), (Width::Right, "Right half")]
        };
        let chosen = if rail { slot.channel() } else { slot.width };
        section("Placement", cx)
            .when(!mounted, |el| {
                let waits = self.floor.device(id).is_some_and(belongs_in_a_rack);
                let words = match waits {
                    true => "Waiting under Unplaced gear. Press it there, then a lit slot.",
                    false => "It does not go in a rack. A cable from one can go to it.",
                };
                el.child(div().text_sm().text_color(cx.theme().muted_foreground).child(words))
                    .when(!waits && !self.floor.racks.is_empty(), |el| el.child(self.plug_button(id, cx)))
            })
            .when(mounted, |el| {
                el.child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(
                            div().flex_1().flex().flex_col().gap_1().child(eyebrow("Lowest unit", cx)).child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .h(px(26.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(cx.theme().input)
                                    .child(
                                        tool("rack-down", Icon::ChevronDown, "Move down one unit", false)
                                            .xsmall()
                                            .on_click(cx.listener(|this, _, _, cx| this.nudge(-1, cx))),
                                    )
                                    .child(div().font_family(MONO).text_xs().child(format!("U{}", slot.ru)))
                                    .child(
                                        tool("rack-up", Icon::ChevronUp, "Move up one unit", false)
                                            .xsmall()
                                            .on_click(cx.listener(|this, _, _, cx| this.nudge(1, cx))),
                                    ),
                            ),
                        )
                        .children(self.field(Field::Span, "Height, U", cx)),
                )
                .child(segments(
                    "rack-face",
                    "Side of the rack",
                    &[(Side::Front, "Front"), (Side::Rear, "Rear")],
                    Some(slot.side),
                    cx,
                    move |side, _, cx| {
                        let id = face_id.clone();
                        let _ = this.update(cx, |this, cx| {
                            this.set_slot(&id, |s| s.side = side, cx);
                            this.reveal(&id, cx);
                        });
                    },
                ))
                .child(segments(
                    "rack-width",
                    "Width",
                    choices,
                    Some(chosen),
                    cx,
                    move |width, _, cx| {
                        let id = width_id.clone();
                        let _ = across.update(cx, |this, cx| this.set_slot(&id, |s| s.width = width, cx));
                    },
                ))
            })
    }

    /// Joins what stands outside the racks, where there is no port of it to press.
    fn plug_button(&self, id: &Id, cx: &mut Context<Self>) -> Button {
        let held = self.cable_from.as_ref().filter(|from| from.device_id != *id);
        let label = match held {
            Some(from) => {
                let (device, port) = self.port_name(from);
                format!("Connect it to {device} {port}")
            }
            None => "Connect it to a port".into(),
        };
        let tip = match held {
            Some(_) => "The cable in your hand goes to its first free port that fits",
            None => "A cable from its first free port. Then choose the port at the other end",
        };
        let id = id.clone();
        Button::new("rack-plug-outside")
            .debug_selector(|| "rack-plug-outside".into())
            .outline()
            .small()
            .icon(icon(Icon::Cable))
            .label(label)
            .tooltip(tip)
            .on_click(cx.listener(move |this, _, _, cx| this.plug_in_outside(&id, cx)))
    }

    fn feed_choice(
        &self,
        ids: Vec<Id>,
        chosen: Option<PowerFeed>,
        both: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // The place in the list stands in for the feed, which is not `Copy`.
        let options: &[(u8, &'static str)] = if both {
            &[(0, "Feed A"), (1, "Feed B"), (2, "A and B")]
        } else {
            &[(0, "Feed A"), (1, "Feed B")]
        };
        let chosen = chosen.map(|feed| match feed {
            PowerFeed::B => 1,
            PowerFeed::Both => 2,
            _ => 0,
        });
        let this = cx.entity().downgrade();
        segments("rack-feed", "Power feed", options, chosen, cx, move |choice, _, cx| {
            let feed = [PowerFeed::A, PowerFeed::B, PowerFeed::Both][usize::from(choice.min(2))].clone();
            let ids = ids.clone();
            let _ = this.update(cx, |this, cx| {
                this.edit("Set power feed", cx, |d| {
                    for id in &ids {
                        d.devices.update(id.as_str(), |d| {
                            nexmap_rack::parts::set_feeds(d, &feed);
                        });
                    }
                });
                audio::play(Sound::Toggle, cx);
            });
        })
    }

    fn render_power(&self, device: &Device, cx: &mut Context<Self>) -> Div {
        let source = device.device_type == DeviceType::Ups;
        let powered = needs_power_cord(device) || source;
        let mut out = section("Power", cx);
        if powered {
            let feed = match nexmap_rack::gear::feeds_of(device) {
                _ if nexmap_rack::parts::supplies_of(device).is_empty() => {
                    device.power_feed.clone().unwrap_or(PowerFeed::A)
                }
                [one] => PowerFeed::from(*one),
                _ => PowerFeed::Both,
            };
            // What somebody has chosen stands, also where a cord was drawn or pulled that says
            // otherwise. The supplies below tell where each cord is.
            let feed = device.power_feed.clone().unwrap_or(feed);
            // Nobody has said it yet, and what hangs on a battery is not to be guessed.
            let unsaid = nexmap_rack::gear::is_rack_ups(device) && device.power_feed.is_none();
            let now = (!unsaid).then_some(feed);
            if is_transfer_switch(device) {
                let power = self.work.as_ref().zip(device.rack_id.as_ref());
                let power =
                    power.and_then(|(work, rack)| work.analysis.rack(rack.as_str())).map(|r| &r.power);
                let on = power.and_then(|p| p.inputs.get(&device.id)).map_or([true; 2], |(_, on)| *on);
                let waits = power.map(|p| p.waits_on(&device.id)).unwrap_or_default();
                let words = nexmap_rack::power::inputs_words(on, &waits);
                // Both inputs have power, one, or none.
                let tone = [Tone::Bad, Tone::Warning, Tone::Neutral][on.iter().filter(|on| **on).count()];
                let words = crate::home::pieces::quiet(words, cx);
                out = out.child(match tone {
                    Tone::Neutral => words,
                    tone => words.text_color(tone.colour(cx)),
                });
            } else {
                out = out.child(self.feed_choice(vec![device.id.clone()], now, !source, cx));
            }
            if unsaid {
                out = out.child(crate::home::pieces::quiet(
                    "Choose the feed that it carries. Until then nothing counts as being on it.",
                    cx,
                ));
            }
        }
        if is_pdu(device) {
            out = out.child(
                self.pair(self.field(Field::Amps, "Rating, A", cx), self.field(Field::Volts, "Volts", cx)),
            );
            out = out.child(self.phase_choice(device, cx));
        } else {
            out =
                out.child(self.pair(
                    self.field(Field::Watts, "Draw, W", cx),
                    self.field(Field::Output, "Output, W", cx),
                ));
        }
        let Some(work) = &self.work else { return out };
        let Some(report) = device.rack_id.as_ref().and_then(|r| work.analysis.rack(r.as_str())) else {
            return out;
        };
        out = out.children(super::parts::supply_facts(device, Some(&report.power), cx));
        let named = !nexmap_rack::parts::supplies_of(device).is_empty();
        for cord in report.power.cords_of(&device.id).filter(|_| !named) {
            let plug = match &cord.plug {
                Some(plug) => {
                    let strip = self.floor.device(&plug.strip).map_or("", |d| d.name.as_str());
                    format!("{strip} {}", plug.outlet)
                }
                None if report.power.strips.is_empty() => "No strip in this rack".into(),
                None if report.power.has_strip(cord.feed) => "No free outlet".into(),
                None => format!("No strip on feed {}", cord.feed),
            };
            out = out.child(fact(format!("Cord on {}", report.power.feed_label(cord)), plug, cx));
        }
        if let Some(strip) = report.power.strips_and_switches().find(|s| s.strip == device.id) {
            // A UPS carries its feed together with the others there, and that is said below.
            if !strip.is_ups {
                out = out.child(fact("Load now", strip.load.describe(strip.load.normal), cx)).child(fact(
                    if is_transfer_switch(device) { "If a feed fails" } else { "If the other feed fails" },
                    strip.load.describe(strip.load.failover),
                    cx,
                ));
            }
            out = out.child(fact("Outlets", format!("{} of {} used", strip.outlets_used, strip.outlets), cx));
        }
        let mut answered = false;
        for failure in &work.analysis.failures {
            if let Some(fate) = report.power.fate(&device.id, failure) {
                answered = true;
                let tone = match fate.loses_power {
                    true => Tone::Bad,
                    false if failure.unknown.contains(&device.id) => Tone::Neutral,
                    false => Tone::Good,
                };
                out = out.child(
                    div()
                        .flex()
                        .gap_2()
                        .text_xs()
                        .child(div().mt(px(5.)).size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                        .child(
                            div().min_w_0().child(format!("If feed {} fails: {}", failure.failed, fate.text)),
                        ),
                );
            }
        }
        if let Some(words) = report.power.not_in_use_words().filter(|_| answered) {
            let muted = cx.theme().muted_foreground;
            let words = div().text_xs().text_color(muted).child(words);
            out = out.child(words.debug_selector(|| "rack-not-in-use".into()));
        }
        out
    }

    /// Whether gear belongs on the network diagram, only in the rack, or in both.
    fn belongs_menu(&self, devices: &[Device], cx: &mut Context<Self>) -> Div {
        let ids: Vec<Id> = devices.iter().map(|d| d.id.clone()).collect();
        let same = |of: fn(&Device) -> Option<Belongs>| {
            let first = devices.first().map(of)?;
            devices.iter().all(|d| of(d) == first).then_some(first)
        };
        let now = same(Belongs::chosen);
        let auto = match same(|d| Some(Belongs::usual(d))).flatten() {
            Some(b) => format!("Automatic ({})", crate::editor::worked_out(b)),
            None => "Automatic".to_owned(),
        };
        let label = match now {
            Some(Some(b)) => b.label().to_owned(),
            Some(None) => auto.clone(),
            None => "They differ".to_owned(),
        };
        let this = cx.entity().downgrade();
        div().flex().flex_col().gap_1().child(eyebrow("Belongs", cx)).child(
            Button::new("rack-belongs")
                .debug_selector(|| "rack-belongs".into())
                .outline()
                .small()
                .w_full()
                .accessibility_label(format!("Belongs: {label}"))
                .label(label)
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    let picks = [None].into_iter().chain(Belongs::ALL.map(Some));
                    picks.fold(menu, |menu, pick| {
                        let (this, ids) = (this.clone(), ids.clone());
                        let name = pick.map_or(auto.clone(), |b| b.label().to_owned());
                        menu.item(PopupMenuItem::new(name).checked(now == Some(pick)).on_click(
                            move |_, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.edit("Belongs", cx, |d| {
                                        for id in &ids {
                                            d.devices.update(id.as_str(), |d| {
                                                d.topology_role = pick.map(Belongs::role);
                                            });
                                        }
                                    });
                                });
                            },
                        ))
                    })
                }),
        )
    }

    /// Puts gear on the network diagram, as the device it is.
    fn put_on_diagram(&mut self, ids: &[Id], cx: &mut Context<Self>) {
        let chosen: HashSet<Id> = ids.iter().cloned().collect();
        let plan = nexmap_rack::onto_diagram::plan_these(self.document(), &chosen);
        let mut came = (0, 0);
        if self.edit("Put on the diagram", cx, |d| came = plan.apply(d)) {
            self.say_done(nexmap_rack::onto_diagram::DiagramPlan::summary(came), cx);
        }
    }

    fn status_menu(&self, ids: Vec<Id>, status: Option<Lifecycle>, cx: &mut Context<Self>) -> Div {
        const NAMES: [(Option<Lifecycle>, &str); 5] = [
            (None, "Not set, counts as in use"),
            (Some(Lifecycle::Planned), "Planned"),
            (Some(Lifecycle::Active), "Active"),
            (Some(Lifecycle::Maintenance), "Maintenance"),
            (Some(Lifecycle::Decommissioned), "Decommissioned"),
        ];
        let now = NAMES.iter().find(|(s, _)| *s == status).map_or("Something else", |(_, n)| n);
        let label = if ids.len() > 1 { "Set status" } else { now };
        let this = cx.entity().downgrade();
        div().flex().flex_col().gap_1().child(eyebrow("Status", cx)).child(
            Button::new("rack-status")
                .outline()
                .small()
                .w_full()
                .label(label)
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    NAMES.iter().fold(menu, |menu, (status, name)| {
                        let (this, ids) = (this.clone(), ids.clone());
                        menu.item(PopupMenuItem::new(*name).on_click(move |_, _, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.edit("Set status", cx, |d| {
                                    for id in &ids {
                                        d.devices.update(id.as_str(), |d| d.status.clone_from(status));
                                    }
                                });
                            });
                        }))
                    })
                }),
        )
    }

    fn render_ports(&self, device: &Device, cx: &mut Context<Self>) -> Div {
        let (used, all) = device.count_ports(|p| {
            self.floor.cabled.contains(&PortRef { device_id: device.id.clone(), iface_id: p.id.clone() })
        });
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let title = if device.interfaces.is_empty() {
            "Ports".to_owned()
        } else {
            format!("Ports · {used} of {all} in use")
        };
        let panel = passes_through(&device.device_type) && !device.interfaces.is_empty();
        let open = if panel { unwired(device) } else { 0 };
        let device_id = device.id.clone();
        section(title, cx)
            .child(crate::tour::marked(
                "rack-edit-ports",
                Button::new("rack-edit-ports")
                    .outline()
                    .small()
                    .icon(icon(Icon::Port))
                    .label("Ports and parts")
                    .tooltip("Its front and back, with supplies, cards and ports to add, move and change")
                    .on_click(cx.listener({
                        let id = device.id.clone();
                        move |this, _, _, cx| {
                            this.keep_fields(cx);
                            cx.emit(RackEvent::EditPorts(id.clone()));
                        }
                    })),
            ))
            .when(device.interfaces.is_empty(), |el| {
                el.child(div().text_sm().text_color(muted).child("None"))
            })
            .when(panel, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().text_xs().text_color(muted).child(match open {
                            0 => "Every port is wired front to back.".to_owned(),
                            1 => "1 port is not wired front to back, so a run stops there.".into(),
                            n => format!("{n} ports are not wired front to back, so a run stops there."),
                        }))
                        .when(open > 0, |el| {
                            el.child(
                                Button::new("rack-wire-panel")
                                    .outline()
                                    .xsmall()
                                    .label(wire_words(open))
                                    .tooltip(
                                        "Each free front port to a rear one. Missing rear ports are made",
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.wire_faces(&device_id, cx);
                                    })),
                            )
                        }),
                )
            })
            .child(div().flex().flex_col().mx(px(-8.)).children(device.interfaces.iter().take(LONGEST).map(
                |port| {
                    let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
                    let cable = self.cable_on(&at);
                    let far = cable.map(|c| {
                        let far = if c.a_end == at { &c.b_end } else { &c.a_end };
                        let (device, port) = self.port_name(far);
                        format!("{device} {port}")
                    });
                    let colour = cable.map(|c| hex(&c.color).unwrap_or(muted));
                    let picked = self.cable_from.as_ref() == Some(&at);
                    let holding = self.cable_from.as_ref().filter(|from| **from != at);
                    let misfit = holding.is_some_and(|from| check_ports(self.document(), from, &at).is_err());
                    let words = match &far {
                        _ if misfit => format!("{}, does not fit the cable in your hand", port.name),
                        Some(far) => format!("{}, connected to {far}", port.name),
                        None => format!("{}, free. Press to connect it.", port.name),
                    };
                    row(key("rack-port", element_name(&port.id)), words, picked, cx)
                        .py(px(1.))
                        .child(
                            div()
                                .size(px(8.))
                                .flex_none()
                                .rounded(px(1.5))
                                .border_1()
                                .border_color(colour.unwrap_or(theme.input))
                                .when_some(colour, |el, c| el.bg(c)),
                        )
                        .child(
                            div()
                                .w(px(82.))
                                .flex_none()
                                .truncate()
                                .font_family(MONO)
                                .text_xs()
                                .child(port.name.clone()),
                        )
                        .child(div().flex_1().min_w_0().truncate().text_xs().text_color(muted).child(
                            match far {
                                _ if misfit => "Does not fit".into(),
                                far => far.unwrap_or_else(|| "Free".into()),
                            },
                        ))
                        .when(misfit, |el| el.opacity(0.5))
                        .when(panel, |el| el.child(self.wire_menu(device, port, cx)))
                        .on_click(cx.listener(move |this, _, _, cx| this.pick_port(at.clone(), cx)))
                },
            )))
    }

    /// What a panel port is wired to on the other face, and a way to change it.
    fn wire_menu(&self, device: &Device, port: &Interface, cx: &Context<Self>) -> AnyElement {
        let own = Side::of(port.side.as_ref());
        let now = wired_through(device, port);
        let label = now.map_or_else(|| "Not wired".into(), |p| format!("↔ {}", p.name));
        // Ports on the other face with nothing behind them, and the one there now.
        let others: Vec<(Id, String)> = device
            .interfaces
            .iter()
            .filter(|p| Side::of(p.side.as_ref()) != own && wired_through(device, p).is_none())
            .chain(now)
            .take(LONGEST)
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
        let this = cx.entity().downgrade();
        Button::new(key("rack-wire", element_name(&port.id)))
            .ghost()
            .xsmall()
            .label(label.clone())
            .accessibility_label(format!("{} {label}. Change what it is wired to", port.name))
            .tooltip("What this port is wired to on the other face")
            .dropdown_menu(move |menu, _, _| {
                let choose = |to: Option<Id>, name: String| {
                    let (this, at) = (this.clone(), at.clone());
                    PopupMenuItem::new(name).on_click(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| this.wire_port(&at, to.clone(), cx));
                    })
                };
                let menu = menu.scrollable(true).max_h(px(280.)).item(choose(None, "Not wired".into()));
                others.iter().fold(menu, |menu, (id, name)| menu.item(choose(Some(id.clone()), name.clone())))
            })
            .into_any_element()
    }

    fn render_several(&mut self, ids: &[Id], cx: &mut Context<Self>) -> Div {
        let devices: Vec<Device> = ids.iter().filter_map(|id| self.floor.device(id)).cloned().collect();
        let watts = devices.iter().filter_map(|d| d.watts).filter(|w| w.is_finite()).sum::<f64>() + 0.;
        let weight = devices.iter().filter_map(|d| d.weight_kg).filter(|w| w.is_finite()).sum::<f64>() + 0.;
        let units = units_taken(&devices);
        let first = devices.first().and_then(|d| d.power_feed.clone()).unwrap_or(PowerFeed::A);
        let feed =
            devices.iter().all(|d| d.power_feed.clone().unwrap_or(PowerFeed::A) == first).then_some(first);
        div()
            .flex()
            .flex_col()
            .child(self.title(Icon::Select, format!("{} devices", ids.len()), "Edited together".into(), cx))
            .child(
                section("Together", cx)
                    .child(fact("Space", format!("{units}U"), cx))
                    .child(fact("Power", power_words(watts, devices.len(), None), cx))
                    .child(fact(
                        "Weight",
                        if weight > 0. { nexmap_rack::power::kilos(weight) } else { "not known".into() },
                        cx,
                    )),
            )
            .child(section("Power feed", cx).child(self.feed_choice(ids.to_vec(), feed, true, cx)))
            .child(
                section("Asset", cx)
                    .child(self.status_menu(ids.to_vec(), None, cx))
                    .child(self.belongs_menu(&devices, cx))
                    .children(self.field(Field::Owner, "Owner", cx))
                    .children(self.field(Field::FirstTag, "Asset tags, counting from", cx)),
            )
            .child(section(listed("Selected", devices.len()), cx).child(
                div().flex().flex_col().mx(px(-8.)).children(devices.into_iter().take(LONGEST).map(|d| {
                    let id = d.id.clone();
                    row(key("rack-several", element_name(&d.id)), d.name.clone(), false, cx)
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(d.name.clone()))
                        .child(
                            div()
                                .font_family(MONO)
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(if d.ru.is_some() { Slot::of(&d).units() } else { "–".into() }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.reveal(&id, cx)))
                })),
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .child(
                        Button::new("rack-duplicate-several")
                            .outline()
                            .small()
                            .label("Duplicate")
                            .on_click(cx.listener(|this, _, _, cx| this.duplicate(cx))),
                    )
                    .child(
                        Button::new("rack-unmount-several")
                            .outline()
                            .small()
                            .label("Unmount")
                            .on_click(cx.listener(|this, _, _, cx| this.unmount_selection(cx))),
                    )
                    .child(
                        Button::new("rack-delete-several")
                            .outline()
                            .small()
                            .label("Delete")
                            .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                    ),
            )
    }

    /// Whether a cable is there, for the list of what to buy. Most are as their two ends are.
    fn cable_status(&self, id: &Id, status: Option<&Lifecycle>, cx: &mut Context<Self>) -> Div {
        let now = match status {
            None => 0u8,
            Some(Lifecycle::Planned) => 2,
            Some(_) => 1,
        };
        let (this, id) = (cx.entity().downgrade(), id.clone());
        div().flex().flex_col().gap_1p5().child(eyebrow("There already", cx)).child(
            segments(
                "rack-cable-status",
                "There already",
                &[(0, "As its ends are"), (1, "Yes"), (2, "No")],
                Some(now),
                cx,
                move |choice, _, cx| {
                    let status = [None, Some(Lifecycle::Active), Some(Lifecycle::Planned)]
                        [usize::from(choice)]
                    .clone();
                    let _ = this.update(cx, |this, cx| {
                        this.edit("Say whether a cable is there", cx, |d| {
                            d.rack_cables.update(id.as_str(), |c| c.status = status);
                        });
                    });
                },
            )
            .debug_selector(|| "rack-cable-status".into()),
        )
    }

    fn render_cable(&mut self, id: &Id, cx: &mut Context<Self>) -> Div {
        let Some(cable) = self.document().rack_cables.get(id.as_str()).cloned() else { return div() };
        let ends = [&cable.a_end, &cable.b_end].map(|end| (end.clone(), self.port_name(end)));
        let name = cable.label.clone().filter(|l| !l.trim().is_empty()).unwrap_or_else(|| "Cable".into());
        let route = self
            .work
            .as_ref()
            .and_then(|w| w.analysis.lanes.routes.get(id))
            .map(|via| {
                let names: Vec<&str> =
                    via.iter().filter_map(|m| self.floor.device(m)).map(|d| d.name.as_str()).collect();
                names.join(", then ")
            })
            .filter(|r| !r.is_empty());
        let length_label = match self.unit {
            LengthUnit::Metres => "Length, m",
            LengthUnit::Feet => "Length, ft",
        };
        let told =
            nexmap_rack::schedules::port_notes([&cable.a_end, &cable.b_end].map(|end| {
                self.floor.device(&end.device_id).and_then(|d| d.interface(end.iface_id.as_str()))
            }));
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let between = areas::is_between(&Fleet::new(self.document()), &cable);
        let unknown = if between { "Length not known" } else { "No length yet" };
        let length = cable.length_ft.map_or(unknown.into(), |feet| self.unit.text(feet));
        div()
            .flex()
            .flex_col()
            .child(self.title(Icon::Cable, name, length, cx))
            .child(section("Ends", cx).child(div().flex().flex_col().mx(px(-8.)).children(
                ends.into_iter().enumerate().map(|(i, (at, (name, port)))| {
                    let (device, words) = (at.device_id.clone(), format!("Move the end at {name} {port}"));
                    row(("rack-end", i), format!("{name} {port}"), false, cx)
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                        .child(div().font_family(MONO).text_xs().text_color(muted).child(port))
                        .child(
                            Button::new(("rack-end-move", i))
                                .outline()
                                .xsmall()
                                .label("Move")
                                .accessibility_label(words)
                                .tooltip("Then choose the port it goes to. You can also drag it there")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.take_plug(&at, cx);
                                })),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.reveal(&device, cx)))
                }),
            )))
            .children(self.render_cable_vlan(id, cx))
            .children(self.render_cable_kind(id, cx))
            .child(
                section("Cable", cx)
                    .child(self.pair(
                        self.field(Field::Label, "Label", cx),
                        self.field(Field::Length, length_label, cx),
                    ))
                    .children(self.field(Field::Notes, "Note", cx))
                    .child(div().flex().flex_col().gap_1p5().child(eyebrow("Colour", cx)).child({
                        let id = id.clone();
                        let choose = move |this: &mut Self, value: &'static str, cx: &mut Context<Self>| {
                            this.cable_colour = value.into();
                            this.edit("Colour cable", cx, |d| {
                                d.rack_cables.update(id.as_str(), |c| c.color = value.into());
                            });
                        };
                        self.colours(&cable.color, choose, cx)
                    }))
                    .child(self.cable_status(id, cable.status.as_ref(), cx))
                    .children((!told.is_empty()).then(|| fact("Note of the port", told, cx)))
                    .children(route.map(|route| fact("Runs through", route, cx)))
                    .when(between, |el| {
                        el.child(div().text_xs().text_color(muted).child(if cable.length_ft.is_some() {
                            "It runs between rooms, so its length is the one you typed."
                        } else {
                            "It runs between rooms, so NexMap cannot work out its length. Measure the way it takes, and type it above."
                        }))
                    }),
            )
            .child(
                div().px_4().py_3().child(
                    Button::new("rack-delete-cable")
                        .outline()
                        .small()
                        .icon(icon(Icon::Disconnect))
                        .label("Delete cable")
                        .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Device, LengthUnit, count_up, figure, length, units_taken};

    #[test]
    fn what_hangs_on_a_wall_takes_no_units() {
        let unit = |key: &str| nexmap_rack::catalogue::gear(key).unwrap().device("x", "l".into());
        let in_rack = |key: &str| Device { rack_id: Some("r".into()), ru: Some(1), ..unit(key) };
        assert_eq!(units_taken(&[unit("sw-24"), unit("server-2u")]), 0);
        assert_eq!(units_taken(&[in_rack("sw-24"), in_rack("server-2u"), unit("sw-24")]), 3);
    }

    #[test]
    fn tags_count_up_and_keep_their_width() {
        assert_eq!(count_up("A-0099", 1), "A-0100");
        assert_eq!(count_up("RACK", 0), "RACK");
        assert_eq!(count_up("RACK", 2), "RACK-3");
        assert_eq!(count_up("é9", 1), "é10");
        // Longer than any number we can hold.
        assert!(count_up(&"9".repeat(40), 3).starts_with("999"));
    }

    #[test]
    fn a_length_is_read_in_its_unit_and_kept_in_feet() {
        use LengthUnit::{Feet, Metres};
        assert_eq!(length("7", Feet), Ok(Some(7.)));
        assert_eq!(length("3", Metres), Ok(Some(3. / 0.3048)));
        assert_eq!(length("7,5", Metres), length("7.5 m", Feet));
        assert_eq!(length("10ft", Metres), Ok(Some(10.)));
        assert_eq!(length(" ", Metres), Ok(None));
        assert_eq!(length("1,200", Feet), Ok(Some(1200.)));
        for bad in ["m", "3 yards", "-2", "long"] {
            assert!(bad == "m" || length(bad, Metres).is_err(), "{bad}");
        }
    }

    #[test]
    fn figures_are_read_or_refused_in_words() {
        assert_eq!(figure(" 1,200 "), Ok(Some(1200.)));
        assert_eq!(figure(""), Ok(None));
        for bad in ["-1", "ten", "inf", "NaN", "1e300"] {
            assert!(figure(bad).is_err(), "{bad}");
        }
    }
}
