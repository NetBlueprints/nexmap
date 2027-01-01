//! The design as tables: devices, links, subnets, VLANs and racks.

use std::{cmp::Ordering, collections::HashMap, net::IpAddr, ops::Range};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_engine::{
    ip::{Cidr, CidrIndex, SubnetUsage, parse_host},
    topology::display_name,
};
use nexmap_model::{Device, Document, Id, Lifecycle, Link, Subnet, Vlan};
use nexmap_plan::{
    address,
    colour::parse_vlan_list,
    places,
    vlan_moves::{still_on, take_along},
};
use nexmap_rack::{
    Fleet,
    budget::rack_budget,
    power::{kilos, kilowatts},
};

use super::{Panel, bar, nothing};
use crate::{
    assets::icon,
    editor::{
        fields::{self, Field, icon_button},
        ink::{CHOICES, vlan_ink},
        library::art,
        scene,
    },
    theme::MONO,
    ui::{Tone, badge, eyebrow},
};

const ROW: f32 = 30.;

/// What a table with a filter lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Devices,
    Links,
    Racks,
}

/// The revision, what is listed, the filter, and the sorted column.
type Rows = (u64, Of, String, Option<(usize, bool)>);
/// The cells of one row, or `None` when its device or link is gone.
type Cells = fn(&Panel, &Id, &Document, &mut Context<Panel>) -> Option<Vec<AnyElement>>;

#[derive(Default)]
pub struct State {
    /// The row the keyboard is on.
    pub at: usize,
    sort: Option<(usize, bool)>,
    scroll: UniformListScrollHandle,
    rows: Vec<Id>,
    /// What the rows were worked out for.
    made_for: Option<Rows>,
    /// Where the devices listed are.
    located: places::Located,
    /// What is known of each rack, a value for each column.
    racks: HashMap<Id, RackRow>,
    /// A field of a subnet or VLAN to point out, after jumping here from a check.
    pub marked: Option<(Id, Field)>,
    /// It has only just been marked, and gets the keyboard when it is drawn.
    pub fresh: bool,
}

struct RackRow {
    values: [String; RACKS.len()],
    fullness: f64,
    /// It holds more, draws more or weighs more than it can take.
    over: [bool; 3],
}

#[derive(Clone, Copy)]
struct Column {
    label: &'static str,
    /// Its share of the width.
    share: f32,
}

const fn column(label: &'static str, share: f32) -> Column {
    Column { label, share }
}

const INVENTORY: [Column; 8] = [
    column("Name", 1.5),
    column("Type", 1.1),
    column("Address", 1.1),
    column("Role", 1.),
    column("Vendor", 0.9),
    column("Model", 1.2),
    column("Location", 1.),
    column("Status", 1.),
];

const LINKS: [Column; 7] = [
    column("From", 1.3),
    column("Port", 0.8),
    column("To", 1.3),
    column("Port", 0.8),
    column("Type", 0.8),
    column("Speed", 0.6),
    column("VLANs", 1.),
];

const RACKS: [Column; 7] = [
    column("Rack", 1.2),
    column("Place", 1.4),
    column("Units used", 1.3),
    column("Devices", 0.7),
    column("Power", 1.7),
    column("Weight", 1.2),
    column("Notes", 0.9),
];

/// What the racks hold, against what they can take.
fn rack_rows(document: &Document) -> HashMap<Id, RackRow> {
    let fleet = Fleet::new(document);
    let mut out = HashMap::new();
    for rack in document.racks.iter() {
        let gear = fleet.gear_in(rack.id.as_str());
        let budget = rack_budget(rack, gear);
        let place = rack.location_id.as_ref().map(|id| places::path(document, id)).filter(|p| !p.is_empty());
        let of = |sum: f64, used: String, most: Option<String>| match most {
            _ if sum <= 0. && !gear.is_empty() => "not known".into(),
            // The unit is said once: "1.30 of 3.00 kW".
            Some(most) => match (used.rsplit_once(' '), most.rsplit_once(' ')) {
                (Some((figure, a)), Some((_, b))) if a == b => format!("{figure} of {most}"),
                _ => format!("{used} of {most}"),
            },
            None => used,
        };
        let values = [
            rack.name.clone(),
            place.or_else(|| rack.site.clone()).unwrap_or_default(),
            format!("{} of {}", budget.used, budget.height),
            gear.len().to_string(),
            of(budget.watts, kilowatts(budget.watts), budget.max_watts.map(kilowatts)),
            of(budget.weight_kg, kilos(budget.weight_kg), budget.max_weight_kg.map(kilos)),
            rack.notes.clone().unwrap_or_default(),
        ];
        let over = [budget.used > budget.height, budget.over_watts(), budget.over_weight()];
        out.insert(rack.id.clone(), RackRow { values, fullness: budget.fullness(), over });
    }
    out
}

