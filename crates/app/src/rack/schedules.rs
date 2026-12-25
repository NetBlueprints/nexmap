//! Lists for the person doing the work, as tables.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::LengthUnit;
use nexmap_model::{Document, Id};
use nexmap_rack::{
    power::kilowatts,
    reconcile::Settle,
    schedules::{Scope, bill_of_materials, cable_rows, power_cord_rows, power_source_rows},
};

use super::{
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
}

/// A list ready to show.
pub struct Table {
    pub kind: Schedule,
    pub columns: Vec<Column>,
    pub rows: Vec<Line>,
    pub total: Option<String>,
    /// Every line that can be settled by adding something.
    additions: Vec<Settle>,
}

const fn words(name: &'static str, share: f32) -> Column {
    Column { name, share, mono: false }
}
const fn code(name: &'static str, share: f32) -> Column {
    Column { name, share, mono: true }
}

impl Table {
    pub fn new(document: &Document, kind: Schedule, rack: Option<&str>, unit: LengthUnit) -> Self {
        let scope = rack.map_or(Scope::All, Scope::Rack);
        let plain = |cells: Vec<String>| Line {
            cells: cells.into_iter().map(SharedString::from).collect(),
            colour: None,
            cable: None,
            stands: None,
            ways: Vec::new(),
            objects: Vec::new(),
        };
        let mut total = None;
        let mut additions = Vec::new();
        let (columns, rows) = match kind {
            Schedule::Cables => (
                vec![
                    words("Label", 1.),
                    code("From", 2.2),
                    code("Units", 0.8),
                    code("To", 2.2),
                    code("Units", 0.8),
                    code("Length", 0.8),
                    words("Runs through", 2.4),
                ],
                cable_rows(document, scope, unit)
                    .into_iter()
                    .map(|r| {
                        let to =
                            if r.cross_rack.is_empty() { r.to } else { format!("{} · {}", r.to, r.to_rack) };
                        let length = match r.length.as_str() {
                            "" => "–".to_owned(),
                            number => format!("{number} {}", unit.short()),
                        };
                        Line {
                            colour: Some(r.colour.into()),
                            cable: Some(r.cable),
                            ..plain(vec![r.label, r.from, r.from_units, to, r.to_units, length, r.route])
                        }
                    })
                    .collect::<Vec<_>>(),
            ),
            Schedule::Cords => (
                vec![
                    words("Rack", 1.4),
                    words("Device", 2.),
                    code("Units", 0.8),
                    code("Feed", 0.6),
                    words("Strip", 1.6),
                    code("Outlet", 1.),
                ],
                power_cord_rows(document, scope)
                    .into_iter()
                    .map(|r| plain(vec![r.rack, r.device, r.units, r.feed, r.strip, r.outlet]))
                    .collect(),
            ),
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
                let list = bill_of_materials(document, scope);
                let price = if list.priced == 0 {
                    String::new()
                } else if list.priced < list.quantity {
                    format!(" · ${:.0} for the {} with a price", list.price_usd, list.priced)
                } else {
                    format!(" · ${:.0}", list.price_usd)
                };
                total = Some(format!(
                    "{} items · {} · {:.0} kg{price}",
                    list.quantity,
                    kilowatts(list.watts),
                    list.weight_kg
                ));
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
                                r.device_type.label().to_owned(),
                                if r.watts > 0. { kilowatts(r.watts) } else { "–".into() },
                                if r.weight_kg > 0. {
                                    format!("{:.1} kg", r.weight_kg)
                                } else {
                                    "–".into()
                                },
                                r.price_usd.map_or("–".into(), |p| format!("${p:.0}")),
                            ])
                        })
                        .collect(),
                )
            }
        };
        let mut table = Self { kind, columns, rows, total, additions };
        // One rack's own name on every line says nothing.
        if rack.is_some() && table.columns.first().is_some_and(|c| c.name == "Rack") {
            table.columns.remove(0);
            for row in &mut table.rows {
                if !row.cells.is_empty() {
                    row.cells.remove(0);
                }
            }
        }
        table
    }

    fn nothing(&self) -> &'static str {
        match self.kind {
            Schedule::Cables => "No cables yet. Drag from one port to another to add one.",
            Schedule::Cords => "No power cords to list. Add a power strip, and each cord finds its outlet.",
            Schedule::Sources => "No power strips or UPS units yet.",
            Schedule::Compare => {
                "Nothing to compare yet. It needs links between racked devices, or cables in the racks."
            }
            Schedule::Materials => "Nothing to buy yet. Gear you add is listed here.",
        }
    }
}

