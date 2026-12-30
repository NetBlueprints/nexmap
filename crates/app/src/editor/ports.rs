//! The ports of a device: what each one is, where it is, and where it leads.

use gpui_kit::{
    component::{ActiveTheme as _, Selectable as _, Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::topology::display_name;
use nexmap_model::{Device, Document, Face, Id, Interface, Link, PortRef};
use nexmap_plan::address::suggest_port_address;
use nexmap_rack::{
    cabling::remove_dangling,
    gear::passes_through,
    schedules::device_path,
    trace::{Hop, TraceEnd, Via, Wiring, wire_panel, wired_through},
};

use super::{
    fields::{self, Field, Pick, choice, icon_button},
    inspector::{Inspector, row, word},
    spots::Spot,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::MONO,
    ui::{Tone, eyebrow},
};

/// Ports listed before the rest are behind a button.
const FEW_PORTS: usize = 6;

/// Where a device is, as far as is known, such as "HQ/28/RK001/SW01".
pub fn full_path(document: &Document, device: &Device) -> String {
    device_path(document, device).unwrap_or_else(|| {
        let rack = device.rack_id.as_ref().and_then(|r| document.racks.get(r.as_str()));
        match rack {
            Some(rack) => format!("{}/{}", rack.name, display_name(device)),
            None => display_name(device).to_owned(),
        }
    })
}

/// A port in full, such as "HQ/28/RK001/SW01/Gi1/0/13".
pub fn port_path(document: &Document, device: &Device, port: &Interface) -> String {
    format!("{}/{}", full_path(document, device), port.name)
}

type LinkEnd<'a> = (&'a Id, Option<&'a Id>);

/// A link as seen from each of its ends: that end, and the other.
fn ends_of(link: &Link) -> [(LinkEnd<'_>, LinkEnd<'_>); 2] {
    let a = (&link.source_id, link.source_iface_id.as_ref());
    let b = (&link.target_id, link.target_iface_id.as_ref());
    [(a, b), (b, a)]
}

/// Where the cables lead from a port of a patch panel, such as "sw-1 Gi1/0/5".
pub fn leads_on(document: &Document, panel: &Id, port: &Id) -> Option<String> {
    let at = PortRef { device_id: panel.clone(), iface_id: port.clone() };
    let wiring = Wiring::around(document, &at);
    wiring.leads_on(&at).map(|(d, p)| format!("{} {}", display_name(d), p.name))
}

/// What has a port already, for a link that is to end there: another line of the diagram, or a
/// cable to something else. In a panel a line may end where a cable goes on.
pub fn taken_by(document: &Document, link: &Link, source: bool, port: &Id) -> Option<String> {
    let (own, far) =
        if source { (&link.source_id, &link.target_id) } else { (&link.target_id, &link.source_id) };
    let device = document.devices.get(own.as_str())?;
    let through = passes_through(&device.device_type);
    let behind = through.then(|| wired_through(device, device.interface(port.as_str())?)).flatten();
    let same = |p: &Id| p == port || behind.is_some_and(|b| b.id == *p);
    let name = |id: &Id| document.devices.get(id.as_str()).map_or("Missing", display_name);
    let others = document.links.iter().filter(|l| l.id != link.id).flat_map(ends_of);
    let mut there = others.filter(|(end, _)| end.0 == own && end.1.is_some_and(same));
    if let Some((_, (other, _))) = there.next() {
        return Some(format!("the line to {}", name(other)));
    }
    let at = |p: &Id| PortRef { device_id: own.clone(), iface_id: p.clone() };
    let wiring = Wiring::around(document, &at(port));
    let ends: Vec<PortRef> = [Some(port), behind.map(|b| &b.id)]
        .into_iter()
        .flatten()
        .filter_map(|p| wiring.trace(&at(p)).hops.into_iter().skip(1).last())
        .map(|hop| hop.port)
        .collect();
    let free = if through { ends.len() < 2 } else { ends.is_empty() };
    if free || ends.iter().any(|e| e.device_id == *far) {
        return None;
    }
    Some(format!("a cable to {}", name(&ends.first()?.device_id)))
}

/// Wires a port through to another on the same device, or to nothing. Whatever
/// either was wired to before is left free.
fn couple(device: &mut Device, port: &Id, partner: Option<&Id>) {
    let known = |id: &Id| device.interfaces.iter().any(|p| p.id == *id);
    if partner.is_some_and(|p| p == port || !known(p)) || !known(port) {
        return;
    }
    for p in &mut device.interfaces {
        if p.id == *port {
            p.through_to = partner.cloned();
        } else if Some(&p.id) == partner {
            p.through_to = Some(port.clone());
        } else if p.through_to.as_ref().is_some_and(|t| t == port || Some(t) == partner) {
            p.through_to = None;
        }
    }
}

/// Takes a port away. Cables in it go too, and links keep only its name.
fn remove_port(document: &mut Document, device: &Id, port: &Id) {
    document.devices.update(device.as_str(), |d| {
        couple(d, port, None);
        d.interfaces.retain(|p| p.id != *port);
    });
    let used: Vec<Id> = document.links.iter().filter(|l| l.touches(device)).map(|l| l.id.clone()).collect();
    for link in used {
        document.links.update(link.as_str(), |l| {
            if l.source_id == *device && l.source_iface_id.as_ref() == Some(port) {
                l.source_iface_id = None;
            }
            if l.target_id == *device && l.target_iface_id.as_ref() == Some(port) {
                l.target_iface_id = None;
            }
        });
    }
    let end = PortRef { device_id: device.clone(), iface_id: port.clone() };
    if document.rack_cables.iter().any(|c| c.a_end == end || c.b_end == end) {
        remove_dangling(document);
    }
}

/// The whole run through a port, from one end to the other.
struct Run {
    hops: Vec<Hop>,
    cables: usize,
    /// Why it is not complete.
    broken: Option<TraceEnd>,
}

fn run(document: &Document, device: &Device, port: &Interface) -> Option<Run> {
    let wiring = Wiring::new(document);
    let at = |id: &Id| PortRef { device_id: device.id.clone(), iface_id: id.clone() };
    let onward = wiring.trace(&at(&port.id));
    // A panel port has more of the run behind it.
    let behind = passes_through(&device.device_type)
        .then(|| wired_through(device, port))
        .flatten()
        .map(|partner| wiring.trace(&at(&partner.id)));
    let cables = onward.cables().count() + behind.as_ref().map_or(0, |t| t.cables().count());
    if cables == 0 {
        return None;
    }
    let ends = [Some(onward.end), behind.as_ref().map(|t| t.end)];
    let broken = ends.into_iter().flatten().find(|e| *e != TraceEnd::Reached);
    let mut hops: Vec<Hop> = Vec::new();
    // Read backwards, a hop is reached the way the one before it was.
    if let Some(back) = behind {
        let vias: Vec<Via> = back.hops.iter().map(|h| h.via.clone()).collect();
        for (i, hop) in back.hops.into_iter().enumerate().rev() {
            hops.push(Hop { port: hop.port, via: vias.get(i + 1).cloned().unwrap_or(Via::Start) });
        }
    }
    let through = !hops.is_empty();
    hops.extend(onward.hops.into_iter().enumerate().map(|(i, mut hop)| {
        if i == 0 && through {
            hop.via = Via::Panel;
        }
        hop
    }));
    Some(Run { hops, cables, broken })
}

impl Inspector {
    pub(super) fn ports(&self, device: &Device, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = device.id.clone();
        let count = device.interfaces.len();
        // One that is open is always shown.
        let open = self.port.as_ref().and_then(|p| device.interfaces.iter().position(|i| i.id == *p));
        let all = self.all_ports || open.is_some_and(|i| i >= FEW_PORTS);
        let shown = if all { count } else { count.min(FEW_PORTS) };
        let muted = cx.theme().muted_foreground;
        let add = {
            let (session, id) = (self.session.clone(), id.clone());
            icon_button("add-port", Icon::Plus, "Add a port").xsmall().on_click(move |_, _, cx| {
                session.update(cx, |session, cx| {
                    session.edit("Add port", cx, |document| {
                        document.devices.update(id.as_str(), |d| {
                            let n = d.interfaces.len() + 1;
                            d.interfaces.push(Interface::new(format!("Port {n}")));
                        });
                    })
                });
            })
        };
        let head = |text: &'static str, width: Option<f32>| {
            div()
                .map(|el| match width {
                    Some(width) => el.w(px(width)).flex_none(),
                    None => el.flex_1(),
                })
                .px_1()
                .child(eyebrow(text, cx))
        };
        let mut body = Vec::new();
        if count == 0 {
            body.push(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("No ports yet. Add them to record speeds, VLANs and addresses.")
                    .into_any_element(),
            );
        } else {
            let mut rows = vec![
                div()
                    .flex()
                    .child(head("Port", None))
                    .child(head("Speed", Some(48.)))
                    .child(head("VLAN", Some(44.)))
                    .child(div().w(px(20.)).flex_none())
                    .into_any_element(),
            ];
            for port in device.interfaces.iter().take(shown) {
                rows.push(self.port(device, port, window, cx));
            }
            body.push(div().flex().flex_col().children(rows).into_any_element());
            if count > shown {
                body.push(
                    Button::new("all-ports")
                        .outline()
                        .xsmall()
                        .label(format!("Show all {count} ports"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.all_ports = true;
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
            if passes_through(&device.device_type) {
                let (session, id) = (self.session.clone(), id);
                body.push(
                    Button::new("wire-panel")
                        .outline()
                        .xsmall()
                        .label("Wire every port through to the rear")
                        .tooltip(
                            "Joins each front port to a rear one, and adds the rear ports that are missing",
                        )
                        .on_click(move |_, _, cx| {
                            session.update(cx, |session, cx| {
                                let mut made = 0;
                                session.edit("Wire panel", cx, |document| {
                                    document.devices.update(id.as_str(), |d| made = wire_panel(d));
                                });
                                let text = match made {
                                    0 => "Every front port is wired through already.".to_owned(),
                                    1 => "One port was wired through to the rear.".to_owned(),
                                    n => format!("{n} ports were wired through to the rear."),
                                };
                                match made {
                                    0 => session.remark(text, cx),
                                    _ => session.notice(text, cx),
                                }
                            });
                        })
                        .into_any_element(),
                );
            }
        }
        body.insert(
            0,
            Button::new("edit-ports")
                .debug_selector(|| "edit-ports".into())
                .outline()
                .small()
                .icon(icon(Icon::Port))
                .label("Ports and parts")
                .tooltip("Its front and back, with supplies, cards and ports to add, move and change")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(super::inspector::InspectorEvent::EditPorts)))
                .into_any_element(),
        );
        self.section("Ports", Some(add.into_any_element()), |_| body, cx)
    }

    fn port(
        &self,
        device: &Device,
        port: &Interface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = &device.id;
        let open = self.port.as_ref() == Some(&port.id);
        let marked = self.spot == Some(Spot::Port(port.id.clone()));
        let cell = |field: Field, window: &mut Window, cx: &mut App| {
            let cell = fields::cell(&self.session, field.clone(), id, window, cx);
            self.pointed_out(&Spot::Field(field), &cell.focus_handle(cx), cell.into_any_element(), window, cx)
        };
        let toggled = port.id.clone();
        let toggle = icon_button(
            ElementId::Name(format!("port-{}", port.id).into()),
            if open { Icon::ChevronDown } else { Icon::ChevronRight },
            if open { "Hide its details" } else { "Show its details" },
        )
        .xsmall()
        .selected(open)
        .toggled(open)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.port = (this.port.as_ref() != Some(&toggled)).then(|| toggled.clone());
            cx.notify();
        }));
        let width = |w: f32| div().w(px(w)).flex_none();
        let line = div()
            .flex()
            .items_center()
            .child(div().flex_1().min_w_0().child(cell(Field::PortName(port.id.clone()), window, cx)))
            .child(width(48.).child(cell(Field::PortSpeed(port.id.clone()), window, cx)))
            .child(width(44.).child(cell(Field::PortVlan(port.id.clone()), window, cx)))
            .child(toggle);
        let address = cell(Field::PortAddress(port.id.clone()), window, cx);
        let el = div()
            .py_0p5()
            .border_t_1()
            .border_color(cx.theme().border.opacity(0.6))
            .child(line)
            .child(address);
        let details = open.then(|| self.port_details(device, port, window, cx));
        let el = el.children(details).into_any_element();
        if marked { self.pointed_out(&Spot::Port(port.id.clone()), &self.focus, el, window, cx) } else { el }
    }

    fn port_details(
        &self,
        device: &Device,
        port: &Interface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let document = self.session.read(cx).document().clone();
        let ids = std::slice::from_ref(&device.id);
        let edit = {
            let (session, device, port) = (self.session.clone(), device.id.clone(), port.id.clone());
            move |label: &'static str, cx: &mut App, change: &dyn Fn(&mut Device, &Id)| {
                session.update(cx, |session, cx| {
                    session.edit(label, cx, |document| {
                        document.devices.update(device.as_str(), |d| change(d, &port));
                    })
                });
            }
        };
        let faces = vec![Pick::new("front", "Front"), Pick::new("rear", "Rear")];
        let face = word(port.side.as_ref().unwrap_or(&Face::Front).as_str());
        let turn = edit.clone();
        let face = choice("port-face", "Face", Some(face), faces, cx, move |key, _, cx| {
            turn("Port face", cx, &|d, port| {
                if let Some(p) = d.interfaces.iter_mut().find(|p| p.id == *port) {
                    p.side = Some(key.as_ref().into());
                }
            });
        });
        let mut out = vec![
            row()
                .child(self.field(Field::PortMedia(port.id.clone()), ids, window, cx))
                .child(face)
                .into_any_element(),
            self.field(Field::PortTagged(port.id.clone()), ids, window, cx),
        ];

        let suggest = {
            let (session, device, port) = (self.session.clone(), device.id.clone(), port.id.clone());
            Button::new("suggest-port")
                .outline()
                .xsmall()
                .label("Suggest an address")
                .tooltip("Take the next free address that suits this port")
                .on_click(move |_, _, cx| {
                    session.update(cx, |session, cx| {
                        let Some(ip) = suggest_port_address(session.document(), &device, &port) else {
                            let text =
                                "There is no subnet with a free address for this port. Look in the IP plan.";
                            return session.remark(text, cx);
                        };
                        session.edit("Port address", cx, |document| {
                            document.devices.update(device.as_str(), |d| {
                                if let Some(p) = d.interfaces.iter_mut().find(|p| p.id == port) {
                                    p.ip = Some(ip.to_string());
                                }
                            });
                        });
                    });
                })
        };
        out.push(div().flex().child(suggest).into_any_element());

        // Only panels pass a run on, but a pair made elsewhere can always be undone.
        if passes_through(&device.device_type) || port.through_to.is_some() {
            let partner = wired_through(device, port);
            let now = match (partner, &port.through_to) {
                (Some(p), _) => p.id.to_string(),
                (None, Some(_)) => "One side only".into(),
                _ => String::new(),
            };
            let mut picks = vec![Pick::new("", "Nothing")];
            picks.extend(device.interfaces.iter().filter(|p| p.id != port.id).map(|p| {
                let taken = p.through_to.as_ref().is_some_and(|t| *t != port.id);
                let name = if taken { format!("{} (wired already)", p.name) } else { p.name.clone() };
                Pick::new(p.id.to_string(), name)
            }));
            let wire = edit;
            out.push(
                choice("port-through", "Wired through to", Some(now.into()), picks, cx, move |key, _, cx| {
                    let partner = (!key.is_empty()).then(|| Id::from(key.as_ref()));
                    wire("Wire through", cx, &|d, port| couple(d, port, partner.as_ref()));
                })
                .into_any_element(),
            );
        }
        out.push(self.field(Field::PortNotes(port.id.clone()), ids, window, cx));
        out.push(self.port_run(&document, device, port, cx));

        let path = port_path(&document, device, port);
        let muted = cx.theme().muted_foreground;
        let copied = path.clone();
        out.push(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().font_family(MONO).text_xs().text_color(muted).child(path))
                .child(icon_button("copy-path", Icon::Copy, "Copy the full path").xsmall().on_click(
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        audio::play(Sound::Press, cx);
                    },
                ))
                .into_any_element(),
        );
        let (session, device, gone) = (self.session.clone(), device.id.clone(), port.id.clone());
        out.push(
            div()
                .flex()
                .child(
                    Button::new("drop-port")
                        .outline()
                        .xsmall()
                        .label("Remove this port")
                        .tooltip("Cables in it go too. Links stay, and keep its name.")
                        .on_click(move |_, _, cx| {
                            session.update(cx, |session, cx| {
                                session.edit("Remove port", cx, |document| {
                                    remove_port(document, &device, &gone);
                                })
                            });
                        }),
                )
                .into_any_element(),
        );
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .my_1()
            .pl_2p5()
            .py_1()
            .border_l_1()
            .border_color(cx.theme().border)
            .children(out)
            .into_any_element()
    }

    /// Every port the run passes, from end to end.
    fn port_run(&self, document: &Document, device: &Device, port: &Interface, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (muted, hover, ring) = (theme.muted_foreground, theme.accent, theme.ring);
        let block = div().flex().flex_col().gap_1().child(eyebrow("Where it leads", cx));
        let Some(run) = run(document, device, port) else {
            let ends = document.links.iter().flat_map(ends_of);
            let far = ends.filter(|(own, _)| own.0 == &device.id && own.1 == Some(&port.id)).map(|e| e.1);
            let text = far.filter_map(|far| Some((document.devices.get(far.0.as_str())?, far.1))).next();
            let text = match text {
                Some((far, at)) => {
                    let on = at.and_then(|at| leads_on(document, &far.id, at));
                    let on = on.map_or(String::new(), |on| format!(" From there it goes on to {on}."));
                    format!("No cable is recorded. The diagram links it to {}.{on}", display_name(far))
                }
                None => "Nothing is plugged in.".into(),
            };
            return block.child(div().text_xs().text_color(muted).child(text)).into_any_element();
        };
        let rows = run.hops.iter().enumerate().map(|(i, hop)| {
            let at = document.devices.get(hop.port.device_id.as_str());
            let own = at.and_then(|d| Some((d, d.interface(hop.port.iface_id.as_str())?)));
            let (name, port_name, path) = match own {
                Some((d, p)) => (display_name(d).to_owned(), p.name.clone(), port_path(document, d, p)),
                None => ("Missing".into(), String::new(), "This port no longer exists".into()),
            };
            let by = match &hop.via {
                Via::Start => Icon::Port,
                Via::Cable(_) => Icon::Cable,
                Via::Panel => Icon::PatchPanel,
            };
            let how = match &hop.via {
                Via::Start => "From",
                Via::Cable(_) => "By cable to",
                Via::Panel => "Through the panel to",
            };
            let here = hop.port.device_id == device.id && hop.port.iface_id == port.id;
            let (session, to) = (self.session.clone(), hop.port.device_id.clone());
            let path = SharedString::from(path);
            div()
                .id(ElementId::Name(format!("hop-{i}").into()))
                .tab_index(0)
                .role(Role::Button)
                .aria_label(format!("{how} {name} {port_name}"))
                .tooltip(move |window, cx| component::tooltip::Tooltip::new(path.clone()).build(window, cx))
                .flex()
                .items_center()
                .gap_1p5()
                .px_1()
                .h(px(22.))
                .rounded(px(3.))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .hover(|el| el.bg(hover))
                .focus_visible(|el| el.border_color(ring))
                .child(icon(by).xsmall().text_color(muted))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .when(here, |el| el.font_weight(FontWeight::SEMIBOLD))
                        .child(name),
                )
                .child(div().flex_none().font_family(MONO).text_xs().text_color(muted).child(port_name))
                .on_click(move |_, _, cx| session.update(cx, |s, cx| s.reveal(vec![to.clone()], cx)))
        });
        let (tone, end) = match run.broken {
            None if run.cables == 1 => (Tone::Good, "One cable, end to end.".to_owned()),
            None => (Tone::Good, format!("{} cables, end to end.", run.cables)),
            Some(end) => (Tone::Warning, end.explain().to_owned()),
        };
        block
            .child(div().flex().flex_col().children(rows))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .px_1()
                    .text_xs()
                    .child(div().mt(px(5.)).size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                    .child(div().min_w_0().child(end)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{
        Device, DeviceType, Document, Id, Interface, Link, Location, LocationKind, PortRef, Rack, RackCable,
    };
    use nexmap_rack::trace::Via;

    use super::{couple, leads_on, port_path, remove_port, run, taken_by};

    fn end(device: &str, port: &str) -> PortRef {
        PortRef { device_id: device.into(), iface_id: format!("{device}-{port}").into() }
    }

    /// A switch, two panels and a server, all cabled in a row.
    fn cabled() -> Document {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        let kinds = [
            ("SW01", DeviceType::Switch),
            ("PP1", DeviceType::PatchPanel),
            ("PP2", DeviceType::PatchPanel),
            ("SRV", DeviceType::Server),
        ];
        for (name, kind) in kinds {
            let mut device = Device::new(kind, 0., 0., layer.clone());
            (device.id, device.name) = (name.into(), name.into());
            for port in ["1", "2", "3"] {
                device
                    .interfaces
                    .push(Interface { id: format!("{name}-{port}").into(), ..Interface::new(port) });
            }
            if name.starts_with("PP") {
                couple(&mut device, &format!("{name}-1").into(), Some(&format!("{name}-2").into()));
            }
            document.devices.insert(device);
        }
        for (a, b) in [
            (end("SW01", "1"), end("PP1", "1")),
            (end("PP1", "2"), end("PP2", "2")),
            (end("PP2", "1"), end("SRV", "1")),
        ] {
            document.rack_cables.insert(RackCable::new(a, b, "#2563eb"));
        }
        document
    }

    #[test]
    fn a_run_is_followed_from_end_to_end_wherever_it_is_picked_up() {
        let document = cabled();
        let names = |device: &str, port: usize| {
            let d = document.devices.get(device).unwrap();
            let run = run(&document, d, &d.interfaces[port]).unwrap();
            assert_eq!((run.cables, run.broken), (3, None));
            assert!(run.hops[0].via == Via::Start && run.hops[1..].iter().all(|h| h.via != Via::Start));
            run.hops.iter().map(|h| h.port.iface_id.to_string()).collect::<Vec<_>>()
        };
        let whole = ["SW01-1", "PP1-1", "PP1-2", "PP2-2", "PP2-1", "SRV-1"];
        assert_eq!(names("SW01", 0), whole);
        assert_eq!(names("PP2", 0), whole);
        let mut back = whole;
        back.reverse();
        assert_eq!(names("PP2", 1), back);
        let sw = document.devices.get("SW01").unwrap();
        assert!(run(&document, sw, &sw.interfaces[1]).is_none());
    }

    #[test]
    fn a_port_in_use_is_said_to_be_and_a_line_to_a_panel_is_followed() {
        let mut document = cabled();
        document.rack_cables.retain(|c| c.b_end.device_id != "SRV".into());
        let layer = document.layers.at(0).unwrap().id.clone();
        let mut phone = |id: &str, port: &str| {
            let phone = Device::new(DeviceType::IpPhone, 0., 0., layer.clone());
            document.devices.insert(Device { id: id.into(), name: id.into(), ..phone });
            let link = Link::new(id.into(), "PP2".into(), layer.clone());
            let link = Link { id: format!("to-{id}").into(), target_iface_id: Some(port.into()), ..link };
            document.links.insert(link.clone());
            link
        };
        let (first, second) = (phone("P1", "PP2-1"), phone("P2", "PP2-3"));
        assert_eq!(leads_on(&document, &"PP2".into(), &"PP2-1".into()).as_deref(), Some("SW01 1"));
        let taken = |link: &Link, port: &str| taken_by(&document, link, false, &port.into());
        assert_eq!(taken(&first, "PP2-1"), None, "where its own cable goes on");
        for port in ["PP2-1", "PP2-2"] {
            assert_eq!(taken(&second, port).as_deref(), Some("the line to P1"), "{port}");
        }
        // Cables on both sides of a jack are a run of their own.
        assert_eq!(taken_by(&cabled(), &second, false, &"PP2-1".into()).as_deref(), Some("a cable to SRV"));
    }

    #[test]
    fn wiring_a_port_through_frees_whatever_it_was_wired_to() {
        let mut document = cabled();
        let through = |d: &Document| -> Vec<Option<String>> {
            let panel = d.devices.get("PP1").unwrap();
            panel.interfaces.iter().map(|p| p.through_to.as_ref().map(ToString::to_string)).collect()
        };
        let some = |id: &str| Some(id.to_owned());
        let wire = |d: &mut Document, a: &str, b: Option<&str>| {
            let (a, b) = (Id::from(a), b.map(Id::from));
            d.devices.update("PP1", |d| couple(d, &a, b.as_ref()));
        };
        wire(&mut document, "PP1-3", Some("PP1-1"));
        assert_eq!(through(&document), [some("PP1-3"), None, some("PP1-1")]);
        wire(&mut document, "PP1-1", Some("PP1-1"));
        wire(&mut document, "PP1-1", Some("SRV-1"));
        assert_eq!(through(&document), [some("PP1-3"), None, some("PP1-1")]);
        wire(&mut document, "PP1-1", None);
        assert_eq!(through(&document), [None, None, None]);
    }

    #[test]
    fn removing_a_port_leaves_nothing_pointing_at_it() {
        let mut document = cabled();
        let layer = document.layers.at(0).unwrap().id.clone();
        let mut link = Link::new("SW01".into(), "PP1".into(), layer);
        (link.target_iface_id, link.target_interface) = (Some("PP1-1".into()), Some("1".into()));
        document.links.insert(link);
        remove_port(&mut document, &"PP1".into(), &"PP1-1".into());
        let link = document.links.at(0).unwrap();
        assert_eq!((&link.target_iface_id, link.target_interface.as_deref()), (&None, Some("1")));
        assert_eq!(document.rack_cables.len(), 2);
        assert!(document.devices.get("PP1").unwrap().interfaces.iter().all(|p| p.through_to.is_none()));
    }

    #[test]
    fn a_port_is_known_by_its_full_path() {
        let mut document = cabled();
        let path = |d: &Document| {
            let sw = d.devices.get("SW01").unwrap();
            port_path(d, sw, &sw.interfaces[0])
        };
        document.devices.update("SW01", |d| {
            (d.rack_id, d.ru) = (Some("rack".into()), Some(1));
            d.interfaces[0].name = "Gi1/0/13".into();
        });
        document.racks.insert(Rack { id: "rack".into(), ..Rack::new("RK001", 42) });
        assert_eq!(path(&document), "RK001/SW01/Gi1/0/13");
        document.locations.insert(Location {
            id: "hq".into(),
            code: Some("HQ".into()),
            ..Location::new("Head office", LocationKind::Site)
        });
        let room = Location::new("28", LocationKind::Room);
        document.locations.insert(Location { id: "28".into(), parent_id: Some("hq".into()), ..room });
        document.racks.update("rack", |r| r.location_id = Some("28".into()));
        assert_eq!(path(&document), "HQ/28/RK001/SW01/Gi1/0/13");
    }
}