fn some(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default()
}

fn device_value<'a>(located: &'a places::Located, d: &'a Device, column: usize) -> &'a str {
    match column {
        0 => display_name(d),
        1 => art(&d.device_type).label(),
        2 => some(&d.management_ip),
        3 => some(&d.role),
        4 => some(&d.vendor),
        5 => some(&d.model),
        6 => located.say(d),
        _ => d.status.as_ref().unwrap_or(&Lifecycle::Active).as_str(),
    }
}

fn link_value<'a>(document: &'a Document, l: &'a Link, column: usize) -> &'a str {
    let name = |id: &Id| document.devices.get(id.as_str()).map_or("Missing", display_name);
    match column {
        0 => name(&l.source_id),
        1 => scene::port_name(document, l, true).unwrap_or_default(),
        2 => name(&l.target_id),
        3 => scene::port_name(document, l, false).unwrap_or_default(),
        4 => some(&l.link_type),
        5 => some(&l.bandwidth),
        _ => some(&l.vlan),
    }
}

/// Compares names the way people count: SW-2 before SW-10. Blanks go last.
fn natural(a: &str, b: &str) -> Ordering {
    if a.is_empty() != b.is_empty() {
        return if a.is_empty() { Ordering::Greater } else { Ordering::Less };
    }
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut n = 0u64;
                    while let Some(d) = it.peek().and_then(|c| c.to_digit(10)) {
                        n = n.saturating_mul(10).saturating_add(d.into());
                        it.next();
                    }
                    n
                };
                match number(&mut a).cmp(&number(&mut b)) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(x), Some(y)) => match x.to_lowercase().cmp(y.to_lowercase()) {
                Ordering::Equal => {
                    a.next();
                    b.next();
                }
                other => return other,
            },
            (x, y) => return x.is_some().cmp(&y.is_some()),
        }
    }
}

fn row_edge(cx: &App) -> Hsla {
    cx.theme().border.opacity(0.7)
}

impl Panel {
    /// The rows to show, in order. Kept as they are while something is dragged,
    /// because a drag changes no value in these tables.
    fn table_rows(&mut self, of: Of, cx: &App) -> usize {
        let session = self.session.read(cx);
        let filter = self.filter.read(cx).value().to_lowercase();
        let revision = session.editor().revision();
        let dragging = !self.canvas.read(cx).at_rest();
        let key = (revision, of, filter, self.tables.sort);
        let same = |made: &Rows| {
            (made.0 == key.0 || dragging) && made.1 == key.1 && made.2 == key.2 && made.3 == key.3
        };
        if self.tables.made_for.as_ref().is_some_and(same) {
            return self.tables.rows.len();
        }
        let document = session.document();
        let words: Vec<&str> = key.2.split_whitespace().collect();
        let hit = |values: &mut dyn Iterator<Item = &str>| {
            if words.is_empty() {
                return true;
            }
            let all = values.collect::<Vec<_>>().join("\n").to_lowercase();
            words.iter().all(|w| all.contains(w))
        };
        let order = |a: &str, b: &str, down: bool| if down { natural(b, a) } else { natural(a, b) };
        let sort = self.tables.sort;
        self.tables.rows = match of {
            Of::Links => {
                let mut rows: Vec<&Link> = document
                    .links
                    .iter()
                    .filter(|l| hit(&mut (0..LINKS.len()).map(|c| link_value(document, l, c))))
                    .collect();
                if let Some((c, down)) = sort {
                    rows.sort_by(|a, b| order(link_value(document, a, c), link_value(document, b, c), down));
                }
                rows.into_iter().map(|l| l.id.clone()).collect()
            }
            Of::Devices => {
                let located = places::Located::of(document);
                let value = |d, c| device_value(&located, d, c);
                let mut rows: Vec<&Device> = document
                    .devices
                    .iter()
                    .filter(|d| hit(&mut (0..INVENTORY.len()).map(|c| value(d, c))))
                    .collect();
                if let Some((c, down)) = sort {
                    rows.sort_by(|a, b| order(value(a, c), value(b, c), down));
                }
                let rows = rows.into_iter().map(|d| d.id.clone()).collect();
                self.tables.located = located;
                rows
            }
            Of::Racks => {
                let racks = rack_rows(document);
                let values = |id: &Id| racks.get(id).map(|r| r.values.as_slice()).unwrap_or_default();
                let mut rows: Vec<&Id> =
                    nexmap_rack::racks_in_order(document).into_iter().map(|r| &r.id).collect();
                rows.retain(|id| hit(&mut values(id).iter().map(String::as_str)));
                if let Some((c, down)) = sort {
                    let value = |id: &Id| values(id).get(c).map(String::as_str).unwrap_or_default();
                    rows.sort_by(|a, b| order(value(a), value(b), down));
                }
                let rows = rows.into_iter().cloned().collect();
                self.tables.racks = racks;
                rows
            }
        };
        self.tables.made_for = Some(key);
        self.tables.rows.len()
    }