impl RackDesigner {
    /// The list that is open below the racks.
    pub fn open_schedule(&self) -> Option<Schedule> {
        self.schedule
    }

    pub fn show_schedule(&mut self, schedule: Option<Schedule>, cx: &mut Context<Self>) {
        self.schedule = schedule;
        self.table = None;
        if schedule.is_some() {
            self.think(cx);
        }
        cx.notify();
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
            Some(table) => self.table(table.clone(), cx).into_any_element(),
        };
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
                            // The last one is about the diagram, if there is one.
                            &(if wide {
                                [
                                    (Schedule::Cables, "Cables"),
                                    (Schedule::Cords, "Power cords"),
                                    (Schedule::Sources, "Power strips"),
                                    (Schedule::Materials, "Materials"),
                                    (Schedule::Compare, "Against the diagram"),
                                ]
                            } else {
                                [
                                    (Schedule::Cables, "Cables"),
                                    (Schedule::Cords, "Cords"),
                                    (Schedule::Sources, "Strips"),
                                    (Schedule::Materials, "Materials"),
                                    (Schedule::Compare, "Diagram"),
                                ]
                            })[..if self.alone { 4 } else { 5 }],
                            Some(schedule),
                            cx,
                            move |schedule, _, cx| {
                                let _ = this.update(cx, |this, cx| this.show_schedule(Some(schedule), cx));
                            },
                        ))
                        .child(segments(
                            "rack-schedule-scope",
                            "Which racks",
                            &[(false, "This rack"), (true, "All racks")],
                            Some(self.every_rack),
                            cx,
                            move |all, _, cx| {
                                let _ = every.update(cx, |this, cx| {
                                    this.every_rack = all;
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
                        .child(div().flex_1())
                        .when(wide && schedule == Schedule::Cables, |el| {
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
                                        cx.emit(RackEvent::Export {
                                            rack: this.scope(),
                                            list: this.schedule,
                                        });
                                    })),
                            )
                        })
                        .child(
                            tool("rack-schedule-close", Icon::Close, "Close the list", false)
                                .on_click(cx.listener(|this, _, _, cx| this.show_schedule(None, cx))),
                        ),
                )
                .child(div().flex_1().min_h_0().child(body)),
        )
    }

    fn table(&self, table: Rc<Table>, cx: &mut Context<Self>) -> Div {
        let border = cx.theme().border;
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.))
            .px_3()
            .border_b_1()
            .border_color(border)
            .children(table.columns.iter().enumerate().map(|(i, column)| {
                cell(column.share)
                    .when(i == 0 && table.kind == Schedule::Cables, |el| el.pl_5())
                    .child(eyebrow(column.name, cx))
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
                    let (this, cable) = (this.clone(), row.cable.clone());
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
                        .when(cable.is_some() || !objects.is_empty(), |el| {
                            el.tab_index(0).cursor_pointer().on_click(move |_, _, cx| {
                                let _ = this.update(cx, |this, cx| match &cable {
                                    Some(cable) => this.choose_cable(cable.clone(), cx),
                                    None => this.show_pair(&objects, cx),
                                });
                            })
                        })
                        .children(table.columns.iter().zip(&row.cells).enumerate().map(
                            |(i, (column, text))| {
                                cell(column.share)
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_xs()
                                    .when(column.mono, |el| el.font_family(MONO))
                                    .children(
                                        (i == 0)
                                            .then_some(colour)
                                            .flatten()
                                            .map(|c| div().size(px(9.)).flex_none().rounded(px(2.)).bg(c)),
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
                            },
                        ))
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
