//! Lists for the person doing the work, as tables.

use std::{collections::BTreeMap, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{LengthUnit, fit::cable::Family};
use nexmap_model::{Document, Id};
use nexmap_rack::{
    areas,
    power::{kilos, kilowatts},
    reconcile::Settle,
    schedules::{
        CableRow, Scope, bill_of_materials, cable_rows, power_cord_rows, power_not_in_use, power_source_rows,
        strip_cords_words, strips_without_cord,
    },
};

use super::{
    areas::Covers,
    bits::{segments, tool},
    compare,
    palette::hex,
    view::{RackDesigner, RackEvent, Schedule},
};
use crate::{
    theme::{MONO, Signal},
    ui::{Tone, eyebrow},
};

const ROW: f32 = 30.;
/// Room for the buttons that settle a line.
const WAYS: f32 = 208.;

pub struct Column {
    name: &'static str,
    /// Its share of the width.
    share: f32,
    mono: bool,
}

pub struct Line {
    cells: Vec<SharedString>,
    colour: Option<SharedString>,
    cable: Option<Id>,
    /// Set for a line of the comparison: how it stands, and ways to settle it.
    stands: Option<Tone>,
    ways: Vec<Settle>,
    objects: Vec<Id>,
    /// Set for an area, by its place.
    area: Option<Option<Id>>,
}

/// A list ready to show.
pub struct Table {
    pub kind: Schedule,
    pub columns: Vec<Column>,
    pub rows: Vec<Line>,
    pub total: Option<String>,
    /// What to know before reading it, above the list.
    pub note: Option<String>,
    /// Every line that can be settled by adding something.
    additions: Vec<Settle>,
    /// The kinds of cable there are before one is picked out, with how many of each.
    pub families: Vec<(Family, usize)>,
}

const fn words(name: &'static str, share: f32) -> Column {
    Column { name, share, mono: false }
}
const fn code(name: &'static str, share: f32) -> Column {
    Column { name, share, mono: true }
}

impl Table {
    pub fn new(
        document: &Document,
        kind: Schedule,
        scope: Scope,
        unit: LengthUnit,
        only: Option<Family>,
    ) -> Self {
        let alone = matches!(scope, Scope::Rack(_));
        let plain = |cells: Vec<String>| Line {
            cells: cells.into_iter().map(SharedString::from).collect(),
            colour: None,
            cable: None,
            stands: None,
            ways: Vec::new(),
            objects: Vec::new(),
            area: None,
        };
        let mut total = None;
        let note = (kind == Schedule::Sources).then(|| power_not_in_use(document, scope)).flatten();
        let mut additions = Vec::new();
        let mut families = BTreeMap::new();
        // Counts every kind, and keeps the one that is asked for.
        let mut picked = |row: &CableRow| {
            *families.entry(row.family).or_default() += 1;
            only.is_none_or(|only| only == row.family)
        };
        let (columns, rows) = match kind {
            Schedule::Cables => (
                vec![
                    words("Label", 1.),
                    words("Kind", 1.6),
                    code("From", 2.),
                    code("Units", 0.7),
                    code("To", 2.),
                    code("Units", 0.7),
                    code("Length", 0.9),
                    words("Modules", 1.6),
                    words("Runs through", 1.6),
                ],
                cable_rows(document, scope, unit)
                    .into_iter()
                    .filter(&mut picked)
                    .map(|r| {
                        let between = r.is_between();
                        let to =
                            if r.cross_rack.is_empty() { r.to } else { format!("{} · {}", r.to, r.to_rack) };
                        let length = match r.length.as_str() {
                            "" if between => "not known".to_owned(),
                            "" => "–".to_owned(),
                            number => format!("{number} {}", unit.short()),
                        };
                        Line {
                            colour: Some(r.colour.into()),
                            cable: Some(r.cable),
                            ..plain(vec![
                                r.label,
                                r.kind,
                                r.from,
                                r.from_units,
                                to,
                                r.to_units,
                                length,
                                r.modules,
                                r.route,
                            ])
                        }
                    })
                    .collect::<Vec<_>>(),
            ),
            Schedule::Cords => {
                total = strip_cords_words(strips_without_cord(document, scope));
                (
                    vec![
                        words("Rack", 1.4),
                        words("Device", 2.),
                        code("Units", 0.8),
                        code("Feed", 0.6),
                        words("Strip", 1.6),
                        code("Outlet", 1.),
                        words("Cord", 0.8),
                    ],
                    power_cord_rows(document, scope)
                        .into_iter()
                        .map(|r| {
                            plain(vec![r.rack, r.device, r.units, r.feed, r.strip, r.outlet, r.cord.into()])
                        })
                        .collect(),
                )
            }
            Schedule::Sources => (
                vec![
                    words("Rack", 1.3),
                    words("Source", 1.4),
                    code("Feed", 0.6),
                    code("Rating", 2.),
                    code("Load now", 1.4),
                    code("On failover", 1.4),
                    words("Status", 1.6),
                ],
                power_source_rows(document, scope)
                    .into_iter()
                    .map(|r| plain(vec![r.rack, r.source, r.feed, r.rating, r.load, r.failover, r.status]))
                    .collect(),
            ),
            Schedule::Areas => {
                // They are for all of the design, whichever rack is in hand.
                let some = |yes: bool, text: String| if yes { text } else { "–".into() };
                let rows = areas::area_rows(document).into_iter().map(|r| Line {
                    colour: r.colour.clone().map(Into::into),
                    area: Some(r.place.clone()),
                    ..plain(vec![
                        r.name,
                        r.within,
                        match r.on_wall {
                            0 => r.racks.len().to_string(),
                            n => format!("{}, {n} on a wall", r.racks.len()),
                        },
                        format!("{}/{}U", r.used, r.height),
                        some(r.watts > 0., kilowatts(r.watts)),
                        some(r.weight_kg > 0., kilos(r.weight_kg)),
                        some(r.runs > 0, r.runs.to_string()),
                        r.note.lines().collect::<Vec<_>>().join(" "),
                    ])
                });
                let columns = vec![
                    self::words("Room", 1.6),
                    self::words("In", 1.4),
                    code("Racks", 1.1),
                    code("Units", 0.8),
                    code("Power", 0.8),
                    code("Weight", 0.8),
                    code("Cables out", 0.8),
                    self::words("Note", 2.2),
                ];
                (columns, rows.collect())
            }
            Schedule::Between => {
                let mut list = areas::cables_between(document, scope, unit);
                list.retain(&mut picked);
                let unknown = list.iter().filter(|r| r.length.is_empty()).count();
                if unknown > 0 {
                    let need = if unknown == 1 { "needs a length" } else { "need a length" };
                    total = Some(format!("{} · {unknown} {need}", list.len()));
                }
                let columns = vec![
                    self::words("Label", 0.9),
                    self::words("Kind", 1.4),
                    self::words("Room", 1.3),
                    code("From", 2.),
                    self::words("Room", 1.3),
                    code("To", 2.),
                    code("Length", 0.9),
                ];
                let place = |port: String, rack: String| {
                    if rack.is_empty() { port } else { format!("{port} · {rack}") }
                };
                let rows = list.into_iter().map(|r| Line {
                    colour: Some(r.colour.into()),
                    cable: Some(r.cable),
                    ..plain(vec![
                        r.label,
                        r.kind,
                        r.from_area,
                        place(r.from, r.from_rack),
                        r.to_area,
                        place(r.to, r.to_rack),
                        match r.length.as_str() {
                            "" => "not known".into(),
                            number => format!("{number} {}", unit.short()),
                        },
                    ])
                });
                (columns, rows.collect())
            }
            Schedule::Compare => {
                let (lines, words) = compare::list(document, scope);
                total = Some(words);
                additions = compare::additions(&lines);
                let columns = vec![
                    self::words("State", 1.5),
                    code("From", 1.7),
                    code("To", 1.7),
                    self::words("Why", 2.4),
                ];
                let rows = lines
                    .into_iter()
                    .map(|l| Line {
                        stands: Some(compare::tone(l.state)),
                        objects: compare::objects(document, &l),
                        cable: l.cables.first().cloned(),
                        ways: l.ways,
                        ..plain(vec![l.state.label().into(), l.from, l.to, l.detail])
                    })
                    .collect();
                (columns, rows)
            }
            Schedule::Materials => {
                let list = bill_of_materials(document, scope, unit);
                let price = if list.priced == 0 {
                    String::new()
                } else if list.priced < list.quantity {
                    format!(" · ${:.0} for the {} with a price", list.price_usd, list.priced)
                } else {
                    format!(" · ${:.0}", list.price_usd)
                };
                let said =
                    |known: bool, words: String| if known { format!(" · {words}") } else { String::new() };
                total = Some(format!(
                    "{} items{}{}{}{}{}{price}",
                    list.quantity,
                    // First what is not in it, as a narrow window cuts the rest off.
                    said(list.elsewhere > 0, format!("{} more outside it", list.elsewhere)),
                    said(list.uncabled > 0, format!("links without a cable: {}", list.uncabled)),
                    said(list.loose_strips > 0, format!("strips without a cord: {}", list.loose_strips)),
                    said(list.watts > 0., kilowatts(list.watts)),
                    said(list.weight_kg > 0., kilos(list.weight_kg)),
                ));
                let priced = list.priced > 0;
                let small = list.modules.iter().map(|(name, count)| (name.clone(), "Module", *count));
                let cables = list.cables.iter().map(|c| {
                    let name = match c.length_ft {
                        Some(feet) => format!("{}, {} {}", c.words(), unit.number(feet), unit.short()),
                        None => format!("{}, length not known", c.words()),
                    };
                    (name, "Cable", c.count)
                });
                let small: Vec<Line> = small
                    .chain(cables)
                    .map(|(name, kind, count)| {
                        let none = || "–".to_owned();
                        let price = if priced { none() } else { String::new() };
                        plain(vec![count.to_string(), name, kind.to_owned(), none(), none(), price])
                    })
                    .collect();
                (
                    vec![
                        code("Quantity", 0.7),
                        words("Item", 3.),
                        words("Kind", 1.4),
                        code("Power", 1.),
                        code("Weight", 1.),
                        code("Price", 1.),
                    ],
                    list.rows
                        .into_iter()
                        .map(|r| {
                            plain(vec![
                                r.quantity.to_string(),
                                r.name(),
                                r.kind.clone(),
                                if r.watts > 0. { kilowatts(r.watts) } else { "–".into() },
                                if r.weight_kg > 0. { kilos(r.weight_kg) } else { "–".into() },
                                match r.price_usd {
                                    Some(price) => format!("${price:.0}"),
                                    None if priced => "–".into(),
                                    None => String::new(),
                                },
                            ])
                        })
                        .chain(small)
                        .collect(),
                )
            }
        };
        let families: Vec<(Family, usize)> = families.into_iter().collect();
        if only.is_some() && !families.is_empty() {
            let all: usize = families.iter().map(|(_, n)| n).sum();
            total = Some(format!("{} of {all}", rows.len()));
        }
        let mut table = Self { kind, columns, rows, total, note, additions, families };
        // One rack's own name on every line says nothing.
        if alone && table.columns.first().is_some_and(|c| c.name == "Rack") {
            table.leave_out(0);
        }
        // Most racks have no modules, and many no managers or prices. The room goes to the rest.
        for name in ["Modules", "Runs through", "Price"] {
            let at = table.columns.iter().position(|c| c.name == name);
            let blank = |i: usize| table.rows.iter().all(|r| r.cells.get(i).is_none_or(|c| c.is_empty()));
            if let Some(at) = at.filter(|i| !table.rows.is_empty() && blank(*i)) {
                table.leave_out(at);
            }
        }
        table
    }

    fn leave_out(&mut self, column: usize) {
        self.columns.remove(column);
        for row in &mut self.rows {
            if column < row.cells.len() {
                row.cells.remove(column);
            }
        }
    }

    fn is_cables(&self) -> bool {
        matches!(self.kind, Schedule::Cables | Schedule::Between)
    }

    fn nothing(&self) -> &'static str {
        if !self.families.is_empty() {
            return "No cable of this kind here. Pick another kind, or all of them.";
        }
        match self.kind {
            Schedule::Cables => "No cables yet. Drag from one port to another to add one.",
            Schedule::Cords => "No power cords to list. Add a power strip, and each cord finds its outlet.",
            Schedule::Sources => "No power strips or UPS units yet.",
            Schedule::Compare => {
                "Nothing to compare yet. It needs links between racked devices, or cables in the racks."
            }
            Schedule::Areas => "No rooms yet. Make one, and put racks in it.",
            Schedule::Between => "No cable runs between two rooms.",
            Schedule::Materials => "Nothing to buy yet. Gear you add is listed here.",
        }
    }
}

