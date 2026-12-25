//! The design as text: every device in reading order with what it is joined to.
//! For screen readers, and for reading a large design at a glance.

use std::{collections::HashSet, ops::Range, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{
    graph::Graph,
    topology::{display_name, is_parked},
};
use nexmap_model::{Device, Document, Id, Link};

use crate::{
    assets::icon,
    editor::{described, device_icon},
    home::pieces::{icon_button, nothing, quiet, scrolls},
    overlay::{self, Dismissed},
    theme::MONO,
    ui::eyebrow,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// The name of a part, with how many things are in it.
    Heading(SharedString, usize),
    /// A device: its name, and what else is known about it.
    Device { id: Id, icon: Icon, name: SharedString, about: SharedString },
    /// Something in a list that is not a device, such as a subnet.
    Item { name: SharedString, about: SharedString },
    /// One link of the device above.
    Link(SharedString),
}

impl Line {
    /// The words of the line, as they are read out.
    pub fn text(&self) -> String {
        match self {
            Self::Heading(name, count) => format!("{name}, {count}"),
            Self::Device { name, about, .. } | Self::Item { name, about } if about.is_empty() => {
                name.to_string()
            }
            Self::Device { name, about, .. } | Self::Item { name, about } => format!("{name}: {about}"),
            Self::Link(text) => text.to_string(),
        }
    }
}

/// The whole design as lines.
pub fn outline(document: &Document) -> Vec<Line> {
    let graph = Graph::new(document);
    let mut order: Vec<(usize, &Device)> = graph.devices().iter().copied().enumerate().collect();
    // In rows from the top, as people read a diagram.
    let row = |d: &Device| ((d.y + d.height / 2.) / 60.).round();
    order.sort_by(|(_, a), (_, b)| row(a).total_cmp(&row(b)).then(a.x.total_cmp(&b.x)));
    // A design that is only racks has no diagram for its gear to be missing from.
    let only_racks = !document.is_drawn() && !document.racks.is_empty();
    let (waiting, drawn): (Vec<_>, Vec<_>) =
        order.into_iter().partition(|(_, d)| is_parked(d) && !only_racks);

    let mut lines = Vec::new();
    for (name, devices) in [("Devices", drawn), ("Not on the diagram", waiting)] {
        if devices.is_empty() && name != "Devices" {
            continue;
        }
        lines.push(Line::Heading(name.into(), devices.len()));
        for (at, device) in devices {
            lines.push(Line::Device {
                id: device.id.clone(),
                icon: device_icon(&device.device_type),
                name: display_name(device).to_owned().into(),
                about: about(document, device).into(),
            });
            if graph.edges(at).is_empty() && !only_racks {
                lines.push(Line::Link("No links".into()));
            }
            for edge in graph.edges(at) {
                let (link, far) = (graph.links()[edge.link], graph.devices()[edge.to]);
                lines.push(Line::Link(joined(link, device, far).into()));
            }
        }
    }
    let known = |t: &Option<String>| t.clone().filter(|t| !t.trim().is_empty());
    let item =
        |name: String, about: Vec<String>| Line::Item { name: name.into(), about: about.join(", ").into() };
    if !document.subnets.is_empty() {
        lines.push(Line::Heading("Subnets".into(), document.subnets.len()));
        lines.extend(document.subnets.iter().map(|s| {
            let gateway = known(&s.gateway).map(|g| format!("gateway {g}"));
            let vlan = s.vlan_id.map(|v| format!("VLAN {v}"));
            item(s.cidr.clone(), known(&s.name).into_iter().chain(gateway).chain(vlan).collect())
        }));
    }
    if !document.vlans.is_empty() {
        lines.push(Line::Heading("VLANs".into(), document.vlans.len()));
        lines
            .extend(document.vlans.iter().map(|v| item(format!("VLAN {}", v.vlan_id), vec![v.name.clone()])));
    }
    if !document.racks.is_empty() {
        let mut held: std::collections::HashMap<&Id, usize> = Default::default();
        for rack in document.devices.iter().filter_map(|d| d.rack_id.as_ref()) {
            *held.entry(rack).or_default() += 1;
        }
        lines.push(Line::Heading("Racks".into(), document.racks.len()));
        lines.extend(document.racks.iter().map(|r| {
            let gear = held.get(&r.id).copied().unwrap_or(0);
            item(r.name.clone(), vec![format!("{}U", r.ru_height), count(gear, "device")])
        }));
    }
    lines
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn about(document: &Document, d: &Device) -> String {
    let place = d.location_id.as_ref().and_then(|id| document.locations.get(id.as_str()));
    let place = place.map(|l| l.name.clone()).or_else(|| d.location.clone());
    let gear = [d.vendor.as_deref(), d.model.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let kind = described(d);
    [Some(kind), d.role.clone(), d.management_ip.clone(), Some(gear), place.map(|p| format!("in {p}"))]
        .into_iter()
        .flatten()
        .filter(|t| !t.trim().is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// One link, seen from `from`: "to SW-1, Gi0/1 to Gi1/0/2, 1G, VLAN 10".
fn joined(link: &Link, from: &Device, to: &Device) -> String {
    let outward = link.source_id == from.id;
    let port = |device: &Device, id: &Option<Id>, typed: &Option<String>| {
        let own = id.as_ref().and_then(|id| device.interfaces.iter().find(|p| p.id == *id));
        own.map(|p| p.name.clone()).or_else(|| typed.clone()).filter(|p| !p.trim().is_empty())
    };
    let (here, there) = if outward {
        ((&link.source_iface_id, &link.source_interface), (&link.target_iface_id, &link.target_interface))
    } else {
        ((&link.target_iface_id, &link.target_interface), (&link.source_iface_id, &link.source_interface))
    };
    let ports = match (port(from, here.0, here.1), port(to, there.0, there.1)) {
        (Some(a), Some(b)) => Some(format!("{a} to {b}")),
        (Some(a), None) => Some(format!("from {a}")),
        (None, Some(b)) => Some(format!("into {b}")),
        (None, None) => None,
    };
    let vlan = link.vlan.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(|v| {
        let several = v.contains([',', '-']);
        format!("{} {}", if several { "VLANs" } else { "VLAN" }, v.replace(',', ", ").replace(",  ", ", "))
    });
    let known = |t: &Option<String>| t.clone().filter(|t| !t.trim().is_empty());
    let parts = [ports, known(&link.name), known(&link.link_type), known(&link.bandwidth), vlan];
    let mut text = format!("to {}", display_name(to));
    for part in parts.into_iter().flatten() {
        text.push_str(", ");
        text.push_str(&part);
    }
    text
}

/// The outline as plain text, for pasting somewhere else.
pub fn to_text(title: &str, lines: &[Line]) -> String {
    let mut out = format!("{title}\n");
    for line in lines {
        match line {
            Line::Heading(..) => out.push_str(&format!("\n{}\n", line.text())),
            Line::Device { .. } | Line::Item { .. } => out.push_str(&format!("- {}\n", line.text())),
            Line::Link(_) => out.push_str(&format!("    {}\n", line.text())),
        }
    }
    out
}

pub enum OutlineEvent {
    /// Show this device on the diagram.
    Show(Id),
}

pub struct OutlineView {
    title: SharedString,
    summary: SharedString,
    lines: Rc<Vec<Line>>,
    shown: Rc<Vec<usize>>,
    search: Entity<InputState>,
    copied: bool,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _typing: Subscription,
}

impl EventEmitter<Dismissed> for OutlineView {}
impl EventEmitter<OutlineEvent> for OutlineView {}

impl Focusable for OutlineView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

impl OutlineView {
    pub fn new(document: &Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Filter by name, address or port"));
        let typing = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter(cx);
            }
        });
        let lines = outline(document);
        Self {
            title: document.project.name.clone().into(),
            summary: [
                count(document.devices.len(), "device"),
                count(document.links.len(), "link"),
                count(document.subnets.len(), "subnet"),
            ]
            .join(" · ")
            .into(),
            shown: Rc::new((0..lines.len()).collect()),
            lines: Rc::new(lines),
            search,
            copied: false,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            _typing: typing,
        }
    }

    /// Keeps the devices that match, with their links, and the links that match, with
    /// their device.
    fn filter(&mut self, cx: &mut Context<Self>) {
        let typed = self.search.read(cx).value().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        let mut shown = HashSet::new();
        let (mut heading, mut above, mut whole) = (None, None, false);
        for (i, line) in self.lines.iter().enumerate() {
            let text = line.text().to_lowercase();
            let hit = words.iter().all(|w| text.contains(w));
            match line {
                Line::Heading(..) => heading = Some(i),
                Line::Link(_) if !(hit || whole) => {}
                Line::Link(_) => shown.extend([heading, above, Some(i)].into_iter().flatten()),
                _ => {
                    (above, whole) = (Some(i), hit);
                    if hit {
                        shown.extend([heading, Some(i)].into_iter().flatten());
                    }
                }
            }
        }
        let mut shown: Vec<usize> =
            if words.is_empty() { (0..self.lines.len()).collect() } else { shown.into_iter().collect() };
        shown.sort_unstable();
        self.shown = Rc::new(shown);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(to_text(&self.title, &self.lines)));
        self.copied = true;
        cx.notify();
    }

    fn render_line(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(line) = self.lines.get(i) else { return div().into_any_element() };
        let (muted, hover, ring) = (cx.theme().muted_foreground, cx.theme().muted, cx.theme().ring);
        let row = div()
            .id(i)
            .role(gpui_kit::Role::ListItem)
            .aria_label(line.text())
            .w_full()
            .h(px(28.))
            .px_6()
            .flex()
            .items_center()
            .gap_2p5()
            .border_1()
            .border_color(hover.opacity(0.));
        match line {
            Line::Heading(name, count) => row
                .role(gpui_kit::Role::Heading)
                .child(eyebrow(name.clone(), cx))
                .child(div().font_family(MONO).text_size(px(10.5)).text_color(muted).child(count.to_string()))
                .child(div().flex_1().h(px(1.)).bg(cx.theme().border))
                .into_any_element(),
            Line::Device { id, icon: glyph, name, about } => {
                let id = id.clone();
                row.debug_selector(move || format!("outline-{i}"))
                    .role(gpui_kit::Role::Button)
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(|el| el.bg(hover))
                    .focus_visible(|el| el.border_color(ring))
                    .child(icon(*glyph).size(px(15.)).flex_none().text_color(muted))
                    .child(
                        div()
                            .flex_none()
                            .max_w(relative(0.4))
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name.clone()),
                    )
                    .child(quiet(about.clone(), cx).min_w_0().truncate())
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(OutlineEvent::Show(id.clone()))))
                    .into_any_element()
            }
            Line::Item { name, about } => row
                .pl(px(49.))
                .child(div().flex_none().font_family(MONO).text_xs().child(name.clone()))
                .child(quiet(about.clone(), cx).min_w_0().truncate())
                .into_any_element(),
            Line::Link(text) => row
                .pl(px(49.))
                .text_xs()
                .text_color(muted)
                .child(icon(Icon::ArrowRight).size(px(11.)).flex_none())
                .child(div().min_w_0().truncate().child(text.clone()))
                .into_any_element(),
        }
    }
}