    fn table_head(&self, columns: &[Column], sorts: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, border, ring) = (theme.muted_foreground, theme.border, theme.ring);
        div().flex().flex_none().items_center().h(px(28.)).px_3().border_b_1().border_color(border).children(
            columns.iter().enumerate().map(|(i, c)| {
                let sorted = self.tables.sort.filter(|(at, _)| *at == i && sorts);
                cell(c.share).child(if sorts {
                    div()
                        .id(i)
                        .tab_index(0)
                        .role(Role::ColumnHeader)
                        .aria_label(format!("Sort by {}", c.label.to_lowercase()))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .rounded(px(2.))
                        .focus_visible(|el| el.border_1().border_color(ring))
                        .child(eyebrow(c.label, cx))
                        .children(sorted.map(|(_, down)| {
                            icon(if down { Icon::ChevronDown } else { Icon::ChevronUp })
                                .xsmall()
                                .text_color(muted)
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.tables.sort = match this.tables.sort {
                                Some((at, false)) if at == i => Some((i, true)),
                                Some((at, true)) if at == i => None,
                                _ => Some((i, false)),
                            };
                            cx.notify();
                        }))
                        .into_any_element()
                } else {
                    eyebrow(c.label, cx).into_any_element()
                })
            }),
        )
    }

    /// A table whose rows can be walked with the arrow keys and opened with Enter.
    fn table(
        &mut self,
        columns: &'static [Column],
        count: usize,
        row: Cells,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (hover, ring) = (theme.table_hover, theme.ring);
        let at = self.tables.at.min(count.saturating_sub(1));
        self.tables.at = at;
        let list = uniform_list(
            "rows",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let document = this.session.read(cx).document().clone();
                let selection = this.session.read(cx).selection().clone();
                let (edge, spark) = (row_edge(cx), crate::theme::Signal::of(cx).spark);
                range
                    .map(|i| {
                        let id = this.tables.rows.get(i).cloned();
                        let cells = id.as_ref().and_then(|id| row(this, id, &document, cx));
                        let chosen = id.as_ref().is_some_and(|id| selection.contains(id));
                        let here = this.tables.at == i;
                        div()
                            .id(i)
                            .role(Role::Row)
                            .aria_selected(chosen)
                            .relative()
                            .flex()
                            .items_center()
                            .h(crate::settings::row(ROW, cx))
                            .w_full()
                            .px_3()
                            .border_b_1()
                            .border_color(edge)
                            .cursor_pointer()
                            .when(chosen || here, |el| el.bg(hover))
                            .hover(|el| el.bg(hover))
                            .when(chosen, |el| {
                                el.child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(spark))
                            })
                            .children(
                                cells
                                    .into_iter()
                                    .flatten()
                                    .zip(columns)
                                    .map(|(c, col)| cell(col.share).child(c)),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tables.at = i;
                                this.open_row(id.clone(), cx);
                                cx.notify();
                            }))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.tables.scroll)
        .size_full();
        div()
            .id("table")
            .size_full()
            .overflow_x_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h_full()
                    .min_w(px(760.))
                    .child(self.table_head(columns, true, cx))
                    .child(
                        div()
                            .id("table-rows")
                            .role(Role::Table)
                            .aria_label("Rows")
                            .tab_index(0)
                            .flex_1()
                            .min_h_0()
                            .border_1()
                            .border_color(transparent_black())
                            .focus_visible(|el| el.border_color(ring))
                            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                                let last = count.saturating_sub(1);
                                let to = match event.keystroke.key.as_str() {
                                    "down" => (this.tables.at + 1).min(last),
                                    "up" => this.tables.at.saturating_sub(1),
                                    "pagedown" => (this.tables.at + 10).min(last),
                                    "pageup" => this.tables.at.saturating_sub(10),
                                    "home" => 0,
                                    "end" => last,
                                    "enter" | "space" => {
                                        let id = this.tables.rows.get(this.tables.at).cloned();
                                        this.open_row(id, cx);
                                        cx.stop_propagation();
                                        return;
                                    }
                                    _ => return,
                                };
                                this.tables.at = to;
                                this.tables.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                                cx.stop_propagation();
                                cx.notify();
                            }))
                            .child(list),
                    ),
            )
            .into_any_element()
    }

    /// Shows what a row is about: on the drawing, or in the rack designer.
    fn open_row(&mut self, id: Option<Id>, cx: &mut Context<Self>) {
        let Some(id) = id else { return };
        if self.session.read(cx).document().racks.contains(id.as_str()) {
            self.open_rack(id, cx);
        } else {
            self.reveal(vec![id], cx);
        }
    }

    /// Goes to a rack's row in the table, whatever the filter hides.
    pub(super) fn show_row(&mut self, id: &Id, cx: &mut Context<Self>) {
        self.table_rows(Of::Racks, cx);
        if let Some(at) = self.tables.rows.iter().position(|r| r == id) {
            self.tables.at = at;
            self.tables.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    pub(super) fn racks(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.session.read(cx).document().racks.is_empty() {
            return nothing(
                Scene::NoMatches,
                "No racks yet",
                "Racks you add in the rack designer are listed here with their place, space, power and weight.",
                Some(
                    Button::new("open-racks")
                        .outline()
                        .small()
                        .label("Open the rack designer")
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(Box::new(crate::keys::OpenRacks), cx);
                        }))
                        .into_any_element(),
                ),
                cx,
            );
        }
        let count = self.table_rows(Of::Racks, cx);
        if count == 0 {
            return self.no_match(cx);
        }
        self.table(
            &RACKS,
            count,
            |this, id, _, cx| {
                let row = this.tables.racks.get(id)?;
                let (muted, track) = (cx.theme().muted_foreground, cx.theme().border);
                let bad = Tone::Bad.colour(cx);
                let spark = crate::theme::Signal::of(cx).spark;
                let cell = |i: usize| div().truncate().text_xs().child(row.values[i].clone());
                let limit = |i: usize, over: bool| {
                    // The word says it too, so it never depends on the colour alone.
                    let el = cell(i).font_family(MONO);
                    div()
                        .flex()
                        .gap_1p5()
                        .min_w_0()
                        .child(el.when(over, |el| el.text_color(bad)))
                        .when(over, |el| el.child(div().flex_none().text_xs().text_color(bad).child("over")))
                };
                Some(vec![
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(icon(Icon::Rack).small().text_color(muted))
                        .child(cell(0).text_sm().font_weight(FontWeight::MEDIUM))
                        .into_any_element(),
                    cell(1).into_any_element(),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div().flex_1().h(px(4.)).rounded(px(2.)).bg(track).child(
                                div()
                                    .h_full()
                                    .rounded(px(2.))
                                    .bg(if row.over[0] { bad } else { spark })
                                    .w(relative(row.fullness.clamp(0., 1.) as f32)),
                            ),
                        )
                        .child(limit(2, row.over[0]).flex_none())
                        .into_any_element(),
                    cell(3).font_family(MONO).into_any_element(),
                    limit(4, row.over[1]).into_any_element(),
                    limit(5, row.over[2]).into_any_element(),
                    cell(6).text_color(muted).into_any_element(),
                ])
            },
            cx,
        )
    }

    /// A cell of a table that is typed in. The one that was marked gets the keyboard.
    fn typed_cell(&mut self, field: Field, id: &Id, window: &mut Window, cx: &mut App) -> AnyElement {
        let marked = self.tables.marked.as_ref().is_some_and(|(at, f)| at == id && *f == field);
        let cell = fields::cell(&self.session, field, id, window, cx);
        if marked && std::mem::take(&mut self.tables.fresh) {
            cell.focus_handle(cx).focus(window, cx);
        }
        let spark = crate::theme::Signal::of(cx).spark;
        // The text of a cell lines up with its heading, not its edge.
        let el = div().ml(px(-5.)).when(marked, |el| el.rounded(px(3.)).bg(spark.opacity(0.14)));
        el.child(cell).into_any_element()
    }

    fn no_match(&self, cx: &App) -> AnyElement {
        nothing(Scene::NoMatches, "Nothing matches", "Try fewer words, or clear the filter.", None, cx)
    }

    pub(super) fn inventory(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.session.read(cx).document().devices.is_empty() {
            return nothing(
                Scene::EmptyCanvas,
                "No devices yet",
                "Every device you add is listed here with its address, model and place.",
                None,
                cx,
            );
        }
        let count = self.table_rows(Of::Devices, cx);
        if count == 0 {
            return self.no_match(cx);
        }
        self.table(
            &INVENTORY,
            count,
            |this, id, document, cx| {
                let d = document.devices.get(id.as_str())?;
                let device_value = |d, i| device_value(&this.tables.located, d, i);
                let muted = cx.theme().muted_foreground;
                let text = |i: usize| div().truncate().text_xs().child(device_value(d, i).to_owned());
                let (tone, status) = match d.status.as_ref().unwrap_or(&Lifecycle::Active) {
                    Lifecycle::Planned => (Tone::Info, "Planned"),
                    Lifecycle::Active => (Tone::Good, "Active"),
                    Lifecycle::Maintenance => (Tone::Warning, "Maintenance"),
                    Lifecycle::Decommissioned => (Tone::Neutral, "Out of use"),
                    Lifecycle::Other(_) => (Tone::Neutral, "Other"),
                };
                Some(vec![
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(icon(art(&d.device_type).icon()).small().text_color(muted))
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child(device_value(d, 0).to_owned()),
                        )
                        .into_any_element(),
                    text(1).text_color(muted).into_any_element(),
                    text(2).font_family(MONO).into_any_element(),
                    text(3).into_any_element(),
                    text(4).into_any_element(),
                    text(5).into_any_element(),
                    // A room and what else is written down seldom fit.
                    text(6)
                        .id(SharedString::from(format!("device-place-{}", d.id)))
                        .when(!device_value(d, 6).is_empty(), |el| {
                            let all = SharedString::from(device_value(d, 6).to_owned());
                            el.tooltip(move |window, cx| {
                                component::tooltip::Tooltip::new(all.clone()).build(window, cx)
                            })
                        })
                        .into_any_element(),
                    div().flex().child(badge(tone, status, cx)).into_any_element(),
                ])
            },
            cx,
        )
    }

    pub(super) fn links(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.session.read(cx).document().links.is_empty() {
            return nothing(
                Scene::NoLinks,
                "Nothing is connected yet",
                "Press C on the drawing, then drag from one device to another.",
                None,
                cx,
            );
        }
        let count = self.table_rows(Of::Links, cx);
        if count == 0 {
            return self.no_match(cx);
        }
        self.table(
            &LINKS,
            count,
            |_, id, document, cx| {
                let l = document.links.get(id.as_str())?;
                let muted = cx.theme().muted_foreground;
                Some(
                    (0..LINKS.len())
                        .map(|i| {
                            let name = i == 0 || i == 2;
                            div()
                                .truncate()
                                .text_xs()
                                .when(name, |el| el.text_sm().font_weight(FontWeight::MEDIUM))
                                .when(!name && i != 4, |el| el.font_family(MONO))
                                .when(i == 1 || i == 3, |el| el.text_color(muted))
                                .child(link_value(document, l, i).to_owned())
                                .into_any_element()
                        })
                        .collect(),
                )
            },
            cx,
        )
    }

    pub(super) fn ip_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        const COLUMNS: [Column; 7] = [
            column("Range", 1.2),
            column("Name", 1.1),
            column("Gateway", 1.1),
            column("VLAN", 0.5),
            column("In use", 1.2),
            column("May reach", 1.3),
            column("Notes", 1.3),
        ];
        let document = self.session.read(cx).document().clone();
        let add = |id: &'static str, cx: &mut Context<Self>| {
            Button::new(id).outline().small().icon(icon(Icon::Plus)).label("Add a subnet").on_click(
                cx.listener(|this, _, _, cx| {
                    this.edit("Add subnet", cx, |document| {
                        let made = address::next_subnet(document);
                        document.subnets.insert(made.unwrap_or_else(|| Subnet::new("10.0.0.0/24")));
                    });
                }),
            )
        };
        let calculator = |id: &'static str, cx: &mut Context<Self>| {
            Button::new(id).outline().small().label("Subnet calculator").on_click(cx.listener(
                |this, _, _, cx| {
                    this.calculator.open = true;
                    cx.notify();
                },
            ))
        };
        if document.subnets.is_empty() {
            let action = div().flex().gap_2().child(add("add", cx)).child(calculator("calculate", cx));
            return nothing(
                Scene::NoMatches,
                "No subnets yet",
                "Write down the ranges your network uses, and NexMap hands out free addresses and finds clashes.",
                Some(action.into_any_element()),
                cx,
            );
        }
        let usage = usage(&document);
        let marked = self.tables.marked.clone().map(|(id, _)| id);
        let (spark, edge) = (crate::theme::Signal::of(cx).spark, row_edge(cx));
        let (track, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let rows: Vec<Stateful<Div>> = document
            .subnets
            .iter()
            .map(|s| {
                let mut field =
                    |f: Field, window: &mut Window, cx: &mut App| self.typed_cell(f, &s.id, window, cx);
                let used = usage.get(&s.id).map(|u| {
                    let part = u.fraction().clamp(0., 1.);
                    let tone = match part {
                        // A range for one pair of routers is meant to be full.
                        _ if u.capacity <= 2 => Tone::Neutral,
                        p if p >= 0.95 => Tone::Bad,
                        p if p >= 0.8 => Tone::Warning,
                        _ => Tone::Neutral,
                    };
                    let fill = if tone == Tone::Neutral { spark } else { tone.colour(cx) };
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div().flex_1().h(px(4.)).rounded(px(2.)).bg(track).child(
                                div()
                                    .h_full()
                                    .rounded(px(2.))
                                    .bg(fill)
                                    // A little is shown for one address in a big range.
                                    .w(relative(if u.used > 0 { part.max(0.015) as f32 } else { 0. })),
                            ),
                        )
                        .child(
                            div().flex_none().font_family(MONO).text_xs().text_color(muted).child(format!(
                                "{} of {}",
                                u.used,
                                short(u.capacity)
                            )),
                        )
                        .into_any_element()
                });
                let gone = s.id.clone();
                // One with a VLAN says it there, for all its ranges at once.
                let vlan = s.vlan_id.and_then(|n| document.vlans.iter().find(|v| v.vlan_id == n));
                let reach = match vlan {
                    Some(vlan) => div()
                        .text_xs()
                        .text_color(muted)
                        .truncate()
                        .child(nexmap_running::typed::reach_words(&document, vlan.may_reach.as_ref()))
                        .into_any_element(),
                    None => field(Field::SubnetReach, window, cx),
                };
                let cells = [
                    field(Field::SubnetRange, window, cx),
                    field(Field::SubnetName, window, cx),
                    field(Field::SubnetGateway, window, cx),
                    field(Field::SubnetVlan, window, cx),
                    used.unwrap_or_else(|| div().into_any_element()),
                    reach,
                    field(Field::SubnetNotes, window, cx),
                ];
                div()
                    .id(ElementId::Name(format!("subnet-{}", s.id).into()))
                    .flex()
                    .items_center()
                    .min_h(px(34.))
                    .px_3()
                    .border_b_1()
                    .border_color(edge)
                    .when(marked.as_ref() == Some(&s.id), |el| el.bg(spark.opacity(0.08)))
                    .children(cells.into_iter().zip(COLUMNS).map(|(c, col)| cell(col.share).child(c)))
                    .when(document.subnets.at(0).is_some_and(|first| first.id == s.id), |el| {
                        el.relative().child(crate::tour::mark("first-subnet"))
                    })
                    .child(
                        icon_button(
                            ElementId::Name(format!("drop-{}", s.id).into()),
                            Icon::Close,
                            "Remove this subnet",
                        )
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit("Remove subnet", cx, |document| {
                                document.subnets.remove(gone.as_str());
                            });
                        })),
                    )
            })
            .collect();
        let assign = Button::new("assign").outline().small().label("Assign addresses").on_click(cx.listener(
            |this, _, window, cx| {
                this.canvas.focus_handle(cx).focus(window, cx);
                window.dispatch_action(Box::new(crate::editor::AssignAddresses), cx);
            },
        ));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(bar(cx).child(add("add", cx)).child(assign).child(calculator("calculate", cx)))
            .child(self.table_head(&COLUMNS, false, cx).pr(px(32.)))
            .child(div().id("subnets").flex_1().min_h_0().overflow_y_scroll().children(rows))
            .into_any_element()
    }

    pub(super) fn vlans(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        const COLUMNS: [Column; 5] = [
            column("Number", 0.6),
            column("Name", 1.3),
            column("Used by", 0.9),
            column("May reach", 1.6),
            column("Notes", 1.6),
        ];
        let document = self.session.read(cx).document().clone();
        let add = |cx: &mut Context<Self>| {
            Button::new("add-vlan").outline().small().icon(icon(Icon::Plus)).label("Add a VLAN").on_click(
                cx.listener(|this, _, _, cx| {
                    this.edit("Add VLAN", cx, |document| {
                        // The next round ten, as people number them.
                        let taken: Vec<i64> = document.vlans.iter().map(|v| v.vlan_id).collect();
                        let free = (1..=409).map(|n| n * 10).chain(1..=4094).find(|n| !taken.contains(n));
                        if let Some(number) = free {
                            document.vlans.insert(Vlan::new(number, format!("VLAN {number}")));
                        }
                    });
                }),
            )
        };
        if document.vlans.is_empty() {
            return nothing(
                Scene::NoMatches,
                "No VLANs yet",
                "Name the VLANs your network uses, then switch them on for each link in the inspector.",
                Some(add(cx).into_any_element()),
                cx,
            );
        }
        let mut links: HashMap<u16, usize> = HashMap::new();
        for link in document.links.iter() {
            for vlan in parse_vlan_list(link.vlan.as_deref().unwrap_or_default(), &Default::default()) {
                *links.entry(vlan).or_default() += 1;
            }
        }
        let mut ports: HashMap<u16, usize> = HashMap::new();
        for vlan in document.devices.iter().flat_map(|d| &d.interfaces).filter_map(|i| i.vlan) {
            *ports.entry(vlan).or_default() += 1;
        }
        let dark = cx.theme().is_dark();
        let (edge, muted) = (row_edge(cx), cx.theme().muted_foreground);
        let mark = crate::theme::Signal::of(cx).spark.opacity(0.08);
        let marked = self.tables.marked.clone().map(|(id, _)| id);
        let rows: Vec<Div> = document
            .vlans
            .iter()
            .map(|v| {
                let number = u16::try_from(v.vlan_id).unwrap_or_default();
                let session = self.session.clone();
                let mut field =
                    |f: Field, window: &mut Window, cx: &mut App| self.typed_cell(f, &v.id, window, cx);
                let count = |n: usize, one: &str| match n {
                    0 => None,
                    1 => Some(format!("1 {one}")),
                    n => Some(format!("{n} {one}s")),
                };
                let used: Vec<String> = [
                    count(links.get(&number).copied().unwrap_or(0), "link"),
                    count(ports.get(&number).copied().unwrap_or(0), "port"),
                ]
                .into_iter()
                .flatten()
                .collect();
                let used = if used.is_empty() { "Nothing yet".to_owned() } else { used.join(", ") };
                let (id, gone) = (v.id.clone(), v.id.clone());
                let swatch = Button::new(ElementId::Name(format!("colour-{}", v.id).into()))
                    .outline()
                    .xsmall()
                    .accessibility_label("Colour")
                    .tooltip("Colour")
                    .child(div().size(px(10.)).rounded(px(2.)).bg(vlan_ink(&document, number).on(dark)))
                    .dropdown_menu(move |menu, _, _| {
                        CHOICES.iter().fold(menu, |menu, (name, hex)| {
                            let (session, id) = (session.clone(), id.clone());
                            menu.item(PopupMenuItem::new(*name).on_click(move |_, _, cx| {
                                session.update(cx, |session, cx| {
                                    session.edit("VLAN colour", cx, |document| {
                                        document.vlans.update(id.as_str(), |v| {
                                            v.color = Some((*hex).to_owned());
                                        });
                                    })
                                });
                            }))
                        })
                    });
                let selector = format!("vlan-number-{}", v.name);
                let cells = [
                    div()
                        .debug_selector(move || selector)
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(swatch)
                        .child(div().flex_1().min_w_0().child(field(Field::VlanNumber, window, cx)))
                        .into_any_element(),
                    field(Field::VlanName, window, cx),
                    div().text_xs().text_color(muted).child(used).into_any_element(),
                    field(Field::VlanReach, window, cx),
                    field(Field::VlanNotes, window, cx),
                ];
                let row = div()
                    .id(ElementId::Name(format!("vlan-{}", v.id).into()))
                    .flex()
                    .items_center()
                    .min_h(px(34.))
                    .px_3()
                    .when(marked.as_ref() == Some(&v.id), |el| el.bg(mark))
                    .children(cells.into_iter().zip(COLUMNS).map(|(c, col)| cell(col.share).child(c)))
                    .child(
                        icon_button(
                            ElementId::Name(format!("drop-{}", v.id).into()),
                            Icon::Close,
                            "Remove this VLAN",
                        )
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit("Remove VLAN", cx, |document| {
                                document.vlans.remove(gone.as_str());
                            });
                        })),
                    );
                let left_behind = self.left_behind(&document, v, number, cx);
                div().border_b_1().border_color(edge).child(row).children(left_behind)
            })
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(bar(cx).child(add(cx)))
            .child(self.table_head(&COLUMNS, false, cx).pr(px(32.)))
            .child(div().id("vlan-rows").flex_1().min_h_0().overflow_y_scroll().children(rows))
            .into_any_element()
    }
}