impl RackDesigner {
    /// The list that is open below the racks.
    pub fn open_schedule(&self) -> Option<Schedule> {
        self.schedule
    }

    /// The lines of the open list, as a screen reader says them. Used by tests.
    pub fn schedule_words(&self) -> Vec<String> {
        self.table.iter().flat_map(|t| &t.rows).map(|r| r.cells.join(", ")).collect()
    }

    pub fn show_schedule(&mut self, schedule: Option<Schedule>, cx: &mut Context<Self>) {
        self.schedule = schedule;
        self.table = None;
        if schedule.is_some() {
            self.think(cx);
        }
        cx.notify();
    }

    /// Lists one kind of cable, or all of them.
    pub fn list_only(&mut self, family: Option<Family>, cx: &mut Context<Self>) {
        self.listed = family;
        self.think(cx);
        cx.notify();
    }

    fn kind_button(&self, families: &[(Family, usize)], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let listed = self.listed;
        let mut kinds = vec![(None, "Every kind".to_owned())];
        kinds.extend(families.iter().map(|(f, n)| (Some(*f), format!("{}  {n}", f.label()))));
        Button::new("rack-list-kind")
            .debug_selector(|| "rack-list-kind".into())
            .outline()
            .small()
            .label(listed.map_or("Every kind", Family::label))
            .dropdown_caret(true)
            .tooltip("List one kind of cable")
            .dropdown_menu(move |menu, _, _| {
                kinds.iter().fold(menu, |menu, (family, name)| {
                    let (this, family) = (this.clone(), *family);
                    menu.item(PopupMenuItem::new(name.clone()).checked(family == listed).on_click(
                        move |_, _, cx| {
                            let _ = this.update(cx, |this, cx| this.list_only(family, cx));
                        },
                    ))
                })
            })
    }

