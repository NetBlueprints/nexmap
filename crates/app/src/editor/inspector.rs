//! Shows and edits whatever is selected.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, button::Button, switch::Switch},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{Issue, Severity, topology::display_name};
use nexmap_model::{
    Anchor, Arrow, CanvasObject, Device, DeviceType, Document, Id, Interface, Lifecycle, LineStyle, Link,
    LinkMode, ObjectContent, Routing,
};
use nexmap_plan::{address::suggest_address, colour::parse_vlan_list};

use super::{
    analysis::Analysis,
    arrange::{Direction, Edge},
    fields::{self, Field, Pick, choice, icon_button},
    hardware::{HARDWARE, Hardware},
    ink::{CHOICES, Ink, vlan_ink},
    library::art,
    rule_notes::RuleNotes,
    session::{Event, Session},
    sprites::{Finish, Sprites},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::MONO,
    ui::{Tone, eyebrow},
};

/// Ports listed before the rest are behind a button.
const FEW_PORTS: usize = 6;

pub struct Inspector {
    session: Entity<Session>,
    analysis: Entity<Analysis>,
    sprites: Rc<RefCell<Sprites>>,
    rules: Entity<RuleNotes>,
    folded: Vec<&'static str>,
    all_ports: bool,
    scroll: ScrollHandle,
    pub(super) focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

pub fn tone_of(severity: Severity) -> Tone {
    match severity {
        Severity::Error => Tone::Bad,
        Severity::Warning => Tone::Warning,
        Severity::Info => Tone::Info,
    }
}

fn row() -> Div {
    div().flex().items_start().gap_2()
}

fn set(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

fn word<T: AsRef<str> + ?Sized>(text: &T) -> SharedString {
    text.as_ref().to_owned().into()
}

impl Inspector {
    pub fn new(session: Entity<Session>, analysis: Entity<Analysis>, cx: &mut Context<Self>) -> Self {
        let changes = cx.subscribe(&session, |this, _, event, cx| {
            if matches!(event, Event::SelectionChanged) {
                this.all_ports = false;
                this.scroll.set_offset(point(px(0.), px(0.)));
            }
            cx.notify();
        });
        let findings = cx.observe(&analysis, |_, _, cx| cx.notify());
        let rules = cx.new(|cx| RuleNotes::new(session.clone(), analysis.clone(), cx));
        Self {
            session,
            analysis,
            rules,
            sprites: Rc::default(),
            // Closed at first, because most devices leave them empty.
            folded: vec!["Rack", "Asset"],
            all_ports: false,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _subscriptions: [changes, findings],
        }
    }

    fn field(&self, which: Field, ids: &[Id], window: &mut Window, cx: &mut App) -> AnyElement {
        fields::field(&self.session, which, ids, window, cx).into_any_element()
    }

    fn section(
        &self,
        name: &'static str,
        extra: Option<AnyElement>,
        body: impl FnOnce(&mut Context<Self>) -> Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folded = self.folded.contains(&name);
        let theme = cx.theme();
        let (border, muted, ring) = (theme.border, theme.muted_foreground, theme.ring);
        div()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(34.))
                    .pr_2()
                    .child(
                        div()
                            .id(name)
                            .tab_index(0)
                            .role(Role::Button)
                            .aria_label(name)
                            .aria_expanded(!folded)
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .px_3()
                            .cursor_pointer()
                            .border_1()
                            .border_color(transparent_black())
                            .focus_visible(|el| el.border_color(ring))
                            .child(
                                icon(if folded { Icon::ChevronRight } else { Icon::ChevronDown })
                                    .xsmall()
                                    .text_color(muted),
                            )
                            .child(eyebrow(name, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match this.folded.iter().position(|n| *n == name) {
                                    Some(i) => drop(this.folded.remove(i)),
                                    None => this.folded.push(name),
                                }
                                cx.notify();
                            })),
                    )
                    .children(extra),
            )
            .when(!folded, |el| el.child(div().flex().flex_col().gap_2p5().px_3().pb_3().children(body(cx))))
            .into_any_element()
    }

    fn heading(&self, picture: AnyElement, title: SharedString, line: SharedString, cx: &App) -> AnyElement {
        let theme = cx.theme();
        div()
            .flex()
            .items_center()
            .gap_3()
            .p_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(48.))
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .child(picture),
            )
            .child(
                div().min_w_0().child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(title)).child(
                    div()
                        .truncate()
                        .font_family(MONO)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(line),
                ),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn device_choice(
        &self,
        id: &'static str,
        label: &'static str,
        ids: &[Id],
        picks: Vec<Pick>,
        read: fn(&Device) -> SharedString,
        write: fn(&mut Device, &str),
        cx: &App,
    ) -> Div {
        let devices = &self.session.read(cx).document().devices;
        let mut values = ids.iter().filter_map(|id| devices.get(id.as_str())).map(read);
        let first = values.next();
        let now = first.filter(|f| values.all(|v| v == *f));
        let (session, ids) = (self.session.clone(), ids.to_vec());
        choice(id, label, now, picks, cx, move |key, _, cx| {
            session.update(cx, |session, cx| {
                session.edit(label, cx, |document| {
                    for id in &ids {
                        document.devices.update(id.as_str(), |d| write(d, key));
                    }
                })
            });
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn link_choice(
        &self,
        id: &'static str,
        label: &'static str,
        ids: &[Id],
        picks: Vec<Pick>,
        read: fn(&Link) -> SharedString,
        write: fn(&mut Link, &str),
        cx: &App,
    ) -> Div {
        let links = &self.session.read(cx).document().links;
        let mut values = ids.iter().filter_map(|id| links.get(id.as_str())).map(read);
        let first = values.next();
        let now = first.filter(|f| values.all(|v| v == *f));
        let (session, ids) = (self.session.clone(), ids.to_vec());
        choice(id, label, now, picks, cx, move |key, _, cx| {
            session.update(cx, |session, cx| {
                session.edit(label, cx, |document| {
                    for id in &ids {
                        document.links.update(id.as_str(), |l| write(l, key));
                    }
                })
            });
        })
    }

    fn device(&self, device: &Device, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let document = self.session.read(cx).document().clone();
        let ids = std::slice::from_ref(&device.id);
        let picture = self.sprites.borrow_mut().get(art(&device.device_type), 40., window, cx);
        let kind = art(&device.device_type).label();
        let line = match &device.management_ip {
            Some(ip) if !ip.is_empty() => format!("{kind} · {ip}"),
            _ => kind.to_owned(),
        };
        let mut out = vec![self.heading(
            div().size(px(40.)).children(picture.map(|i| img(i).size_full())).into_any_element(),
            display_name(device).to_owned().into(),
            line.into(),
            cx,
        )];
        out.extend(self.findings(&device.id, cx));
        out.push(self.rules.clone().into_any_element());

        let identity =
            vec![self.field(Field::Name, ids, window, cx), self.type_choice(ids, cx).into_any_element()]
                .into_iter()
                .chain(self.hardware_choice(device, cx))
                .chain([
                    row()
                        .child(self.field(Field::Vendor, ids, window, cx))
                        .child(self.field(Field::Model, ids, window, cx))
                        .into_any_element(),
                    self.field(Field::Role, ids, window, cx),
                ])
                .collect();
        out.push(self.section("Identity", None, |_| identity, cx));

        let suggest = {
            let (session, id) = (self.session.clone(), device.id.clone());
            Button::new("suggest")
                .outline()
                .small()
                .label("Suggest")
                .tooltip("Take the next free address")
                .on_click(move |_, _, cx| {
                    session.update(cx, |session, cx| match suggest_address(session.document(), &id) {
                        Some(ip) => {
                            session.edit("Management address", cx, |document| {
                                document
                                    .devices
                                    .update(id.as_str(), |d| d.management_ip = Some(ip.to_string()));
                            });
                        }
                        None => session.notice(
                            "There is no subnet to take an address from. Add one in the IP plan.",
                            cx,
                        ),
                    });
                })
        };
        let network = vec![
            row()
                .items_end()
                .child(self.field(Field::Address, ids, window, cx))
                .child(div().flex_none().child(suggest))
                .into_any_element(),
        ];
        out.push(self.section("Network", None, |_| network, cx));
        out.push(self.ports(device, window, cx));
        out.push(self.connections(device, &document, cx));

        let look = vec![
            row().child(self.size_choice(ids, cx)).child(self.layer_choice(cx)).into_any_element(),
            self.lock_switch(cx),
        ];
        out.push(self.section("Appearance", None, |_| look, cx));

        let racks: Vec<Pick> = [Pick::new("", "Not in a rack")]
            .into_iter()
            .chain(document.racks.iter().map(|r| Pick::new(r.id.to_string(), r.name.clone())))
            .collect();
        let mut rack = vec![
            self.device_choice(
                "rack",
                "Rack",
                ids,
                racks,
                |d| d.rack_id.as_ref().map(|r| r.to_string()).unwrap_or_default().into(),
                |d, key| {
                    d.rack_id = set(key).map(Id::from);
                    d.ru = d.rack_id.is_some().then(|| d.ru.unwrap_or(1));
                },
                cx,
            )
            .into_any_element(),
        ];
        if device.rack_id.is_some() {
            rack.push(self.field(Field::RackUnit, ids, window, cx));
        }
        out.push(self.section("Rack", None, |_| rack, cx));

        let asset = vec![
            self.status_choice(ids, cx).into_any_element(),
            row()
                .child(self.field(Field::Serial, ids, window, cx))
                .child(self.field(Field::AssetTag, ids, window, cx))
                .into_any_element(),
            row()
                .child(self.field(Field::Owner, ids, window, cx))
                .child(self.field(Field::Warranty, ids, window, cx))
                .into_any_element(),
        ];
        out.push(self.section("Asset", None, |_| asset, cx));

        let place =
            vec![self.field(Field::Place, ids, window, cx), self.field(Field::Notes, ids, window, cx)];
        out.push(self.section("Place and notes", None, |_| place, cx));
        out
    }

    fn type_choice(&self, ids: &[Id], cx: &App) -> Div {
        let picks =
            DeviceType::ALL.iter().map(|k| Pick::new(k.as_str().to_owned(), art(k).label())).collect();
        self.device_choice(
            "type",
            "Type",
            ids,
            picks,
            |d| word(d.device_type.as_str()),
            |d, key| d.device_type = key.into(),
            cx,
        )
    }

    fn status_choice(&self, ids: &[Id], cx: &App) -> Div {
        let picks = [
            (Lifecycle::Planned, "Planned"),
            (Lifecycle::Active, "Active"),
            (Lifecycle::Maintenance, "Under maintenance"),
            (Lifecycle::Decommissioned, "Taken out of use"),
        ]
        .map(|(s, label)| Pick::new(s.as_str().to_owned(), label))
        .into();
        self.device_choice(
            "status",
            "Status",
            ids,
            picks,
            |d| word(d.status.as_ref().unwrap_or(&Lifecycle::Active).as_str()),
            |d, key| d.status = Some(key.into()),
            cx,
        )
    }

    fn size_choice(&self, ids: &[Id], cx: &App) -> Div {
        let picks = [("0.7", "Small"), ("1", "Normal"), ("1.4", "Large"), ("2", "Very large")]
            .map(|(k, l)| Pick::new(k, l))
            .into();
        self.device_choice(
            "icon-size",
            "Icon size",
            ids,
            picks,
            |d| d.icon_scale.unwrap_or(1.).to_string().into(),
            |d, key| d.icon_scale = key.parse().ok().filter(|s| *s != 1.),
            cx,
        )
    }

    fn hardware_choice(&self, device: &Device, cx: &App) -> Option<AnyElement> {
        let picks: Vec<Pick> = Hardware::for_type(&device.device_type)
            .map(|h| Pick::new(h.model, format!("{} {}", h.vendor, h.model)))
            .collect();
        if picks.is_empty() {
            return None;
        }
        let now = HARDWARE.iter().find(|h| Some(h.model) == device.model.as_deref());
        let (session, id) = (self.session.clone(), device.id.clone());
        let now = now.map_or_else(SharedString::default, |h| h.model.into());
        Some(
            choice("hardware", "Hardware", Some(now), picks, cx, move |key, _, cx| {
                if let Some(h) = HARDWARE.iter().find(|h| h.model == key.as_ref()) {
                    session.update(cx, |session, cx| {
                        session.edit("Hardware", cx, |document| {
                            document.devices.update(id.as_str(), |d| h.apply(d));
                        })
                    });
                }
            })
            .into_any_element(),
        )
    }

    fn layer_choice(&self, cx: &App) -> Div {
        let session = self.session.read(cx);
        let document = session.document();
        let picks = document.layers.iter().map(|l| Pick::new(l.id.to_string(), l.name.clone())).collect();
        let layer = |id: &Id| {
            let id = id.as_str();
            let device = document.devices.get(id).map(|d| &d.layer_id);
            let object = || document.objects.get(id).map(|o| &o.layer_id);
            device.or_else(object).or_else(|| document.links.get(id).map(|l| &l.layer_id))
        };
        let mut on = session.selection().iter().filter_map(layer);
        let first = on.next();
        let now = first.filter(|f| on.all(|l| l == *f)).map(|l| l.to_string().into());
        let session = self.session.clone();
        choice("layer", "Layer", now, picks, cx, move |key, _, cx| {
            session.update(cx, |session, cx| session.move_to_layer(&Id::from(key.as_ref()), cx));
        })
    }

    fn lock_switch(&self, cx: &App) -> AnyElement {
        let session = self.session.clone();
        Switch::new("locked")
            .small()
            .checked(self.session.read(cx).is_locked())
            .label("Locked in place")
            .on_change(move |_, _, cx| {
                session.update(cx, |session, cx| session.toggle_lock(cx));
                audio::play(Sound::Toggle, cx);
            })
            .into_any_element()
    }

    /// What NexMap found about one thing, so it is seen where it can be put right.
    fn findings(&self, id: &Id, cx: &App) -> Option<AnyElement> {
        let issues = self.analysis.read(cx).issues.clone();
        let about: Vec<&Issue> = issues.iter().filter(|i| i.objects.contains(id)).take(4).collect();
        if about.is_empty() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .px_3()
                .py_2p5()
                .border_b_1()
                .border_color(cx.theme().border)
                .children(about.into_iter().map(|issue| {
                    let tone = tone_of(issue.severity());
                    div()
                        .flex()
                        .gap_2()
                        .text_xs()
                        .child(div().mt(px(5.)).size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                        .child(div().min_w_0().child(issue.message.clone()))
                }))
                .into_any_element(),
        )
    }

    fn ports(&self, device: &Device, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = device.id.clone();
        let count = device.interfaces.len();
        let shown = if self.all_ports { count } else { count.min(FEW_PORTS) };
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
                let cell = |field: Field, window: &mut Window, cx: &mut App| {
                    fields::cell(&self.session, field, &id, window, cx)
                };
                let (session, device, gone) = (self.session.clone(), id.clone(), port.id.clone());
                rows.push(
                    div()
                        .py_0p5()
                        .border_t_1()
                        .border_color(cx.theme().border.opacity(0.6))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .child(div().flex_1().min_w_0().child(cell(
                                    Field::PortName(port.id.clone()),
                                    window,
                                    cx,
                                )))
                                .child(div().w(px(48.)).flex_none().child(cell(
                                    Field::PortSpeed(port.id.clone()),
                                    window,
                                    cx,
                                )))
                                .child(div().w(px(44.)).flex_none().child(cell(
                                    Field::PortVlan(port.id.clone()),
                                    window,
                                    cx,
                                )))
                                .child(
                                    icon_button(
                                        ElementId::Name(format!("drop-{}", port.id).into()),
                                        Icon::Close,
                                        "Remove this port",
                                    )
                                    .xsmall()
                                    .on_click(move |_, _, cx| {
                                        session.update(cx, |session, cx| {
                                            session.edit("Remove port", cx, |document| {
                                                document.devices.update(device.as_str(), |d| {
                                                    d.interfaces.retain(|i| i.id != gone);
                                                });
                                            })
                                        });
                                    }),
                                ),
                        )
                        .child(cell(Field::PortAddress(port.id.clone()), window, cx))
                        .into_any_element(),
                );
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
        }
        self.section("Ports", Some(add.into_any_element()), |_| body, cx)
    }

    fn connections(&self, device: &Device, document: &Document, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, hover, ring) = (theme.muted_foreground, theme.accent, theme.ring);
        let mut rows: Vec<AnyElement> = document
            .links
            .iter()
            .filter_map(|l| Some((l, document.devices.get(l.far_end(&device.id)?.as_str())?)))
            .take(24)
            .map(|(link, far)| {
                let (session, id) = (self.session.clone(), link.id.clone());
                let name = display_name(far).to_owned();
                let detail = [link.bandwidth.clone(), link.vlan.as_ref().map(|v| format!("VLAN {v}"))];
                let detail: Vec<String> = detail.into_iter().flatten().filter(|t| !t.is_empty()).collect();
                div()
                    .id(ElementId::Name(format!("link-{}", link.id).into()))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(format!("Link to {name}"))
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(26.))
                    .px_1()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .hover(|el| el.bg(hover))
                    .focus_visible(|el| el.border_color(ring))
                    .child(icon(art(&far.device_type).icon()).small().text_color(muted))
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .ml_auto()
                            .flex_none()
                            .max_w(px(120.))
                            .truncate()
                            .font_family(MONO)
                            .text_xs()
                            .text_color(muted)
                            .child(detail.join(" ")),
                    )
                    .on_click(move |_, _, cx| {
                        session.update(cx, |session, cx| session.reveal(vec![id.clone()], cx));
                    })
                    .into_any_element()
            })
            .collect();
        if rows.is_empty() {
            rows.push(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("Nothing is connected. Press C, then drag to another device.")
                    .into_any_element(),
            );
        }
        self.section(
            "Connections",
            None,
            |_| vec![div().flex().flex_col().children(rows).into_any_element()],
            cx,
        )
    }

    /// Round samples of colour, with one for the usual colour.
    fn swatches(
        &self,
        now: Option<Ink>,
        cx: &App,
        choose: impl Fn(Option<&'static str>, &mut App) + Clone + 'static,
    ) -> AnyElement {
        let theme = cx.theme();
        let (dark, line, ring) = (theme.is_dark(), theme.border, theme.ring);
        let one = |name: &'static str, value: Option<&'static str>| {
            let ink = value.and_then(Ink::parse);
            // Shades of one colour, such as a zone's fill, still count as that colour.
            let same = |a: Ink, b: Ink| a.hex() == b.hex();
            let on = match (now, ink) {
                (Some(a), Some(b)) => same(a, b),
                (None, None) => true,
                _ => false,
            };
            let choose = choose.clone();
            div()
                .id(name)
                .tab_index(0)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_selected(on)
                .tooltip(move |window, cx| component::tooltip::Tooltip::new(name).build(window, cx))
                .size(px(22.))
                .p(px(3.))
                .rounded_full()
                .border_1()
                .border_color(if on { ring } else { transparent_black() })
                .cursor_pointer()
                .focus_visible(|el| el.border_color(ring))
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .border_1()
                        .border_color(line)
                        .when_some(ink, |el, ink| el.bg(ink.on(dark)).border_color(ink.on(dark))),
                )
                .on_click(move |_, _, cx| choose(value, cx))
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(eyebrow("Colour", cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_0p5()
                    .child(one("Usual colour", None))
                    .children(CHOICES.map(|(name, hex)| one(name, Some(hex)))),
            )
            .into_any_element()
    }

    /// How links look: shared by one link and several.
    fn link_look(&self, ids: &[Id], cx: &App) -> Vec<AnyElement> {
        let pick = |list: &[(&'static str, &'static str)]| -> Vec<Pick> {
            list.iter().map(|(k, l)| Pick::new(*k, *l)).collect()
        };
        let links = &self.session.read(cx).document().links;
        let now = ids.first().and_then(|id| links.get(id.as_str())).and_then(|l| l.color.clone());
        let (session, all) = (self.session.clone(), ids.to_vec());
        vec![
            row()
                .child(self.link_choice(
                    "route",
                    "Route",
                    ids,
                    pick(&[("straight", "Straight"), ("orthogonal", "Right-angled"), ("curved", "Curved")]),
                    |l| word(l.routing.as_ref().unwrap_or(&Routing::Straight).as_str()),
                    |l, key| {
                        l.routing = Some(key.into());
                        l.waypoints = None;
                    },
                    cx,
                ))
                .child(self.link_choice(
                    "line",
                    "Line",
                    ids,
                    pick(&[("solid", "Solid"), ("dashed", "Dashed")]),
                    |l| word(l.style.as_ref().unwrap_or(&LineStyle::Solid).as_str()),
                    |l, key| l.style = Some(key.into()),
                    cx,
                ))
                .into_any_element(),
            row()
                .child(self.link_choice(
                    "arrows",
                    "Arrows",
                    ids,
                    pick(&[("none", "None"), ("end", "At the end"), ("both", "Both ways")]),
                    |l| word(l.arrow.as_ref().unwrap_or(&Arrow::End).as_str()),
                    |l, key| l.arrow = Some(key.into()),
                    cx,
                ))
                .child(self.link_choice(
                    "thickness",
                    "Thickness",
                    ids,
                    pick(&[("1", "Thin"), ("1.5", "Normal"), ("3", "Thick"), ("5", "Very thick")]),
                    |l| l.width.unwrap_or(1.5).to_string().into(),
                    |l, key| l.width = key.parse().ok(),
                    cx,
                ))
                .into_any_element(),
            self.swatches(now.as_deref().and_then(Ink::parse), cx, move |hex, cx| {
                session.update(cx, |session, cx| {
                    session.edit("Colour", cx, |document| {
                        for id in &all {
                            document.links.update(id.as_str(), |l| l.color = hex.map(str::to_owned));
                        }
                    })
                });
            }),
        ]
    }

    /// The design's VLANs as switches for some links, and the list as text.
    fn vlans(&self, ids: &[Id], window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let document = self.session.read(cx).document().clone();
        let theme = cx.theme();
        let (dark, border, ring, ink) = (theme.is_dark(), theme.border, theme.ring, theme.foreground);
        let muted = theme.muted_foreground;
        let on: Vec<std::collections::BTreeSet<u16>> = ids
            .iter()
            .filter_map(|id| document.links.get(id.as_str()))
            .map(|l| parse_vlan_list(l.vlan.as_deref().unwrap_or_default(), &Default::default()))
            .collect();
        let chips: Vec<AnyElement> = document
            .vlans
            .iter()
            .filter_map(|v| Some((u16::try_from(v.vlan_id).ok()?, v.name.clone())))
            .take(40)
            .map(|(number, name)| {
                let every = !on.is_empty() && on.iter().all(|set| set.contains(&number));
                let colour = vlan_ink(&document, number).on(dark);
                let (session, ids) = (self.session.clone(), ids.to_vec());
                div()
                    .id(ElementId::Name(format!("vlan-{number}").into()))
                    .tab_index(0)
                    .role(Role::CheckBox)
                    .aria_label(format!("VLAN {number} {name}"))
                    .aria_toggled(if every { Toggled::True } else { Toggled::False })
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_1p5()
                    .h(px(22.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(if every { colour } else { border })
                    .when(every, |el| el.bg(colour.opacity(0.12)))
                    .text_xs()
                    .text_color(if every { ink } else { muted })
                    .cursor_pointer()
                    .focus_visible(|el| el.border_color(ring))
                    .child(div().size(px(6.)).rounded_full().bg(colour))
                    .child(div().font_family(MONO).child(number.to_string()))
                    .child(div().max_w(px(90.)).truncate().child(name))
                    .on_click(move |_, _, cx| {
                        session.update(cx, |session, cx| {
                            session.edit("VLANs", cx, |document| {
                                for id in &ids {
                                    document.links.update(id.as_str(), |l| {
                                        let text = l.vlan.as_deref().unwrap_or_default();
                                        let mut set = parse_vlan_list(text, &Default::default());
                                        if every {
                                            set.remove(&number);
                                        } else {
                                            set.insert(number);
                                        }
                                        let list: Vec<String> = set.iter().map(u16::to_string).collect();
                                        l.vlan = (!list.is_empty()).then(|| list.join(", "));
                                        if set.len() > 1 {
                                            l.mode = Some(LinkMode::Trunk);
                                        }
                                    });
                                }
                            })
                        });
                    })
                    .into_any_element()
            })
            .collect();
        let mut out = Vec::new();
        if !chips.is_empty() {
            out.push(div().flex().flex_wrap().gap_1().children(chips).into_any_element());
        }
        let modes = vec![Pick::new("access", "Access"), Pick::new("trunk", "Trunk")];
        out.push(
            row()
                .child(self.field(Field::Vlans, ids, window, cx))
                .child(self.link_choice(
                    "mode",
                    "Mode",
                    ids,
                    modes,
                    |l| word(l.mode.as_ref().map_or("", |m| m.as_str())),
                    |l, key| l.mode = Some(key.into()),
                    cx,
                ))
                .into_any_element(),
        );
        let split =
            ids.iter().filter_map(|id| document.links.get(id.as_str())).all(|l| l.split_vlans == Some(true));
        let (session, ids) = (self.session.clone(), ids.to_vec());
        out.push(
            Switch::new("split")
                .small()
                .checked(split)
                .label("One line for each VLAN")
                .on_change(move |on, _, cx| {
                    let on = *on;
                    session.update(cx, |session, cx| {
                        session.edit("VLAN lines", cx, |document| {
                            for id in &ids {
                                document.links.update(id.as_str(), |l| l.split_vlans = Some(on));
                            }
                        })
                    });
                })
                .into_any_element(),
        );
        out
    }

    fn port_choice(&self, link: &Link, source: bool, cx: &App) -> Div {
        let document = self.session.read(cx).document();
        let (device, now) = if source {
            (&link.source_id, &link.source_iface_id)
        } else {
            (&link.target_id, &link.target_iface_id)
        };
        let device = document.devices.get(device.as_str());
        let ports = device.map(|d| d.interfaces.as_slice()).unwrap_or_default();
        let mut picks = vec![Pick::new("", "Any port")];
        picks.extend(ports.iter().map(|p| Pick::new(p.id.to_string(), p.name.clone())));
        let written = if source { &link.source_interface } else { &link.target_interface };
        // A port named only in words, from an import, shows as it was written.
        let now: SharedString = match (now, written) {
            (Some(id), _) if ports.iter().any(|p| p.id == *id) => id.to_string().into(),
            (_, Some(name)) => name.clone().into(),
            _ => "".into(),
        };
        let (session, id) = (self.session.clone(), link.id.clone());
        let names: Vec<(String, String)> = ports.iter().map(|p| (p.id.to_string(), p.name.clone())).collect();
        let label: &'static str = if source { "Start" } else { "End" };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w_0()
            .child(eyebrow(label, cx))
            .child(div().text_sm().truncate().child(device.map_or("Missing", |d| display_name(d)).to_owned()))
            .child(fields::chooser(
                if source { "source-port" } else { "target-port" },
                "Port",
                Some(if now.is_empty() { "".into() } else { now }),
                picks,
                move |key, _, cx| {
                    let port = names.iter().find(|(id, _)| id == key.as_ref()).cloned();
                    session.update(cx, |session, cx| {
                        session.edit("Port", cx, |document| {
                            document.links.update(id.as_str(), |l| {
                                let (id, name) = match port {
                                    Some((id, name)) => (Some(Id::from(id)), Some(name)),
                                    None => (None, None),
                                };
                                if source {
                                    (l.source_iface_id, l.source_interface) = (id, name);
                                } else {
                                    (l.target_iface_id, l.target_interface) = (id, name);
                                }
                            });
                        })
                    });
                },
            ))
    }

    fn link(&self, link: &Link, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ids = std::slice::from_ref(&link.id);
        let document = self.session.read(cx).document();
        let name = |id: &Id| {
            document
                .devices
                .get(id.as_str())
                .map_or_else(|| "Missing".to_owned(), |d| display_name(d).to_owned())
        };
        let title = format!("{} to {}", name(&link.source_id), name(&link.target_id));
        let kind = link.link_type.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| "Link".into());
        let muted = cx.theme().muted_foreground;
        let mut out = vec![self.heading(
            icon(Icon::Link).text_color(muted).into_any_element(),
            title.into(),
            kind.into(),
            cx,
        )];
        out.extend(self.findings(&link.id, cx));
        out.push(self.rules.clone().into_any_element());
        let identity = vec![
            self.field(Field::LinkName, ids, window, cx),
            row()
                .child(self.field(Field::LinkType, ids, window, cx))
                .child(self.field(Field::Bandwidth, ids, window, cx))
                .into_any_element(),
        ];
        out.push(self.section("Identity", None, |_| identity, cx));
        let ends = vec![
            row()
                .child(self.port_choice(link, true, cx))
                .child(self.port_choice(link, false, cx))
                .into_any_element(),
        ];
        out.push(self.section("Ends", None, |_| ends, cx));
        let mut look = self.link_look(ids, cx);
        let places = [
            ("", "Wherever it is clear"),
            ("0.25", "Near the start"),
            ("0.5", "In the middle"),
            ("0.75", "Near the end"),
        ]
        .map(|(k, l)| Pick::new(k, l));
        look.push(
            self.link_choice(
                "label-at",
                "Label position",
                ids,
                places.into(),
                |l| l.label_at.map(|t| t.to_string()).unwrap_or_default().into(),
                |l, key| l.label_at = key.parse().ok(),
                cx,
            )
            .into_any_element(),
        );
        out.push(self.section("Line", None, |_| look, cx));
        let vlans = self.vlans(ids, window, cx);
        out.push(self.section("VLANs", None, |_| vlans, cx));
        let more = vec![
            row()
                .child(self.field(Field::NativeVlan, ids, window, cx))
                .child(self.field(Field::Lacp, ids, window, cx))
                .into_any_element(),
            self.field(Field::Circuit, ids, window, cx),
        ];
        out.push(self.section("Details", None, |_| more, cx));
        out
    }

    fn object(&self, object: &CanvasObject, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ids = std::slice::from_ref(&object.id);
        let muted = cx.theme().muted_foreground;
        let (session, id) = (self.session.clone(), object.id.clone());
        let edit = move |label: &'static str, cx: &mut App, change: &dyn Fn(&mut ObjectContent)| {
            session.update(cx, |session, cx| {
                session.edit(label, cx, |document| {
                    document.objects.update(id.as_str(), |o| change(&mut o.content));
                })
            });
        };
        let size = format!("{} x {}", object.width.round(), object.height.round());
        let head = |glyph: Icon, title: &'static str, cx: &App| {
            self.heading(
                icon(glyph).text_color(muted).into_any_element(),
                title.into(),
                size.clone().into(),
                cx,
            )
        };
        let (heading, mut body) = match &object.content {
            ObjectContent::Shape { shape, stroke, .. } => {
                let (one, two) = (edit.clone(), edit);
                (
                    head(Icon::Zone, "Zone", cx),
                    vec![
                        self.field(Field::ZoneLabel, ids, window, cx),
                        choice(
                            "shape",
                            "Shape",
                            Some(word(shape.as_str())),
                            vec![Pick::new("rect", "Rectangle"), Pick::new("ellipse", "Ellipse")],
                            cx,
                            move |key, _, cx| {
                                one("Shape", cx, &|c| {
                                    if let ObjectContent::Shape { shape, .. } = c {
                                        *shape = key.as_ref().into();
                                    }
                                })
                            },
                        )
                        .into_any_element(),
                        self.swatches(stroke.as_deref().and_then(Ink::parse), cx, move |hex, cx| {
                            two("Colour", cx, &|c| {
                                if let ObjectContent::Shape { fill, stroke, .. } = c {
                                    *stroke = hex.map(str::to_owned);
                                    *fill = hex.map(|h| format!("{h}14"));
                                }
                            })
                        }),
                    ],
                )
            }
            ObjectContent::Text { font_size, color, anchor, .. } => {
                let (one, two, three) = (edit.clone(), edit.clone(), edit);
                let sizes = [("11", "Small"), ("13", "Normal"), ("16", "Large"), ("22", "Very large")]
                    .map(|(k, l)| Pick::new(k, l));
                let mut body = vec![
                    self.field(Field::NoteHeading, ids, window, cx),
                    self.field(Field::NoteBody, ids, window, cx),
                    choice(
                        "text-size",
                        "Text size",
                        Some(font_size.unwrap_or(13.).to_string().into()),
                        sizes.into(),
                        cx,
                        move |key, _, cx| {
                            one("Text size", cx, &|c| {
                                if let ObjectContent::Text { font_size, .. } = c {
                                    *font_size = key.parse().ok();
                                }
                            })
                        },
                    )
                    .into_any_element(),
                    self.swatches(color.as_deref().and_then(Ink::parse), cx, move |hex, cx| {
                        two("Colour", cx, &|c| {
                            if let ObjectContent::Text { color, .. } = c {
                                *color = hex.map(str::to_owned);
                            }
                        })
                    }),
                ];
                let document = self.session.read(cx).document();
                let target = match anchor {
                    Some(Anchor::Device { id }) => {
                        document.devices.get(id.as_str()).map(|d| display_name(d).to_owned())
                    }
                    Some(Anchor::Point { .. }) => Some("A place on the drawing".into()),
                    None => None,
                };
                let mut picks = vec![Pick::new("", "Nothing")];
                let mut names: Vec<(String, String)> = document
                    .devices
                    .iter()
                    .take(500)
                    .map(|d| (display_name(d).to_owned(), d.id.to_string()))
                    .collect();
                names.sort();
                picks.extend(names.into_iter().map(|(name, id)| Pick::new(id, name)));
                let now = match anchor {
                    Some(Anchor::Device { id }) => id.to_string().into(),
                    _ => SharedString::from(target.unwrap_or_default()),
                };
                body.push(
                    choice("points-at", "Points at", Some(now), picks, cx, move |key, _, cx| {
                        three("Pointer", cx, &|c| {
                            if let ObjectContent::Text { anchor, .. } = c {
                                *anchor = set(key).map(|id| Anchor::Device { id: id.into() });
                            }
                        })
                    })
                    .into_any_element(),
                );
                (head(Icon::Note, "Note", cx), body)
            }
            ObjectContent::Image { opacity, .. } => {
                let picks = [("0.25", "Faint"), ("0.5", "Half"), ("0.75", "Strong"), ("1", "Solid")]
                    .map(|(k, l)| Pick::new(k, l));
                let now = opacity.unwrap_or(1.).to_string().into();
                (
                    head(Icon::Image, "Picture", cx),
                    vec![
                        choice("opacity", "Strength", Some(now), picks.into(), cx, move |key, _, cx| {
                            edit("Strength", cx, &|c| {
                                if let ObjectContent::Image { opacity, .. } = c {
                                    *opacity = key.parse().ok();
                                }
                            })
                        })
                        .into_any_element(),
                    ],
                )
            }
            ObjectContent::Unknown { .. } => (
                head(Icon::Help, "From a newer version", cx),
                vec![
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("This version cannot show it, but it is kept as it is.")
                        .into_any_element(),
                ],
            ),
        };
        body.push(self.layer_choice(cx).into_any_element());
        body.push(self.lock_switch(cx));
        let body = div().flex().flex_col().gap_2p5().p_3().children(body).into_any_element();
        vec![heading, body]
    }

    fn several(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let session = self.session.read(cx);
        let count = session.selection().len();
        // Always in the same order, or a field would be taken for a different one.
        let sorted = |mut ids: Vec<Id>| {
            ids.sort();
            ids
        };
        let devices = sorted(session.selected_devices().map(|d| d.id.clone()).collect());
        let links = sorted(session.selected_links().map(|l| l.id.clone()).collect());
        let between = sorted(session.links_between_selected());
        let others = count - devices.len() - links.len();
        let say = |n: usize, one: &str, many: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {many}")),
        };
        let parts: Vec<String> = [
            say(devices.len(), "device", "devices"),
            say(links.len(), "link", "links"),
            say(others, "note or zone", "notes and zones"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let muted = cx.theme().muted_foreground;
        let mut out = vec![self.heading(
            icon(Icon::Select).text_color(muted).into_any_element(),
            format!("{count} things selected").into(),
            parts.join(", ").into(),
            cx,
        )];
        out.push(self.rules.clone().into_any_element());

        if devices.len() + others > 1 {
            let run = |id: &'static str,
                       glyph: Icon,
                       name: &'static str,
                       act: fn(&mut Session, &mut Context<Session>) -> bool| {
                let session = self.session.clone();
                icon_button(id, glyph, name).on_click(move |_, _, cx| {
                    session.update(cx, act);
                })
            };
            let arrange = vec![
                div()
                    .flex()
                    .flex_wrap()
                    .gap_0p5()
                    .child(run("al", Icon::AlignLeft, "Align left", |s, cx| s.align(Edge::Left, cx)))
                    .child(run("ac", Icon::AlignCentre, "Align centres", |s, cx| s.align(Edge::Centre, cx)))
                    .child(run("ar", Icon::AlignRight, "Align right", |s, cx| s.align(Edge::Right, cx)))
                    .child(run("at", Icon::AlignTop, "Align tops", |s, cx| s.align(Edge::Top, cx)))
                    .child(run("am", Icon::AlignMiddle, "Align middles", |s, cx| s.align(Edge::Middle, cx)))
                    .child(run("ab", Icon::AlignBottom, "Align bottoms", |s, cx| s.align(Edge::Bottom, cx)))
                    .child(run("dh", Icon::DistributeHorizontal, "Space evenly across", |s, cx| {
                        s.distribute(Direction::Across, cx)
                    }))
                    .child(run("dv", Icon::DistributeVertical, "Space evenly down", |s, cx| {
                        s.distribute(Direction::Down, cx)
                    }))
                    .into_any_element(),
                row().child(self.layer_choice(cx)).into_any_element(),
                self.lock_switch(cx),
            ];
            out.push(self.section("Arrange", None, |_| arrange, cx));
        }
        if !devices.is_empty() {
            let shared = vec![
                self.type_choice(&devices, cx).into_any_element(),
                row()
                    .child(self.field(Field::Vendor, &devices, window, cx))
                    .child(self.field(Field::Model, &devices, window, cx))
                    .into_any_element(),
                self.field(Field::Role, &devices, window, cx),
                self.status_choice(&devices, cx).into_any_element(),
                row()
                    .child(self.field(Field::Place, &devices, window, cx))
                    .child(self.field(Field::Owner, &devices, window, cx))
                    .into_any_element(),
                self.size_choice(&devices, cx).into_any_element(),
            ];
            out.push(self.section("Devices", None, |_| shared, cx));
        }
        let (name, wires) = if links.is_empty() { ("Links between them", between) } else { ("Links", links) };
        if !wires.is_empty() {
            let mut body = vec![self.field(Field::Bandwidth, &wires, window, cx)];
            body.extend(self.link_look(&wires, cx));
            body.extend(self.vlans(&wires, window, cx));
            out.push(self.section(name, None, |_| body, cx));
        }
        out
    }

    /// With nothing selected: the project, and what to do next.
    fn project(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let document = self.session.read(cx).document().clone();
        let analysis = self.analysis.read(cx);
        let (issues, health, ready) = (analysis.issues.clone(), analysis.health.clone(), analysis.ready);
        let project = [Id::from("project")];
        let theme = cx.theme();
        let (muted, border, hover, ring) = (theme.muted_foreground, theme.border, theme.accent, theme.ring);
        let about = vec![
            self.field(Field::ProjectName, &project, window, cx),
            self.field(Field::ProjectDescription, &project, window, cx),
        ];
        let figure = |name: &'static str, value: String, tone: Option<Tone>| {
            div()
                .flex_1()
                .min_w(px(110.))
                .px_2p5()
                .py_2()
                .border_1()
                .border_color(border)
                .rounded(px(4.))
                .child(eyebrow(name, cx))
                .child(
                    div()
                        .text_size(px(18.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .when_some(tone, |el, t| el.text_color(t.colour(cx)))
                        .child(value),
                )
        };
        let soundness = (ready && !document.links.is_empty()).then_some(health.score);
        let tone = soundness.map(|s| match s {
            80.. => Tone::Good,
            60.. => Tone::Fair,
            40.. => Tone::Warning,
            _ => Tone::Bad,
        });
        let numbers = vec![
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(figure("Devices", document.devices.len().to_string(), None))
                .child(figure("Links", document.links.len().to_string(), None))
                .child(figure("Subnets", document.subnets.len().to_string(), None))
                .child(figure("Soundness", soundness.map_or("None".into(), |s| s.to_string()), tone))
                .into_any_element(),
        ];
        let next: Vec<AnyElement> = issues
            .iter()
            .filter(|i| i.severity() > Severity::Info)
            .take(4)
            .enumerate()
            .map(|(n, issue)| {
                let (session, objects) = (self.session.clone(), issue.objects.clone());
                div()
                    .id(ElementId::Name(format!("next-{n}").into()))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(issue.message.clone())
                    .flex()
                    .gap_2()
                    .p_1()
                    .text_xs()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .hover(|el| el.bg(hover))
                    .focus_visible(|el| el.border_color(ring))
                    .child(
                        div()
                            .mt(px(5.))
                            .size(px(6.))
                            .flex_none()
                            .rounded_full()
                            .bg(tone_of(issue.severity()).colour(cx)),
                    )
                    .child(div().min_w_0().child(issue.message.clone()))
                    .on_click(move |_, _, cx| {
                        session.update(cx, |session, cx| session.reveal(objects.clone(), cx));
                    })
                    .into_any_element()
            })
            .collect();
        let next: Vec<AnyElement> = if next.is_empty() {
            let text = match (ready, document.devices.is_empty()) {
                (false, _) => "Checking the design.",
                (_, true) => "Add a device from the library to begin.",
                _ => "Nothing needs attention.",
            };
            vec![div().text_xs().text_color(muted).child(text).into_any_element()]
        } else {
            vec![div().flex().flex_col().gap_0p5().children(next).into_any_element()]
        };
        vec![
            self.section("Project", None, |_| about, cx),
            self.section("At a glance", None, |_| numbers, cx),
            self.section("Next", None, |_| next, cx),
        ]
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let finish = if cx.theme().is_dark() { Finish::Dark } else { Finish::Light };
        self.sprites.borrow_mut().begin(finish, window, cx);
        let session = self.session.read(cx);
        let document = session.document().clone();
        let only = session.selection().iter().next().filter(|_| session.selection().len() == 1).cloned();
        let content = match only {
            Some(id) => {
                let id = id.as_str();
                if let Some(d) = document.devices.get(id) {
                    self.device(d, window, cx)
                } else if let Some(l) = document.links.get(id) {
                    self.link(l, window, cx)
                } else if let Some(o) = document.objects.get(id) {
                    self.object(o, window, cx)
                } else {
                    self.project(window, cx)
                }
            }
            None if session.selection().is_empty() => self.project(window, cx),
            None => self.several(window, cx),
        };
        div()
            .id("inspector")
            .track_focus(&self.focus)
            .tab_group()
            .role(Role::Complementary)
            .aria_label("Inspector")
            .size_full()
            .bg(cx.theme().sidebar)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(content)
    }
}
