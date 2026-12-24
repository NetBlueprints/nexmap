//! The design as tables: devices, links, subnets and VLANs.

use std::{cmp::Ordering, collections::HashMap, net::IpAddr, ops::Range};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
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
use nexmap_plan::{address, colour::parse_vlan_list};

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

/// The revision, whether these are links, the filter, and the sorted column.
type Rows = (u64, bool, String, Option<(usize, bool)>);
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
    /// A subnet or VLAN to point out, after jumping here from a check.
    pub marked: Option<Id>,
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

fn some(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default()
}

fn device_value(d: &Device, column: usize) -> &str {
    match column {
        0 => display_name(d),
        1 => art(&d.device_type).label(),
        2 => some(&d.management_ip),
        3 => some(&d.role),
        4 => some(&d.vendor),
        5 => some(&d.model),
        6 => some(&d.location),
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
    fn table_rows(&mut self, links: bool, cx: &App) -> usize {
        let session = self.session.read(cx);
        let filter = self.filter.read(cx).value().to_lowercase();
        let revision = session.editor().revision();
        let dragging = !self.canvas.read(cx).at_rest();
        let key = (revision, links, filter, self.tables.sort);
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
        self.tables.rows = if links {
            let mut rows: Vec<&Link> = document
                .links
                .iter()
                .filter(|l| hit(&mut (0..LINKS.len()).map(|c| link_value(document, l, c))))
                .collect();
            if let Some((c, down)) = self.tables.sort {
                rows.sort_by(|a, b| order(link_value(document, a, c), link_value(document, b, c), down));
            }
            rows.into_iter().map(|l| l.id.clone()).collect()
        } else {
            let mut rows: Vec<&Device> = document
                .devices
                .iter()
                .filter(|d| hit(&mut (0..INVENTORY.len()).map(|c| device_value(d, c))))
                .collect();
            if let Some((c, down)) = self.tables.sort {
                rows.sort_by(|a, b| order(device_value(a, c), device_value(b, c), down));
            }
            rows.into_iter().map(|d| d.id.clone()).collect()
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
                                this.reveal(id.clone().into_iter().collect(), cx);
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
                                        this.reveal(id.into_iter().collect(), cx);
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
        let count = self.table_rows(false, cx);
        if count == 0 {
            return self.no_match(cx);
        }
        self.table(
            &INVENTORY,
            count,
            |_, id, document, cx| {
                let d = document.devices.get(id.as_str())?;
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
                    text(6).into_any_element(),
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
        let count = self.table_rows(true, cx);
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
        const COLUMNS: [Column; 6] = [
            column("Range", 1.2),
            column("Name", 1.2),
            column("Gateway", 1.1),
            column("VLAN", 0.5),
            column("In use", 1.4),
            column("Notes", 1.4),
        ];
        let document = self.session.read(cx).document().clone();
        let add = |id: &'static str, cx: &mut Context<Self>| {
            Button::new(id).outline().small().icon(icon(Icon::Plus)).label("Add a subnet").on_click(
                cx.listener(|this, _, _, cx| {
                    this.edit("Add subnet", cx, |document| {
                        let range = address::next_free_subnet(document)
                            .map_or_else(|| "10.0.0.0/24".to_owned(), |c| c.to_string());
                        document.subnets.insert(Subnet::new(range));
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
        let marked = self.tables.marked.clone();
        let (spark, edge) = (crate::theme::Signal::of(cx).spark, row_edge(cx));
        let (track, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let rows: Vec<Stateful<Div>> = document
            .subnets
            .iter()
            .map(|s| {
                // The text of a cell lines up with its heading, not its edge.
                let field = |f: Field, window: &mut Window, cx: &mut App| {
                    let cell = fields::cell(&self.session, f, &s.id, window, cx);
                    div().ml(px(-5.)).child(cell).into_any_element()
                };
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
                let cells = [
                    field(Field::SubnetRange, window, cx),
                    field(Field::SubnetName, window, cx),
                    field(Field::SubnetGateway, window, cx),
                    field(Field::SubnetVlan, window, cx),
                    used.unwrap_or_else(|| div().into_any_element()),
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
        const COLUMNS: [Column; 4] =
            [column("Number", 0.6), column("Name", 1.5), column("Used by", 1.), column("Notes", 2.)];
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
        let marked = self.tables.marked.clone();
        let rows: Vec<Stateful<Div>> = document
            .vlans
            .iter()
            .map(|v| {
                let number = u16::try_from(v.vlan_id).unwrap_or_default();
                let field = |f: Field, window: &mut Window, cx: &mut App| {
                    let cell = fields::cell(&self.session, f, &v.id, window, cx);
                    div().ml(px(-5.)).child(cell).into_any_element()
                };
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
                let (session, id, gone) = (self.session.clone(), v.id.clone(), v.id.clone());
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
                let cells = [
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(swatch)
                        .child(div().flex_1().min_w_0().child(field(Field::VlanNumber, window, cx)))
                        .into_any_element(),
                    field(Field::VlanName, window, cx),
                    div().text_xs().text_color(muted).child(used).into_any_element(),
                    field(Field::VlanNotes, window, cx),
                ];
                div()
                    .id(ElementId::Name(format!("vlan-{}", v.id).into()))
                    .flex()
                    .items_center()
                    .min_h(px(34.))
                    .px_3()
                    .border_b_1()
                    .border_color(edge)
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
                    )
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
    let ports = document.devices.iter().flat_map(|d| d.interfaces.iter().filter_map(|i| i.ip.as_deref()));
    let devices = document.devices.iter().filter_map(|d| d.management_ip.as_deref());
    for ip in devices.chain(ports).filter_map(parse_host) {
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