impl Render for OutlineView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let head = div()
            .flex_none()
            .h(px(64.))
            .pl_6()
            .pr_4()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("outline-title")
                            .role(gpui_kit::Role::Heading)
                            .aria_label("Topology outline")
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(self.title.clone()),
                    )
                    .child(quiet(self.summary.clone(), cx)),
            )
            .child(
                Button::new("outline-copy")
                    .outline()
                    .small()
                    .icon(icon(if self.copied { Icon::Check } else { Icon::Copy }))
                    .label(if self.copied { "Copied" } else { "Copy as text" })
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
            .child(
                icon_button("outline-close", Icon::Close, "Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let body = if self.shown.is_empty() {
            nothing(
                nexmap_art::Scene::NoMatches,
                "Nothing here matches that",
                "Try part of a name, an address or a port.",
                cx,
            )
            .size_full()
            .into_any_element()
        } else {
            let shown = self.shown.clone();
            let list = uniform_list(
                "outline-lines",
                shown.len(),
                cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
                    range.filter_map(|i| shown.get(i)).map(|i| this.render_line(*i, cx)).collect()
                }),
            );
            scrolls(list, &self.scroll).into_any_element()
        };
        let card = overlay::card("outline", "Topology outline", cx)
            .w(px(760.))
            .h(px(680.))
            .flex()
            .flex_col()
            .child(head)
            .child(div().flex_none().px_6().py_3().border_b_1().border_color(border).child(
                Input::new(&self.search).cleanable(true).aria_label("Filter the outline").prefix(
                    div().text_color(cx.theme().muted_foreground).child(icon(Icon::Search).size(px(14.))),
                ),
            ))
            .child(div().flex_1().min_h_0().py_2().map(|el| el.child(body)));
        overlay::veil("outline", card, &self.focus, cx)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use nexmap_model::{Device, DeviceType, Document, Interface, Link};

    use super::{outline, to_text};

    #[test]
    fn gear_in_a_rack_design_is_not_missing_from_a_diagram() {
        let room = &nexmap_rack::rooms::ROOMS[0];
        let text = to_text("Lab", &outline(&room.document(Default::default())));
        assert!(text.contains("Devices, 5") && text.contains("Racks, 1"), "{text}");
        assert!(!text.contains("Not on the diagram") && !text.contains("No links"));
    }

    #[test]
    fn a_link_is_told_from_both_of_its_ends() {
        let mut document = Document::new("Harbour");
        let layer = document.layers.at(0).unwrap().id.clone();
        let device = |id: &str, kind: DeviceType, y: f64| {
            let port = Interface { id: format!("{id}-port").into(), ..Interface::new(format!("{id}0/1")) };
            let interfaces = vec![port];
            Device { id: id.into(), name: id.into(), interfaces, ..Device::new(kind, 0., y, layer.clone()) }
        };
        document.devices.insert(device("SW", DeviceType::Switch, 200.));
        document.devices.insert(Device {
            management_ip: Some("192.0.2.1".into()),
            role: Some("edge router".into()),
            ..device("R", DeviceType::Router, 0.)
        });
        document.devices.insert(device("PC", DeviceType::EndUser, 400.));
        let mut link = Link::new("R".into(), "SW".into(), layer.clone());
        link.source_iface_id = Some("R-port".into());
        link.target_iface_id = Some("SW-port".into());
        link.vlan = Some("10,20".into());
        link.bandwidth = Some("1G".into());
        document.links.insert(link);

        let text = to_text("Harbour", &outline(&document));
        let expected = "Harbour\n\nDevices, 3\n\
            - R: Router, edge router, 192.0.2.1\n    to SW, R0/1 to SW0/1, 1G, VLANs 10, 20\n\
            - SW: Switch\n    to R, SW0/1 to R0/1, 1G, VLANs 10, 20\n\
            - PC: Desktop\n    No links\n";
        assert_eq!(text, expected);
    }
}