impl Panel {
    /// Below a VLAN that got another number: what still says the old one, and whether it is to go
    /// along. Nothing waits for the answer.
    fn left_behind(&self, document: &Document, vlan: &Vlan, now: u16, cx: &mut Context<Self>) -> Option<Div> {
        let was = *self.session.read(cx).renumbered.get(&vlan.id)?;
        if was == now {
            return None;
        }
        let still = still_on(document, was).words(was)?;
        let other = document.vlans.iter().find(|v| v.id != vlan.id && v.vlan_id == i64::from(was));
        let words = match other {
            // Nobody can tell which of the two they meant.
            Some(other) => format!("{still}, which is the number of {} too.", other.name),
            None => format!("{still}."),
        };
        let id = vlan.id.clone();
        let is_free = other.is_none();
        Some(
            div()
                .debug_selector(|| "vlan-left-behind".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px_3()
                .pb_2()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(div().id("vlan-still").role(Role::Status).aria_label(words.clone()).child(words))
                .when(is_free, |el| {
                    el.child(
                        Button::new(ElementId::Name(format!("vlan-along-{}", vlan.id).into()))
                            .debug_selector(|| "vlan-along".into())
                            .outline()
                            .xsmall()
                            .label("Take them along")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.edit("Take the VLAN along", cx, |d| take_along(d, was, now));
                            })),
                    )
                })
                .child(
                    Button::new(ElementId::Name(format!("vlan-leave-{}", vlan.id).into()))
                        .debug_selector(|| "vlan-leave".into())
                        .ghost()
                        .xsmall()
                        .label(if is_free { "Leave them" } else { "All right" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.session.update(cx, |session, cx| {
                                session.renumbered.remove(&id);
                                cx.notify();
                            });
                        })),
                ),
        )
    }
}