    /// Fills in the length of every cable that has none.
    pub fn estimate_lengths(&mut self, cx: &mut Context<Self>) {
        let (mut count, unit) = (0, self.unit);
        if !self.edit("Estimate lengths", cx, |d| count = nexmap_rack::cabling::fill_lengths(d, unit))
            && count > 0
        {
            return;
        }
        match count {
            0 => self.say("Every cable that can be measured has a length.", crate::ui::Tone::Info, cx),
            1 => self.say_done("Estimated 1 length.", cx),
            n => self.say_done(format!("Estimated {n} lengths."), cx),
        }
    }

    pub(super) fn render_schedule(&mut self, wide: bool, short: bool, cx: &mut Context<Self>) -> Option<Div> {
        let schedule = self.schedule?;
        let theme = cx.theme();
        let (border, muted, page) = (theme.border, theme.muted_foreground, theme.background);
        let this = cx.entity().downgrade();
        let every = this.clone();
        let table = self.table.clone();
        let body = match &table {
            None => div().p_4().text_sm().text_color(muted).child("Working it out…").into_any_element(),
            Some(table) if table.rows.is_empty() => {
                div().p_4().text_sm().text_color(muted).child(table.nothing()).into_any_element()
            }
            Some(table) => self.table(table.clone(), wide, cx).into_any_element(),
        };
        let grouped = self.has_areas();
        let reach: &[(u8, &str)] = match (grouped, wide) {
            (true, true) => &[(0, "This rack"), (1, "This room"), (2, "All racks")],
            (true, false) => &[(0, "Rack"), (1, "Room"), (2, "All")],
            _ => &[(0, "This rack"), (2, "All racks")],
        };
        // Short names where there is little room, or the lists about areas take some.
        let long = wide && !grouped;
        // The list about the diagram, and patching from it, take the room of the long names.
        let named = long && self.alone;
        let mut kinds = vec![
            (Schedule::Cables, "Cables"),
            (Schedule::Cords, if named { "Power cords" } else { "Cords" }),
            (Schedule::Sources, if named { "Power strips" } else { "Strips" }),
            (Schedule::Materials, "Materials"),
        ];
        if grouped {
            kinds.extend([(Schedule::Areas, "Rooms"), (Schedule::Between, "Between rooms")]);
        }
        // The last one is about the diagram, if there is one.
        if !self.alone {
            kinds.push((Schedule::Compare, "Diagram"));
        }
        let additions = table.as_ref().map(|t| t.additions.clone()).filter(|a| a.len() > 1);
        let count = table.as_ref().map_or(String::new(), |t| t.rows.len().to_string());
        Some(
            div()
                .flex()
                .flex_col()
                .map(|el| if short { el.flex_1().min_h_0() } else { el.flex_none().h(px(262.)) })
                .min_w_0()
                .border_t_1()
                .border_color(border)
                .bg(page)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .px_3()
                        .h(px(42.))
                        .border_b_1()
                        .border_color(border)
                        .child(segments(
                            "rack-schedule",
                            "Schedule",
                            &kinds,
                            Some(schedule),
                            cx,
                            move |schedule, _, cx| {
                                let _ = this.update(cx, |this, cx| this.show_schedule(Some(schedule), cx));
                            },
                        ))
                        .child(segments(
                            "rack-schedule-scope",
                            "Which racks",
                            reach,
                            Some(match (self.every_rack, self.whole_area && grouped) {
                                (true, _) => 2,
                                (_, true) => 1,
                                _ => 0,
                            }),
                            cx,
                            move |reach, _, cx| {
                                let _ = every.update(cx, |this, cx| {
                                    (this.every_rack, this.whole_area) = (reach == 2, reach == 1);
                                    this.think(cx);
                                    cx.notify();
                                });
                            },
                        ))
                        .child(
                            div()
                                .font_family(MONO)
                                .text_xs()
                                .text_color(muted)
                                .min_w_0()
                                .truncate()
                                .child(table.as_ref().and_then(|t| t.total.clone()).unwrap_or(count)),
                        )
                        .children(
                            table
                                .as_ref()
                                .filter(|t| t.families.len() > 1 || self.listed.is_some() && t.is_cables())
                                .map(|t| self.kind_button(&t.families, cx)),
                        )
                        .child(div().flex_1())
                        .when(long && schedule == Schedule::Cables, |el| {
                            el.child(
                                Button::new("rack-fill-lengths")
                                    .ghost()
                                    .small()
                                    .label("Estimate lengths")
                                    .tooltip("Fills in every length that is missing")
                                    .on_click(cx.listener(|this, _, _, cx| this.estimate_lengths(cx))),
                            )
                            .when(!self.alone, |el| {
                                el.child(
                                    Button::new("rack-patch")
                                        .ghost()
                                        .small()
                                        .label("Patch from the diagram")
                                        .on_click(
                                            cx.listener(|this, _, window, cx| this.open_patch(window, cx)),
                                        ),
                                )
                            })
                        })
                        .when_some(additions, |el, ways| {
                            el.child(
                                Button::new("rack-settle-all")
                                    .debug_selector(|| "rack-settle-all".into())
                                    .outline()
                                    .small()
                                    .label(format!("Settle all {}", ways.len()))
                                    .tooltip("Patches what is only drawn, and draws what is only patched")
                                    .on_click(cx.listener(move |this, _, _, cx| this.settle_all(&ways, cx))),
                            )
                        })
                        .when(schedule != Schedule::Compare, |el| {
                            el.child(
                                tool("rack-schedule-export", Icon::Export, "Export this list", false)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let list = this.schedule;
                                        cx.emit(match this.scope() {
                                            Covers::Rack(rack) if list != Some(Schedule::Areas) => {
                                                RackEvent::Export { rack: Some(rack), list }
                                            }
                                            Covers::Area(place) => RackEvent::ExportArea { place, list },
                                            _ => RackEvent::Export { rack: None, list },
                                        });
                                    })),
                            )
                        })
                        .child(
                            tool("rack-schedule-close", Icon::Close, "Close the list", false)
                                .on_click(cx.listener(|this, _, _, cx| this.show_schedule(None, cx))),
                        ),
                )
                .children(table.as_ref().and_then(|t| t.note.clone()).map(|note| {
                    let line = div().flex_none().px_3().py_1().border_b_1().border_color(border);
                    let line = line.text_xs().text_color(muted).child(note);
                    line.debug_selector(|| "rack-schedule-note".into())
                }))
                .child(div().flex_1().min_h_0().child(body)),
        )
    }

    fn table(&self, table: Rc<Table>, wide: bool, cx: &mut Context<Self>) -> Div {
        let table_kind = table.kind;
        // The drawing says where a port is. In a narrow list the port itself has to fit.
        let fits = move |c: &Column| wide || c.name != "Units" || !matches!(table_kind, Schedule::Cables);
        let border = cx.theme().border;
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.))
            .px_3()
            .border_b_1()
            .border_color(border)
            .children(table.columns.iter().enumerate().filter(move |(_, c)| fits(c)).map(|(i, column)| {
                cell(column.share)
                    // Over the words, and not over the colour before them.
                    .child(
                        div()
                            .whitespace_nowrap()
                            .truncate()
                            .when(i == 0 && table.is_cables(), |el| el.pl_4())
                            .child(eyebrow(column.name, cx)),
                    )
            }))
            .when(table.kind == Schedule::Compare, |el| el.child(div().w(px(WAYS)).flex_none()));
        let chosen = self.cable.clone();
        let this = cx.entity().downgrade();
        let count = table.rows.len();
        let list = uniform_list("rack-table", count, move |range, _, cx| {
            let theme = cx.theme();
            let (hover, line, muted) = (theme.table_hover, theme.table_row_border, theme.muted_foreground);
            let spark = Signal::of(cx).spark;
            range
                .filter_map(|i| Some((i, table.rows.get(i)?)))
                .map(|(i, row)| {
                    let stands = row.stands.map(|t| t.colour(cx));
                    let objects = row.objects.clone();
                    let buttons: Vec<Button> = row
                        .ways
                        .iter()
                        .enumerate()
                        .map(|(n, way)| {
                            let about = row.cells[1..row.cells.len().min(3)].join(" to ");
                            RackDesigner::settle_button(&this, i, n, way, &about)
                        })
                        .collect();
                    let on = row.cable.is_some() && row.cable == chosen;
                    let colour = row.colour.as_ref().map(|c| hex(c).unwrap_or(muted));
                    let label: SharedString = row.cells.join(", ").into();
                    let (this, cable, area) = (this.clone(), row.cable.clone(), row.area.clone());
                    div()
                        .id(("rack-row", i))
                        .role(Role::Row)
                        .aria_label(label)
                        .aria_selected(on)
                        .relative()
                        .flex()
                        .items_center()
                        .w_full()
                        .h(px(ROW))
                        .px_3()
                        .border_b_1()
                        .border_color(line)
                        .when(on, |el| {
                            el.bg(hover).child(div().absolute().left_0().top_0().h_full().w(px(2.)).bg(spark))
                        })
                        .hover(|el| el.bg(hover))
                        .focus_visible(|el| el.bg(hover).border_color(spark))
                        .when(table.kind == Schedule::Compare, |el| {
                            // The reason is often longer than its column.
                            let why = row.cells.last().cloned().unwrap_or_default();
                            el.tooltip(move |window, cx| {
                                component::tooltip::Tooltip::new(why.clone()).build(window, cx)
                            })
                        })
                        .when(cable.is_some() || area.is_some() || !objects.is_empty(), |el| {
                            el.tab_index(0).cursor_pointer().on_click(move |_, _, cx| {
                                let _ = this.update(cx, |this, cx| match (&cable, &area) {
                                    (Some(cable), _) => this.choose_cable(cable.clone(), cx),
                                    (_, Some(place)) => this.choose_area(place.clone(), cx),
                                    _ => this.show_pair(&objects, cx),
                                });
                            })
                        })
                        .children(
                            table
                                .columns
                                .iter()
                                .zip(&row.cells)
                                .enumerate()
                                .filter(|(_, (c, _))| fits(c))
                                .map(|(i, (column, text))| {
                                    cell(column.share)
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_xs()
                                        .when(column.mono, |el| el.font_family(MONO))
                                        .children(
                                            (i == 0).then_some(colour).flatten().map(|c| {
                                                div().size(px(9.)).flex_none().rounded(px(2.)).bg(c)
                                            }),
                                        )
                                        .children(
                                            (i == 0)
                                                .then_some(stands)
                                                .flatten()
                                                .map(|c| div().size(px(6.)).flex_none().rounded_full().bg(c)),
                                        )
                                        .child(div().min_w_0().truncate().child(if text.is_empty() {
                                            "–".into()
                                        } else {
                                            text.clone()
                                        }))
                                }),
                        )
                        .when(table.kind == Schedule::Compare, |el| {
                            el.child(
                                div().w(px(WAYS)).flex_none().flex().justify_end().gap_1().children(buttons),
                            )
                        })
                })
                .collect()
        })
        .flex_1()
        .min_h_0();
        div().size_full().flex().flex_col().child(head).child(list)
    }
}

/// Takes a share of the width.
fn cell(share: f32) -> Div {
    let mut cell = div().min_w_0().pr_3().overflow_hidden();
    let style = cell.style();
    style.flex_grow = Some(share);
    style.flex_shrink = Some(1.);
    style.flex_basis = Some(relative(0.).into());
    cell
}
