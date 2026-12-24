//! Details of whatever is chosen: a rack, a device, several devices or a cable.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Device, DeviceType, Id, Lifecycle, PortRef, PowerFeed, Rack};
use nexmap_rack::{
    Side, Width,
    catalogue::RACK_KINDS,
    gear::{is_pdu, is_rack_ups, needs_power_cord},
    placement::{Fixing, Slot, place, resize_rack},
    power::kilowatts,
};

use super::{
    bits::{fact, key, meter, row, section, segments, tool},
    library::element_name,
    palette::hex,
    view::{RackDesigner, RackEvent},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::MONO,
    ui::{Tone, eyebrow},
};

/// The colours on offer for a cable.
const CABLE_COLOURS: [(&str, &str); 9] = [
    ("#2563eb", "Blue"),
    ("#0284c7", "Sky"),
    ("#059669", "Green"),
    ("#eab308", "Yellow"),
    ("#ea580c", "Orange"),
    ("#dc2626", "Red"),
    ("#9333ea", "Purple"),
    ("#737373", "Grey"),
    ("#e5e5e5", "White"),
];
/// The most ports or devices listed at once.
const LONGEST: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Target {
    #[default]
    Nothing,
    Rack(Id),
    Device(Id),
    Several(Vec<Id>),
    Cable(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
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
}

struct Entry {
    field: Field,
    input: Entity<InputState>,
    /// What the document said when the field was last filled in.
    known: String,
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

fn words(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(500).collect())
}

/// Counts a tag up: "A-0099" gives "A-0100". A tag without a number gets one.
fn count_up(first: &str, by: usize) -> String {
    let digits = first.chars().rev().take_while(char::is_ascii_digit).count().min(15);
    let (head, tail) = first.split_at(first.len() - digits);
    match tail.parse::<u64>() {
        Ok(start) => format!("{head}{:0width$}", start + by as u64, width = digits),
        Err(_) if by == 0 => first.to_owned(),
        Err(_) => format!("{first}-{}", by + 1),
    }
}

impl RackDesigner {
    fn target(&self, cx: &App) -> Target {
        if let Some(cable) = &self.cable {
            return Target::Cable(cable.clone());
        }
        let chosen = self.chosen(cx);
        match chosen.as_slice() {
            [] => self.rack.clone().map_or(Target::Nothing, Target::Rack),
            [one] => Target::Device(one.id.clone()),
            many => Target::Several(many.iter().map(|d| d.id.clone()).collect()),
        }
    }

    fn fields_of(&self, target: &Target) -> Vec<Field> {
        use Field::*;
        match target {
            Target::Nothing => vec![],
            Target::Rack(_) => vec![Name, Height, MaxWatts, MaxWeight, Depth, Notes],
            Target::Cable(_) => vec![Label, Length],
            Target::Several(_) => vec![Owner, FirstTag],
            Target::Device(id) => {
                let mut fields = vec![Name, Vendor, Model, Watts, Weight, Depth, Span];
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
                    Field::Notes => text(&rack.notes),
                    _ => String::new(),
                }
            }
            Target::Cable(id) => {
                let Some(cable) = self.document().rack_cables.get(id.as_str()) else { return String::new() };
                match field {
                    Field::Label => text(&cable.label),
                    Field::Length => number(cable.length_ft),
                    _ => String::new(),
                }
            }
            Target::Device(id) => {
                let Some(d) = self.floor.device(id) else { return String::new() };
                match field {
                    Field::Name => d.name.clone(),
                    Field::Vendor => text(&d.vendor),
                    Field::Model => text(&d.model),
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
        let target = self.target(cx);
        let wanted = self.fields_of(&target);
        let same = self.fields.target == target
            && self.fields.entries.iter().map(|e| e.field).eq(wanted.iter().copied());
        if !same {
            let entries = wanted
                .into_iter()
                .map(|field| {
                    let known = self.stored(&target, field);
                    let hint = match field {
                        Field::Warranty => "2027-01-31",
                        Field::FirstTag => "A-0100",
                        Field::Owner if matches!(target, Target::Several(_)) => "Same for all",
                        _ => "",
                    };
                    let value = known.clone();
                    let input =
                        cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value));
                    let events = cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
                        if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                            this.keep_fields(cx);
                        }
                    });
                    Entry { field, input, known, _events: events }
                })
                .collect();
            self.fields = Fields { target, entries };
            return;
        }
        for i in 0..self.fields.entries.len() {
            let now = self.stored(&self.fields.target, self.fields.entries[i].field);
            let entry = &mut self.fields.entries[i];
            if entry.known != now {
                entry.known = now.clone();
                entry.input.update(cx, |input, cx| input.set_value(now, window, cx));
            }
        }
    }

    /// Types into the name field on show, as a person would. Used by tests.
    pub fn type_name(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.fields.entries.iter().find(|e| e.field == Field::Name) {
            let text = text.to_owned();
            entry.input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    /// Stores what has been typed since the fields were filled in.
    pub(super) fn keep_fields(&mut self, cx: &mut Context<Self>) {
        let target = self.fields.target.clone();
        let typed: Vec<(usize, Field, String)> = self
            .fields
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (i, e.field, e.input.read(cx).value().to_string()))
            .filter(|(i, _, value)| *value != self.fields.entries[*i].known)
            .collect();
        for (i, field, value) in typed {
            self.fields.entries[i].known = value.clone();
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
            Target::Nothing => {}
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
                let mut got = None;
                self.edit("Edit rack", cx, |d| {
                    if field == Field::Height {
                        got = number.and_then(|n| resize_rack(d, id.as_str(), n as i32));
                        return;
                    }
                    d.racks.update(id.as_str(), |r: &mut Rack| match field {
                        Field::Name => r.name = value.trim().to_owned(),
                        Field::Notes => r.notes = words(&value),
                        Field::MaxWatts => r.max_watts = number,
                        Field::MaxWeight => r.max_weight_kg = number,
                        Field::Depth => r.depth_mm = number,
                        _ => {}
                    });
                });
                if field == Field::Height {
                    let asked = number.map(|n| n as i32);
                    match got {
                        Some(got) if asked != Some(got) => {
                            return Err(format!("The rack is {got}U, which is as low as its gear allows."));
                        }
                        None => return Err("A rack needs a height in units.".into()),
                        _ => {}
                    }
                }
            }
            Target::Cable(id) => {
                let number = if field == Field::Length { figure(value)? } else { None };
                self.edit("Edit cable", cx, |d| {
                    d.rack_cables.update(id.as_str(), |c| match field {
                        Field::Label => c.label = words(value),
                        _ => c.length_ft = number,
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
                if field == Field::Span {
                    let span = number.map_or(0, |n| n as i32);
                    if span < 1 {
                        return Err("Height is at least 1U.".into());
                    }
                    return self.replace(id, |slot| slot.span = span, cx);
                }
                self.edit("Edit device", cx, |d| {
                    d.devices.update(id.as_str(), |d: &mut Device| match field {
                        Field::Name => d.name = value.trim().to_owned(),
                        Field::Vendor => d.vendor = words(value),
                        Field::Model => d.model = words(value),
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
                        Field::Notes => d.notes = words(value),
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

    fn field(&self, field: Field, label: &'static str, cx: &App) -> Option<Div> {
        let entry = self.fields.entries.iter().find(|e| e.field == field)?;
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(eyebrow(label, cx))
                .child(Input::new(&entry.input).small().aria_label(label)),
        )
    }

    fn pair(&self, a: Option<Div>, b: Option<Div>) -> Div {
        div().flex().gap_2().children(a).children(b)
    }

    pub(super) fn render_details(&mut self, cx: &mut Context<Self>) -> Div {
        match self.fields.target.clone() {
            Target::Nothing => div(),
            Target::Rack(id) => self.render_rack(&id, cx),
            Target::Device(id) => self.render_device(&id, cx),
            Target::Several(ids) => self.render_several(&ids, cx),
            Target::Cable(id) => self.render_cable(&id, cx),
        }
    }

    fn title(&self, glyph: Icon, name: String, about: String, cx: &App) -> Div {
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
        let gear: Vec<(Id, String, String, bool)> = self
            .floor
            .top_down(index)
            .into_iter()
            .map(|d| (d.id.clone(), d.name.clone(), Slot::of(d).units(), Slot::of(d).side == Side::Rear))
            .collect();
        let this = cx.entity().downgrade();
        let muted = cx.theme().muted_foreground;

        let mut out = self.title(
            Icon::Rack,
            rack.name.clone(),
            kind.map_or_else(|| format!("{}U", rack.ru_height), |k| k.label.to_owned()),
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
            let of = |used: String, most: Option<String>| match most {
                Some(most) => format!("{used} / {most}"),
                None => used,
            };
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
                        of(kilowatts(budget.watts), budget.max_watts.map(kilowatts)),
                        watts,
                        tone(budget.over_watts(), watts),
                        cx,
                    ))
                    .child(meter(
                        "Weight",
                        of(
                            format!("{:.0} kg", budget.weight_kg),
                            budget.max_weight_kg.map(|w| format!("{w:.0} kg")),
                        ),
                        weight,
                        tone(budget.over_weight(), weight),
                        cx,
                    )),
            );
            page = page.child(self.render_health(&report.health, cx));
        }
        page.child(
            section("Rack", cx)
                .children(self.field(Field::Name, "Name", cx))
                .child(
                    div().flex().flex_col().gap_1().child(eyebrow("Kind", cx)).child(
                        Button::new("rack-kind")
                            .outline()
                            .small()
                            .w_full()
                            .label(kind.map_or("Choose a kind", |k| k.label))
                            .dropdown_caret(true)
                            .dropdown_menu(move |menu, _, _| {
                                RACK_KINDS.iter().fold(menu, |menu, kind| {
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
                    self.field(Field::Depth, "Depth, mm", cx),
                ))
                .child(self.pair(
                    self.field(Field::MaxWatts, "Power cap, W", cx),
                    self.field(Field::MaxWeight, "Weight cap, kg", cx),
                ))
                .children(self.field(Field::Notes, "Notes", cx)),
        )
        .child(
            section(format!("Gear · {}", gear.len()), cx)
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
                        row(key("rack-gear-row", element_name(&id)), format!("{name}, {units}"), false, cx)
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
                .gap_2()
                .px_4()
                .py_3()
                .child(
                    Button::new("rack-export-one")
                        .outline()
                        .small()
                        .icon(icon(Icon::Export))
                        .label("Export rack")
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.emit(RackEvent::Export { rack: this.rack.clone() });
                        })),
                )
                .child(
                    Button::new("rack-delete")
                        .outline()
                        .small()
                        .icon(icon(Icon::Trash))
                        .label("Delete rack")
                        .on_click(cx.listener(|this, _, _, cx| this.delete_rack(cx))),
                ),
        )
    }

    fn set_kind(&mut self, kind: &'static nexmap_rack::catalogue::RackKind, cx: &mut Context<Self>) {
        let Some(id) = self.rack.clone() else { return };
        let mut got = None;
        self.edit("Change rack kind", cx, |d| {
            got = resize_rack(d, id.as_str(), kind.height);
            d.racks.update(id.as_str(), |rack| {
                let height = rack.ru_height;
                kind.apply(rack);
                rack.ru_height = height;
            });
        });
        if let Some(got) = got.filter(|got| *got != kind.height) {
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
        page =
            page.child(section("Device", cx).children(self.field(Field::Name, "Name", cx)).child(
                self.pair(self.field(Field::Vendor, "Make", cx), self.field(Field::Model, "Model", cx)),
            ));
        page = page.child(self.render_placement(id, &slot, mounted, cx));
        page = page.child(self.render_power(&device, cx));
        page = page.child(section("Hardware", cx).child(
            self.pair(self.field(Field::Weight, "Weight, kg", cx), self.field(Field::Depth, "Depth, mm", cx)),
        ));
        page = page.child(
            section("Asset", cx)
                .child(self.status_menu(vec![id.clone()], device.status.clone(), cx))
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
                .child(
                    Button::new("rack-delete-device")
                        .outline()
                        .small()
                        .label("Delete")
                        .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                ),
        )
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
                el.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Waiting under Unplaced gear. Press it there, then a lit slot."),
                )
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
                        d.devices.update(id.as_str(), |d| d.power_feed = Some(feed.clone()));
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
            let feed = device.power_feed.clone().unwrap_or(PowerFeed::A);
            out = out.child(self.feed_choice(vec![device.id.clone()], Some(feed), !source, cx));
        }
        if is_pdu(device) {
            out = out.child(
                self.pair(self.field(Field::Amps, "Rating, A", cx), self.field(Field::Volts, "Volts", cx)),
            );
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
        for cord in report.power.cords_of(&device.id) {
            let plug = match &cord.plug {
                Some(plug) => {
                    let strip = self.floor.device(&plug.strip).map_or("", |d| d.name.as_str());
                    format!("{strip} {}", plug.outlet)
                }
                None if report.power.strips.is_empty() => "No strip in this rack".into(),
                None => "No free outlet".into(),
            };
            out = out.child(fact(format!("Cord on {}", cord.feed), plug, cx));
        }
        if let Some(strip) = report.power.strips.iter().find(|s| s.strip == device.id) {
            out = out
                .child(fact("Load now", strip.load.describe(strip.load.normal), cx))
                .child(fact("If the other feed fails", strip.load.describe(strip.load.failover), cx))
                .child(fact("Outlets", format!("{} of {} used", strip.outlets_used, strip.outlets), cx));
        }
        for failure in &work.analysis.failures {
            if let Some(fate) = report.power.fate(&device.id, failure) {
                let tone = if fate.loses_power { Tone::Bad } else { Tone::Good };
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
        out
    }

    fn status_menu(&self, ids: Vec<Id>, status: Option<Lifecycle>, cx: &mut Context<Self>) -> Div {
        const NAMES: [(Lifecycle, &str); 4] = [
            (Lifecycle::Planned, "Planned"),
            (Lifecycle::Active, "Active"),
            (Lifecycle::Maintenance, "Maintenance"),
            (Lifecycle::Decommissioned, "Decommissioned"),
        ];
        let now = NAMES.iter().find(|(s, _)| Some(s) == status.as_ref()).map_or("Active", |(_, n)| n);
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
                                        d.devices.update(id.as_str(), |d| d.status = Some(status.clone()));
                                    }
                                });
                            });
                        }))
                    })
                }),
        )
    }

    fn render_ports(&self, device: &Device, cx: &mut Context<Self>) -> Div {
        let used = device
            .interfaces
            .iter()
            .filter(|p| {
                self.floor.cabled.contains(&PortRef { device_id: device.id.clone(), iface_id: p.id.clone() })
            })
            .count();
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let title = if device.interfaces.is_empty() {
            "Ports".to_owned()
        } else {
            format!("Ports · {used} of {} in use", device.interfaces.len())
        };
        section(title, cx)
            .when(device.interfaces.is_empty(), |el| {
                el.child(div().text_sm().text_color(muted).child("None"))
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
                    let words = match &far {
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
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(muted)
                                .child(far.unwrap_or_else(|| "Free".into())),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.pick_port(at.clone(), cx)))
                },
            )))
    }

    fn render_several(&mut self, ids: &[Id], cx: &mut Context<Self>) -> Div {
        let devices: Vec<Device> = ids.iter().filter_map(|id| self.floor.device(id)).cloned().collect();
        let watts: f64 = devices.iter().filter_map(|d| d.watts).filter(|w| w.is_finite()).sum();
        let weight: f64 = devices.iter().filter_map(|d| d.weight_kg).filter(|w| w.is_finite()).sum();
        let units: i64 = devices
            .iter()
            .map(Slot::of)
            .filter(|s| s.fixing == Fixing::Rack)
            .map(|s| i64::from(s.span))
            .sum();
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
                    .child(fact("Power", kilowatts(watts), cx))
                    .child(fact("Weight", format!("{weight:.1} kg"), cx)),
            )
            .child(section("Power feed", cx).child(self.feed_choice(ids.to_vec(), feed, true, cx)))
            .child(
                section("Asset", cx)
                    .child(self.status_menu(ids.to_vec(), None, cx))
                    .children(self.field(Field::Owner, "Owner", cx))
                    .children(self.field(Field::FirstTag, "Asset tags, counting from", cx)),
            )
            .child(section("Selected", cx).child(div().flex().flex_col().mx(px(-8.)).children(
                devices.into_iter().take(LONGEST).map(|d| {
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
                }),
            )))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .px_4()
                    .py_3()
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

    fn render_cable(&mut self, id: &Id, cx: &mut Context<Self>) -> Div {
        let Some(cable) = self.document().rack_cables.get(id.as_str()).cloned() else { return div() };
        let ends = [&cable.a_end, &cable.b_end].map(|end| (end.device_id.clone(), self.port_name(end)));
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
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let edge = theme.border;
        let spark = crate::theme::Signal::of(cx).spark;
        let length = cable.length_ft.map_or("No length yet".into(), |l| format!("{l} ft"));
        div()
            .flex()
            .flex_col()
            .child(self.title(Icon::Cable, name, length, cx))
            .child(section("Ends", cx).child(div().flex().flex_col().mx(px(-8.)).children(
                ends.into_iter().enumerate().map(|(i, (device, (name, port)))| {
                    row(("rack-end", i), format!("{name} {port}"), false, cx)
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                        .child(div().font_family(MONO).text_xs().text_color(muted).child(port))
                        .on_click(cx.listener(move |this, _, _, cx| this.reveal(&device, cx)))
                }),
            )))
            .child(
                section("Cable", cx)
                    .child(self.pair(
                        self.field(Field::Label, "Label", cx),
                        self.field(Field::Length, "Length, ft", cx),
                    ))
                    .child(div().flex().flex_col().gap_1p5().child(eyebrow("Colour", cx)).child(
                        div().flex().flex_wrap().gap_1p5().children(CABLE_COLOURS.iter().map(
                            |&(value, name)| {
                                let on = cable.color.eq_ignore_ascii_case(value);
                                let id = id.clone();
                                div()
                                    .id(key("rack-colour", name))
                                    .role(Role::RadioButton)
                                    .aria_label(name)
                                    .aria_selected(on)
                                    .tab_index(0)
                                    .cursor_pointer()
                                    .size(px(24.))
                                    .p(px(3.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(if on {
                                        theme.foreground
                                    } else {
                                        gpui_kit::transparent_black()
                                    })
                                    .focus_visible(|el| el.border_color(spark))
                                    .child(
                                        div()
                                            .size_full()
                                            .rounded(px(2.))
                                            .border_1()
                                            .border_color(edge)
                                            .bg(hex(value).unwrap_or(muted)),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.cable_colour = value.into();
                                        this.edit("Colour cable", cx, |d| {
                                            d.rack_cables.update(id.as_str(), |c| c.color = value.into());
                                        });
                                    }))
                            },
                        )),
                    ))
                    .children(route.map(|route| fact("Runs through", route, cx))),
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
    use super::{count_up, figure};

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
    fn figures_are_read_or_refused_in_words() {
        assert_eq!(figure(" 1,200 "), Ok(Some(1200.)));
        assert_eq!(figure(""), Ok(None));
        for bad in ["-1", "ten", "inf", "NaN", "1e300"] {
            assert!(figure(bad).is_err(), "{bad}");
        }
    }
}