fn cell(share: f32) -> Div {
    let mut cell = div().min_w_0().pr_3();
    cell.style().flex_grow = Some(share);
    cell.style().flex_shrink = Some(1.);
    cell.style().flex_basis = Some(relative(0.).into());
    cell
}

/// A count that fits a table, such as the size of an IPv6 range.
fn short(n: u128) -> String {
    if n < 1_000_000 { n.to_string() } else { format!("10^{}", n.ilog10()) }
}

/// How full each subnet is. An address counts in the smallest range that holds it.
fn usage(document: &Document) -> HashMap<Id, SubnetUsage> {
    let ranges: Vec<(&Subnet, Cidr)> =
        document.subnets.iter().filter_map(|s| Some((s, Cidr::parse(&s.cidr)?))).collect();
    let index: CidrIndex<&Id> = ranges.iter().map(|(s, c)| (*c, &s.id)).collect();
    let mut held: HashMap<&Id, Vec<IpAddr>> = HashMap::new();
    for ip in address::used(document) {
        if let Some((_, id)) = index.best(ip) {
            held.entry(id).or_default().push(ip);
        }
    }
    ranges
        .into_iter()
        .map(|(s, cidr)| {
            let gateway = s.gateway.as_deref().and_then(parse_host);
            (s.id.clone(), cidr.usage(held.remove(&s.id).unwrap_or_default(), gateway))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Ordering, natural};

    #[test]
    fn names_sort_the_way_people_count() {
        let mut names = vec!["SW-10", "", "sw-2", "AP-1", "SW-1"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["AP-1", "SW-1", "sw-2", "SW-10", ""]);
        assert_eq!(natural("10.0.0.9", "10.0.0.10"), Ordering::Less);
    }
}
