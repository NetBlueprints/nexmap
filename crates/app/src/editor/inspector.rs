//! Shows and edits whatever is selected.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, button::Button, switch::Switch},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{
    Code, HealthReport, Issue, Severity, fit,
    topology::{Belongs, display_name},
};
use nexmap_model::{
    Anchor, Arrow, CanvasObject, Dash, Device, DeviceType, Document, Id, Leader, Lifecycle, LineStyle, Link,
    LinkMode, ObjectContent, Routing,
};
use nexmap_plan::{address::suggest_address, colour::parse_vlan_list, places, text::plural};
use nexmap_rack::{
    joining::{ask_link, settle_link},
    onto_diagram::plan_lines,
};

use super::{
    analysis::{Analysis, Soundness},
    arrange::{Direction, Edge},
    fields::{self, Field, Pick, choice, icon_button},
    hardware::{HARDWARE, Hardware},
    ink::{CHOICES, Ink, vlan_ink},
    library::{self, art, described, look},
    offers::offers,
    ports::{leads_on, port_path, taken_by},
    rule_notes::RuleNotes,
    session::{Event, Session},
    spots::{Spot, spot},
    sprites::{Finish, Sprites},
    writer::{self, Source},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    keys::EditLogo,
    logo::Followed,
    motion,
    theme::{MONO, Signal},
    tour::marked,
    ui::{Tone, eyebrow},
    watch::{self, Watcher},
    ways,
};

/// What the rest of the window has to do for the inspector.
#[derive(Clone, Debug, PartialEq)]
pub enum InspectorEvent {
    /// Show the tree of places.
    Places,
    /// Show the starter configuration of what is selected.
    Config,
    /// Make labels for what is selected.
    Labels,
    /// Open the ports and parts of the selected device.
    EditPorts,
    /// Show the gear in the racks that has no power.
    WithoutPower,
}

impl EventEmitter<InspectorEvent> for Inspector {}

pub struct Inspector {
    pub(super) session: Entity<Session>,
    analysis: Entity<Analysis>,
    /// The tasks that go with the design, once it is in a project.
    tasks: Option<Entity<Watcher>>,
    sprites: Rc<RefCell<Sprites>>,
    /// It is beside the floors, which show where a thing stands themselves.
    pub on_floors: bool,
    /// The racks and cabinets that are chosen on a floor together with devices.
    pub cabinets: Vec<Id>,
    rules: Entity<RuleNotes>,
    folded: Vec<&'static str>,
    pub(super) all_ports: bool,
    /// The port whose details are shown.
    pub(super) port: Option<Id>,
    /// What a finding led to, until something else is selected.
    pub(super) spot: Option<Spot>,
    /// The spot is new, so it still has to be given the keyboard.
    fresh: Cell<bool>,
    logo: RefCell<Followed>,
    /// And scrolled to, once it is known where it is.
    unseen: Rc<Cell<bool>>,
    scroll: ScrollHandle,
    pub(super) focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// The heading over what several devices can be given at once, beside a floor.
const CHANGE_ALL: &str = "Change all";

/// Always in the same order, or a field would be taken for a different one.
fn sorted(mut ids: Vec<Id>) -> Vec<Id> {
    ids.sort();
    ids
}

pub fn tone_of(severity: Severity) -> Tone {
    match severity {
        Severity::Error => Tone::Bad,
        Severity::Warning => Tone::Warning,
        Severity::Info => Tone::Info,
    }
}

pub(super) fn row() -> Div {
    div().flex().items_start().gap_2()
}

/// Gives a device the ports and height its look usually has, where it has none.
fn take_offers(device: &mut Device) {
    let (ports, units) = device.look_offers();
    if ports > 0 {
        device.interfaces = (1..=ports).map(|n| nexmap_model::Interface::new(format!("Port {n}"))).collect();
    }
    device.ru_span = units.or(device.ru_span);
}

/// How it came out where a device belongs, in few words.
pub(crate) fn worked_out(belongs: Belongs) -> &'static str {
    match belongs {
        Belongs::Network => "network",
        Belongs::Rack => "rack only",
        Belongs::Both => "both",
    }
}

fn set(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

pub(super) fn word<T: AsRef<str> + ?Sized>(text: &T) -> SharedString {
    text.as_ref().to_owned().into()
}

impl Inspector {
    pub fn new(session: Entity<Session>, analysis: Entity<Analysis>, cx: &mut Context<Self>) -> Self {
        let changes = cx.subscribe(&session, |this, _, event, cx| {
            if matches!(event, Event::SelectionChanged) {
                (this.all_ports, this.port, this.spot) = (false, None, None);
                this.scroll.set_offset(point(px(0.), px(0.)));
            }
            cx.notify();
        });
        let findings = cx.observe(&analysis, |_, _, cx| cx.notify());
        let rules = cx.new(|cx| RuleNotes::new(session.clone(), analysis.clone(), cx));
        let scroll = ScrollHandle::new();
        Self {
            session,
            analysis,
            tasks: None,
            rules,
            sprites: Rc::default(),
            on_floors: false,
            cabinets: Vec::new(),
            // Closed at first, because most devices leave them empty.
            folded: vec!["Rack", "Asset"],
            all_ports: false,
            port: None,
            spot: None,
            fresh: Cell::new(false),
            logo: RefCell::default(),
            unseen: Rc::default(),
            scroll,
            focus: cx.focus_handle(),
            _subscriptions: vec![changes, findings],
        }
    }

    /// Lists the tasks of a device.
    pub fn follow_tasks(&mut self, tasks: Entity<Watcher>, cx: &mut Context<Self>) {
        self._subscriptions.push(cx.observe(&tasks, |_, _, cx| cx.notify()));
        self.tasks = Some(tasks);
        cx.notify();
    }

    pub(super) fn field(&self, which: Field, ids: &[Id], window: &mut Window, cx: &mut App) -> AnyElement {
        let field = fields::field(&self.session, which.clone(), ids, window, cx);
        let focus = field.focus_handle(cx);
        self.pointed_out(&Spot::Field(which), &focus, field.into_any_element(), window, cx)
    }

    /// Points out part of what is selected: opens the section it is in, scrolls to it
    /// and puts the keyboard there.
    pub fn point_out(&mut self, spot: Spot, cx: &mut Context<Self>) {
        self.folded.clear();
        if let Spot::Port(id) | Spot::Field(Field::PortAddress(id)) = &spot {
            self.port = Some(id.clone());
        }
        self.spot = Some(spot);
        self.fresh.set(true);
        self.unseen.set(true);
        cx.notify();
    }

    /// Marks an element if it is the spot that was pointed out.
    pub(super) fn pointed_out(
        &self,
        spot: &Spot,
        focus: &FocusHandle,
        el: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if self.spot.as_ref() != Some(spot) {
            return el;
        }
        if self.fresh.take() {
            focus.focus(window, cx);
        }
        let spark = Signal::of(cx).spark;
        let (unseen, scroll) = (self.unseen.clone(), self.scroll.clone());
        let look = canvas(
            move |spot, window, _| {
                if !unseen.take() {
                    return;
                }
                let shown = scroll.bounds();
                if spot.top() < shown.top() || spot.bottom() > shown.bottom() {
                    // A little of what is above it stays in sight.
                    let by = spot.top() - shown.top() - px(48.);
                    scroll.set_offset(scroll.offset() - point(px(0.), by));
                    motion::once_more(window);
                }
            },
            |_, _, _, _| {},
        );
        div()
            .relative()
            .child(look.absolute().size_full())
            .flex_1()
            .min_w_0()
            .mx(px(-6.))
            .px(px(4.))
            .py(px(4.))
            .border_l_2()
            .border_color(spark)
            .bg(spark.opacity(0.08))
            .child(el)
            .into_any_element()
    }

    pub(super) fn section(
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
        let picture = self.sprites.borrow_mut().get(look(device), 40., window, cx);
        let kind = described(device);
        let line = match &device.management_ip {
            Some(ip) if !ip.is_empty() => format!("{kind} · {ip}"),
            _ => kind,
        };
        let mut out = vec![self.heading(
            div().size(px(40.)).children(picture.map(|i| img(i).size_full())).into_any_element(),
            display_name(device).to_owned().into(),
            line.into(),
            cx,
        )];
        out.push(self.papers(&display_name(device).to_owned().into(), !self.on_floors, cx));
        out.extend(self.findings(&device.id, cx));
        let tasks = watch::list(self.tasks.as_ref(), Some(&device.id), cx);
        if !tasks.is_empty() {
            out.push(self.section("Tasks", None, |_| tasks, cx));
        }
        out.push(self.rules.clone().into_any_element());

        let identity =
            vec![self.field(Field::Name, ids, window, cx), self.type_choice(ids, cx).into_any_element()]
                .into_iter()
                .chain(self.look_choice(ids, window, cx))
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
                        None => {
                            let text = match session.document().subnets.is_empty() {
                                true => "There is nothing to go by yet. Add a subnet in the IP plan, or give one device an address such as 192.168.1.1/24.",
                                false => "No subnet has a free address for this device. Look in the IP plan.",
                            };
                            session.remark(text, cx);
                        }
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
        out.push(self.made_of(device, window, cx));
        out.push(self.connections(device, &document, cx));

        let look = vec![
            row().child(self.size_choice(ids, cx)).child(self.name_choice(ids, cx)).into_any_element(),
            self.layer_choice(cx).into_any_element(),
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
        // A design that is only a network says nothing of racks.
        if device.rack_id.is_some() || !document.racks.is_empty() {
            out.push(self.section("Rack", None, |_| rack, cx));
        }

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

        let mut place = vec![self.belongs_choice(ids, cx).into_any_element()];
        place.extend(self.belongs_hint(device, &document, cx));
        place.extend([self.place_choice(ids, window, cx), self.field(Field::Place, ids, window, cx)]);
        let rack = device.rack_id.as_ref().and_then(|r| document.racks.get(r.as_str()));
        if let (None, Some(at)) = (&device.location_id, rack.and_then(|r| r.location_id.as_ref())) {
            let text = format!("Its rack is in {}, so it is too.", places::path(&document, at));
            place.push(self.hint(text, cx));
        }
        out.push(self.section("Place", None, |_| place, cx));
        let notes = vec![
            writer::field(&self.session, Source::Description, &device.id, window, cx).into_any_element(),
            self.field(Field::Notes, ids, window, cx),
        ];
        out.push(self.section("Description and notes", None, |_| notes, cx));
        out
    }

    fn hint(&self, text: impl Into<SharedString>, cx: &App) -> AnyElement {
        div().text_xs().text_color(cx.theme().muted_foreground).child(text.into()).into_any_element()
    }

    /// What can be made for a device: its configuration and its labels.
    fn papers(&self, name: &SharedString, stands: bool, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, glyph: Icon, label: &'static str, event: InspectorEvent| {
            Button::new(id)
                .outline()
                .xsmall()
                .icon(icon(glyph))
                .label(label)
                .accessibility_label(format!("{label} for {name}"))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
        };
        let stands = stands && crate::between::has_floors(self.session.read(cx).document(), cx);
        div()
            .flex()
            .flex_wrap()
            .gap_1p5()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(button("config", Icon::Terminal, "Starter config", InspectorEvent::Config))
            .child(button("labels", Icon::QrLabel, "Labels", InspectorEvent::Labels))
            .when(stands, |el| {
                el.child(
                    Button::new("show-on-floor")
                        .debug_selector(|| "show-on-floor".into())
                        .outline()
                        .xsmall()
                        .icon(icon(Icon::Location))
                        .label(crate::ground::name())
                        .tooltip("Show where it stands")
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(crate::keys::ShowOnFloor), cx);
                        }),
                )
            })
            .into_any_element()
    }

    /// Where devices are in the tree of places.
    fn place_choice(&self, ids: &[Id], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let all = places::paths(self.session.read(cx).document());
        let none = all.is_empty();
        let picks = [Pick::new("", "No place of its own")]
            .into_iter()
            .chain(all.into_iter().map(|(id, path)| Pick::new(id.to_string(), path)))
            .collect();
        let chosen = self.device_choice(
            "place",
            "Place",
            ids,
            picks,
            |d| d.location_id.as_ref().map(|p| p.to_string()).unwrap_or_default().into(),
            |d, key| d.location_id = set(key).map(Id::from),
            cx,
        );
        let open = icon_button(
            "open-places",
            Icon::Location,
            if none { "Add places" } else { "Show the tree of places" },
        )
        .on_click(cx.listener(|_, _, _, cx| cx.emit(InspectorEvent::Places)));
        let el = row().items_end().child(chosen).child(div().flex_none().child(open)).into_any_element();
        self.pointed_out(&Spot::Place, &self.focus, el, window, cx)
    }

    /// Where the name is drawn: under the device, or above it on a line.
    fn name_choice(&self, ids: &[Id], cx: &App) -> Div {
        let picks = [("", "Under it"), ("24", "Just above"), ("60", "Raised"), ("110", "High above")]
            .map(|(k, l)| Pick::new(k, l));
        self.device_choice(
            "label-height",
            "Name position",
            ids,
            picks.into(),
            |d| match d.label_height {
                // The web app gives every device 12, which is where names usually go.
                Some(h) if h > 12. => match h {
                    ..42. => "24".into(),
                    ..85. => "60".into(),
                    _ => "110".into(),
                },
                _ => "".into(),
            },
            |d, key| d.label_height = key.parse().ok(),
            cx,
        )
    }

    fn type_choice(&self, ids: &[Id], cx: &App) -> Div {
        let picks = library::device_types()
            .map(|(kind, icon, name, also)| Pick {
                icon: Some(icon),
                also: also.into(),
                ..Pick::new(kind.as_str().to_owned(), name)
            })
            .collect();
        self.device_choice(
            "type",
            "Type",
            ids,
            picks,
            |d| word(d.device_type.as_str()),
            |d, key| d.set_type(key.into()),
            cx,
        )
    }

    /// The looks of the devices, as pictures to choose from. Devices of different types
    /// have none in common.
    fn look_choice(&self, ids: &[Id], window: &mut Window, cx: &App) -> Option<AnyElement> {
        let document = self.session.read(cx).document().clone();
        let devices: Vec<&Device> = ids.iter().filter_map(|id| document.devices.get(id.as_str())).collect();
        let kind = &devices.first()?.device_type;
        if !devices.iter().all(|d| d.device_type == *kind) {
            return None;
        }
        // A part made for a rack keeps the look it has there until another is chosen.
        let looks: Vec<&nexmap_model::Look> = kind.loose_looks().collect();
        if looks.is_empty() {
            return None;
        }
        let usual = looks[0].key;
        let now = |key: &str| devices.iter().all(|d| d.look_word().unwrap_or(usual) == key);
        let theme = cx.theme();
        let (line, hover, ring, spark) = (theme.border, theme.accent, theme.ring, Signal::of(cx).spark);
        let tiles: Vec<AnyElement> = looks
            .into_iter()
            .map(|look| {
                let on = now(look.key);
                let drawn = nexmap_art::Look::named(art(kind), Some(look.key));
                let image = self.sprites.borrow_mut().get(drawn, 36., window, cx);
                let (session, ids) = (self.session.clone(), ids.to_vec());
                div()
                    .id(look.key)
                    .debug_selector(|| format!("look-{}", look.key))
                    .tab_index(0)
                    .role(Role::RadioButton)
                    .aria_label(look.label)
                    .aria_selected(on)
                    .tooltip(move |window, cx| component::tooltip::Tooltip::new(look.label).build(window, cx))
                    .size(px(44.))
                    .p(px(3.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if on { spark } else { line })
                    .when(on, |el| el.bg(spark.opacity(0.08)))
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .focus_visible(move |el| el.border_color(ring))
                    .children(image.map(|i| img(i).size_full()))
                    .on_click(move |_, _, cx| {
                        session.update(cx, |session, cx| {
                            session.edit("Look", cx, |document| {
                                for id in &ids {
                                    document.devices.update(id.as_str(), |d| d.set_look(look.key));
                                }
                            })
                        });
                    })
                    .into_any_element()
            })
            .collect();
        let shown = match devices.iter().filter_map(|d| d.shown_look()).next() {
            Some(look) if now(look.key) => look.label,
            _ if devices.iter().any(|d| d.look_word().is_some() && d.known_look().is_none()) => {
                "Set by a newer version, so drawn as usual"
            }
            Some(look) if devices.len() == 1 => look.label,
            _ => "They differ",
        };
        // What such a device usually has, for those that have none of it. Only ever offered.
        let ports: usize = devices.iter().map(|d| d.look_offers().0).sum();
        let units: Vec<i32> = devices.iter().filter_map(|d| d.look_offers().1).collect();
        let offer = match (ports, units.as_slice()) {
            (0, []) => None,
            (0, [one]) => Some(format!("Set its height to {one}U")),
            (0, _) => Some("Set their heights".to_owned()),
            (n, []) => Some(format!("Add {n} ports")),
            (n, [one]) => Some(format!("Add {n} ports and set {one}U")),
            (n, _) => Some(format!("Add {n} ports and set their heights")),
        };
        let (session, ids) = (self.session.clone(), ids.to_vec());
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap_2()
                        .child(eyebrow("Look", cx))
                        .child(div().truncate().text_xs().text_color(theme.muted_foreground).child(shown)),
                )
                .child(
                    div()
                        .id("looks")
                        .role(Role::RadioGroup)
                        .aria_label("Look")
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(tiles),
                )
                .children(offer.map(|offer| {
                    Button::new("look-offer")
                        .outline()
                        .xsmall()
                        .icon(icon(Icon::Plus))
                        .label(offer)
                        .tooltip("What one like this usually has. Nothing you have set is changed.")
                        .on_click(move |_, _, cx| {
                            session.update(cx, |session, cx| {
                                session.edit("Add ports", cx, |document| {
                                    for id in &ids {
                                        document.devices.update(id.as_str(), take_offers);
                                    }
                                })
                            });
                        })
                }))
                .into_any_element(),
        )
    }

    fn status_choice(&self, ids: &[Id], cx: &App) -> Div {
        let named = [
            (Lifecycle::Planned, "Planned"),
            (Lifecycle::Active, "Active"),
            (Lifecycle::Maintenance, "Under maintenance"),
            (Lifecycle::Decommissioned, "Taken out of use"),
        ]
        .map(|(s, label)| Pick::new(s.as_str().to_owned(), label));
        let picks = [Pick::new("", "Not set, counts as in use")].into_iter().chain(named).collect();
        self.device_choice(
            "status",
            "Status",
            ids,
            picks,
            |d| word(d.status.as_ref().map_or("", Lifecycle::as_str)),
            |d, key| d.status = (!key.is_empty()).then(|| key.into()),
            cx,
        )
    }

    /// On the network, in the rack, or both. What nobody has said is worked out, and says
    /// how it came out.
    fn belongs_choice(&self, ids: &[Id], cx: &App) -> Div {
        let document = self.session.read(cx).document();
        let mut usual = ids.iter().filter_map(|id| document.devices.get(id.as_str())).map(Belongs::usual);
        let first = usual.next().filter(|first| usual.all(|u| u == *first));
        let auto = match first {
            Some(b) => format!("Automatic ({})", worked_out(b)),
            None => "Automatic".into(),
        };
        let picks = [Pick::new("", auto)].into_iter();
        let picks = picks.chain(Belongs::ALL.map(|b| Pick::new(b.role().to_string(), b.label()))).collect();
        self.device_choice(
            "belongs",
            "Belongs",
            ids,
            picks,
            |d| Belongs::chosen(d).map_or(SharedString::default(), |b| b.role().to_string().into()),
            |d, key| d.topology_role = (!key.is_empty()).then(|| key.into()),
            cx,
        )
    }

    /// Why a device without links is no finding, or is one.
    fn belongs_hint(
        &self,
        device: &Device,
        document: &Document,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let linked = document.links.iter().any(|l| l.touches(&device.id));
        let cabled = document
            .rack_cables
            .iter()
            .any(|c| c.a_end.device_id == device.id || c.b_end.device_id == device.id);
        let text = match (Belongs::of(device), linked, cabled) {
            (Belongs::Rack, false, _) => "It needs no links on the diagram, so having none is no finding.",
            (Belongs::Rack, true, _) => "It has links on the diagram all the same. They stay.",
            (_, false, true) => "It is cabled in the rack, but has no link on the diagram yet.",
            _ => return None,
        };
        let hint = self.hint(text, cx);
        if linked || !cabled || Belongs::of(device) == Belongs::Rack {
            return Some(hint);
        }
        let lines = plan_lines(document, &device.id);
        let count = lines.between.len();
        if count == 0 {
            return Some(hint);
        }
        let label = if count == 1 { "Draw its link".into() } else { format!("Draw its {count} links") };
        let draw = Button::new("draw-lines")
            .debug_selector(|| "draw-lines".into())
            .outline()
            .xsmall()
            .icon(icon(Icon::Cable))
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.session.update(cx, |session, cx| {
                    session.edit("Draw links", cx, |document| {
                        lines.apply(document);
                    });
                });
            }));
        Some(div().flex().flex_col().items_start().gap_1p5().child(hint).child(draw).into_any_element())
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

    /// What it runs, what is inside it, and whatever else a sheet says of a machine.
    fn made_of(&self, device: &Device, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use DeviceType::*;
        let ids = std::slice::from_ref(&device.id);
        let wifi = !device.wifi.is_empty()
            || matches!(device.device_type, AccessPoint | WirelessController | Router | CellularRouter);
        let storage = !device.pools.is_empty() || matches!(device.device_type, Nas | Storage | Server);
        let mut all: Vec<AnyElement> = offers(&self.session, &device.id, cx).into_iter().collect();
        all.push(
            row()
                .child(self.field(Field::Hostname, ids, window, cx))
                .child(self.field(Field::System, ids, window, cx))
                .into_any_element(),
        );
        all.push(self.field(Field::Inside, ids, window, cx));
        if storage {
            all.push(self.field(Field::Storage, ids, window, cx));
        }
        if wifi {
            all.push(self.field(Field::WifiNames, ids, window, cx));
        }
        self.section("System and hardware", None, |_| all, cx)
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
    fn findings(&self, id: &Id, cx: &mut Context<Self>) -> Option<AnyElement> {
        let issues = self.analysis.read(cx).issues.clone();
        // On a floor what it is joined to stands right over this.
        let told = |i: &&Issue| self.on_floors && i.code == Code::DisconnectedDevice;
        let about: Vec<&Issue> =
            issues.iter().filter(|i| i.objects.contains(id) && !told(i)).take(4).collect();
        if about.is_empty() {
            return None;
        }
        let document = self.session.read(cx).document();
        let theme = cx.theme();
        let (border, hover, ring) = (theme.border, theme.accent, theme.ring);
        Some(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .px_2()
                .py_2()
                .border_b_1()
                .border_color(border)
                .children(about.into_iter().enumerate().map(|(i, issue)| {
                    let tone = tone_of(issue.severity());
                    let spot = spot(document, issue, id);
                    div()
                        .id(ElementId::Name(format!("finding-{i}").into()))
                        .flex()
                        .gap_2()
                        .px_1()
                        .py_0p5()
                        .text_xs()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(transparent_black())
                        .child(div().mt(px(5.)).size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                        .child(div().min_w_0().child(issue.message.clone()))
                        .when_some(spot, |el, spot| {
                            el.tab_index(0)
                                .role(Role::Button)
                                .aria_label(format!("{} Go to the field", issue.message))
                                .cursor_pointer()
                                .hover(|el| el.bg(hover))
                                .focus_visible(|el| el.border_color(ring))
                                .on_click(cx.listener(move |this, _, _, cx| this.point_out(spot.clone(), cx)))
                        })
                }))
                .into_any_element(),
        )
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
        let with = |id: &Id, name: &str| {
            let mut link = link.clone();
            let end = if source {
                (&mut link.source_iface_id, &mut link.source_interface)
            } else {
                (&mut link.target_iface_id, &mut link.target_interface)
            };
            (*end.0, *end.1) = (Some(id.clone()), Some(name.to_owned()));
            link
        };
        // Ports with anything at them, as only those have to be looked at closely.
        let own = device.map(|d| &d.id);
        let lines = document.links.iter().flat_map(|l| {
            [(&l.source_id, l.source_iface_id.as_ref()), (&l.target_id, l.target_iface_id.as_ref())]
        });
        let cables = document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]);
        let ends = lines.chain(cables.map(|e| (&e.device_id, Some(&e.iface_id))));
        let used: std::collections::HashSet<&Id> =
            ends.filter(|(d, _)| Some(*d) == own).filter_map(|(_, p)| p).collect();
        let in_use = |p: &nexmap_model::Interface| {
            [Some(&p.id), p.through_to.as_ref()].into_iter().flatten().any(|p| used.contains(p))
                && taken_by(document, link, source, &p.id).is_some()
        };
        picks.extend(ports.iter().map(|p| {
            let with = with(&p.id, &p.name);
            let label = match fit::check_link(document, &with) {
                Err(_) => format!("{} (does not fit)", p.name),
                Ok(()) if in_use(p) => format!("{} (in use)", p.name),
                Ok(()) if fit::link_between(document, &with).is_some() => {
                    format!("{} (with something in between)", p.name)
                }
                Ok(()) => p.name.clone(),
            };
            Pick::new(p.id.to_string(), label)
        }));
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
        let assigned = if source { &link.source_iface_id } else { &link.target_iface_id };
        let path = device.zip(assigned.as_ref()).and_then(|(d, p)| Some((d, d.interface(p.as_str())?)));
        let on = path.and_then(|(d, p)| leads_on(document, &d.id, &p.id));
        let path = path.map(|(d, p)| port_path(document, d, p));
        let muted = cx.theme().muted_foreground;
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
                        let (mut misfit, mut taken) = (None, None);
                        session.edit("Port", cx, |document| {
                            let Some(mut changed) = document.links.get(id.as_str()).cloned() else { return };
                            {
                                let l = &mut changed;
                                let (id, name) = match port {
                                    Some((id, name)) => (Some(Id::from(id)), Some(name)),
                                    None => (None, None),
                                };
                                if source {
                                    (l.source_iface_id, l.source_interface) = (id, name);
                                } else {
                                    (l.target_iface_id, l.target_interface) = (id, name);
                                }
                            }
                            let port =
                                if source { &changed.source_iface_id } else { &changed.target_iface_id };
                            taken = port.as_ref().and_then(|p| taken_by(document, &changed, source, p));
                            match fit::check_link(document, &changed) {
                                Ok(()) => drop(document.links.insert(changed)),
                                Err(why) => misfit = Some(why),
                            }
                        });
                        if let Some(why) = misfit {
                            session.remark(why.to_string(), cx);
                        } else if let Some(taken) = taken {
                            // It may be meant, as when a line is drawn anew before the old one goes.
                            session.remark(format!("That port has {taken} already."), cx);
                        }
                    });
                },
            ))
            .children(path.map(|p| div().font_family(MONO).text_size(px(10.5)).text_color(muted).child(p)))
            .children(on.map(|on| div().text_xs().text_color(muted).child(format!("On to {on}"))))
    }

    /// What goes in between the two ports of a link, where that takes something.
    fn between(&self, link: &Link, cx: &mut Context<Self>) -> Option<AnyElement> {
        let document = self.session.read(cx).document();
        fit::link_between(document, link)?;
        let fit::Answer::Between(between) = ask_link(document, link)? else { return None };
        let answers = ways::answers(&between);
        let as_is = link.as_is == Some(true);
        let chosen = if as_is { answers.len() - 1 } else { usize::MAX };
        let (session, id) = (self.session.clone(), link.id.clone());
        let keys: Vec<&'static str> = answers.iter().map(|a| a.key).collect();
        let own = between.clone();
        let choose = move |at: usize, _: &mut Window, cx: &mut App| {
            let Some(key) = keys.get(at) else { return };
            let way = own.way(key).cloned();
            session.update(cx, |session, cx| {
                let mut made = None;
                session.edit("Put in what is missing", cx, |d| {
                    made = super::with_room(d, |d| settle_link(d, &id, way.as_ref()));
                });
                if let Some(converter) = made.and_then(|m| m.converter) {
                    session.reveal(vec![converter], cx);
                }
            });
            audio::play(Sound::Connect, cx);
        };
        let body = vec![
            div().text_xs().child(between.why()).into_any_element(),
            ways::list("link-way", &answers, chosen, choose, cx).into_any_element(),
        ];
        let name = if as_is { "Connected as it is" } else { "Needs something in between" };
        Some(self.section(name, None, |_| body, cx))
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
        let ends = row()
            .child(self.port_choice(link, true, cx))
            .child(self.port_choice(link, false, cx))
            .into_any_element();
        let ends = vec![self.pointed_out(&Spot::Ends, &self.focus, ends, window, cx)];
        out.push(self.section("Ends", None, |_| ends, cx));
        out.extend(self.between(link, cx));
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
        let document = self.session.read(cx).document().clone();
        let outside =
            |id: &Id| document.devices.get(id.as_str()).is_some_and(|d| d.device_type == DeviceType::Isp);
        let mut more = more;
        if outside(&link.source_id)
            || outside(&link.target_id)
            || link.speed_down.is_some()
            || link.speed_up.is_some()
        {
            more.push(
                row()
                    .child(self.field(Field::SpeedDown, ids, window, cx))
                    .child(self.field(Field::SpeedUp, ids, window, cx))
                    .into_any_element(),
            );
        }
        let (session, id) = (self.session.clone(), link.id.clone());
        more.push(
            Switch::new("link-poe")
                .small()
                .checked(nexmap_engine::topology::carries_power(link))
                .label("Power over the cable")
                .on_change(move |on, _, cx| {
                    let on = *on;
                    session.update(cx, |session, cx| {
                        session.edit("Power over the cable", cx, |document| {
                            document.links.update(id.as_str(), |l| l.poe = Some(on));
                        })
                    });
                    audio::play(Sound::Toggle, cx);
                })
                .into_any_element(),
        );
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
            ObjectContent::Text { font_size, color, anchor, leader, .. } => {
                let (one, two, three, lines) = (edit.clone(), edit.clone(), edit.clone(), edit);
                let sizes = [("11", "Small"), ("13", "Normal"), ("16", "Large"), ("22", "Very large")]
                    .map(|(k, l)| Pick::new(k, l));
                let mut body = vec![
                    writer::field(&self.session, Source::Note, &object.id, window, cx).into_any_element(),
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
                if anchor.is_some() {
                    body.extend(self.leader(leader.as_ref(), lines, cx));
                }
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

    /// How the line from a note to what it points at is drawn.
    fn leader(
        &self,
        now: Option<&Leader>,
        edit: impl Fn(&'static str, &mut App, &dyn Fn(&mut ObjectContent)) + Clone + 'static,
        cx: &App,
    ) -> Vec<AnyElement> {
        // Changing one part of the line keeps the rest of it.
        let change = move |cx: &mut App, change: &dyn Fn(&mut Leader)| {
            edit("Pointer line", cx, &|content| {
                if let ObjectContent::Text { leader, color, .. } = content {
                    let usual = || Leader {
                        color: color.clone().unwrap_or_else(|| "#737373".into()),
                        dash: Dash::Dashed,
                        width: 1.25,
                    };
                    change(leader.get_or_insert_with(usual));
                }
            });
        };
        let (line, wide, hue) = (change.clone(), change.clone(), change);
        let lines = [("dashed", "Dashed"), ("dotted", "Dotted"), ("solid", "Solid")];
        let widths = [("1.25", "Thin"), ("2", "Normal"), ("3.5", "Thick")];
        let dash = now.map_or("dashed".into(), |l| word(l.dash.as_str()));
        let width = now.map_or(1.25, |l| l.width).to_string();
        let ink = now.and_then(|l| Ink::parse(&l.color));
        vec![
            row()
                .child(choice(
                    "leader-line",
                    "Pointer line",
                    Some(dash),
                    lines.map(|(k, l)| Pick::new(k, l)).into(),
                    cx,
                    move |key, _, cx| line(cx, &|l| l.dash = key.as_ref().into()),
                ))
                .child(choice(
                    "leader-width",
                    "Its thickness",
                    Some(width.into()),
                    widths.map(|(k, l)| Pick::new(k, l)).into(),
                    cx,
                    move |key, _, cx| wide(cx, &|l| l.width = key.parse().unwrap_or(l.width)),
                ))
                .into_any_element(),
            choice(
                "leader-colour",
                "Its colour",
                Some(ink.map_or("As the note".into(), |i| {
                    let named =
                        CHOICES.iter().find(|(_, hex)| Ink::parse(hex).is_some_and(|c| c.hex() == i.hex()));
                    named.map_or("Its own".into(), |(_, hex)| (*hex).into())
                })),
                CHOICES.iter().map(|(name, hex)| Pick::new(*hex, *name)).collect(),
                cx,
                move |key, _, cx| hue(cx, &|l| l.color = key.to_string()),
            )
            .into_any_element(),
        ]
    }

    fn several(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let session = self.session.read(cx);
        let count = session.selection().len();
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
        if self.on_floors {
            // What is chosen and how it is laid out is said over it, for the floor.
            let mut out = vec![self.papers(&plural(devices.len(), "device").into(), false, cx)];
            let document = self.session.read(cx).document();
            let is_in = |d: &&Device| d.rack_id.as_ref().is_some_and(|r| self.cabinets.contains(r));
            let inside = document.devices.iter().filter(is_in).map(|d| d.id.clone());
            let inside: Vec<Id> = inside.filter(|id| !devices.contains(id)).collect();
            let shared = self.shared(&devices, &inside, window, cx);
            out.push(self.section(CHANGE_ALL, None, |_| shared, cx));
            return out;
        }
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
            let mut shared = self.shared(&devices, &[], window, cx);
            shared.push(
                row()
                    .child(self.size_choice(&devices, cx))
                    .child(self.name_choice(&devices, cx))
                    .into_any_element(),
            );
            let title = SharedString::from(format!("{} devices", devices.len()));
            out.push(self.papers(&title, false, cx));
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

    /// What several devices can be given at once, wherever they are drawn. What is `inside` the
    /// chosen cabinets goes along in status and owner, and stays what it is otherwise.
    fn shared(
        &self,
        devices: &[Id],
        inside: &[Id],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let all = sorted(devices.iter().chain(inside).cloned().collect());
        let mut out = vec![self.type_choice(devices, cx).into_any_element()];
        out.extend(self.look_choice(devices, window, cx));
        out.extend([
            row()
                .child(self.field(Field::Vendor, devices, window, cx))
                .child(self.field(Field::Model, devices, window, cx))
                .into_any_element(),
            self.field(Field::Role, devices, window, cx),
            self.status_choice(&all, cx).into_any_element(),
            self.belongs_choice(devices, cx).into_any_element(),
            self.place_choice(devices, window, cx),
            row()
                .child(self.field(Field::Place, devices, window, cx))
                .child(self.field(Field::Owner, &all, window, cx))
                .into_any_element(),
        ]);
        if !inside.is_empty() {
            let what = if inside.len() == 1 { "the device" } else { "the devices" };
            let racks = if self.cabinets.len() == 1 { "cabinet" } else { "cabinets" };
            let words =
                format!("Status and owner also go for {what} in the chosen {racks} ({}).", inside.len());
            out.push(
                div()
                    .debug_selector(|| "change-inside".into())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(words)
                    .into_any_element(),
            );
        }
        out
    }

    /// With nothing selected: the project, and what to do next.
    fn project(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let document = self.session.read(cx).document().clone();
        let analysis = self.analysis.read(cx);
        let (issues, health, ready) = (analysis.issues.clone(), analysis.health.clone(), analysis.ready);
        let said = analysis.soundness;
        let project = [Id::from("project")];
        let theme = cx.theme();
        let (muted, border, hover, ring) = (theme.muted_foreground, theme.border, theme.accent, theme.ring);
        let about = vec![
            self.field(Field::ProjectName, &project, window, cx),
            self.field(Field::ProjectDescription, &project, window, cx),
        ];
        let on = cx.theme().background;
        let shown = self.logo.borrow_mut().badge("inspector-logo", &document, on, (170., 34.), window, cx);
        let organisation =
            document.project.logo.as_ref().and_then(|logo| logo.organisation.clone()).unwrap_or_default();
        let logo = vec![
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap_2()
                .children(shown)
                .when(!organisation.is_empty(), |el| {
                    // A file from elsewhere can have any length of it.
                    el.child(div().w_full().text_xs().text_color(muted).line_clamp(2).child(organisation))
                })
                .child(marked(
                    "tour-logo",
                    Button::new("edit-logo")
                        .debug_selector(|| "edit-logo".into())
                        .outline()
                        .small()
                        .label(if document.has_logo() { "Change the logo" } else { "Add a logo" })
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(EditLogo), cx)),
                ))
                .into_any_element(),
        ];
        let figure = |name: &'static str, value: String, said: Option<Soundness>| {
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
                        .flex()
                        .items_baseline()
                        .gap_1p5()
                        .when_some(said, |el, said| el.text_color(said.tone.colour(cx)))
                        .child(motion::figure(name, value, move |text, glow| {
                            div()
                                .text_size(px(18.))
                                .line_height(px(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .rounded(px(3.))
                                .bg(ring.opacity(0.28 * glow))
                                .child(text)
                                .into_any_element()
                        }))
                        .when_some(said.filter(|said| !said.early), |el, said| {
                            el.child(div().min_w_0().truncate().text_xs().child(said.word))
                        }),
                )
        };
        let soundness = (ready && !document.links.is_empty()).then_some(said);
        let score = match soundness {
            None => "None".to_owned(),
            Some(_) if health.not_known => "Not known".to_owned(),
            Some(said) if said.early => "Not yet".to_owned(),
            Some(_) => health.score.to_string(),
        };
        let numbers = vec![
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(figure(
                    "Devices",
                    document.devices.iter().filter(|d| !d.is_parked()).count().to_string(),
                    None,
                ))
                .child(figure("Links", document.links.len().to_string(), None))
                .child(figure("Subnets", document.subnets.len().to_string(), None))
                .child(figure("Soundness", score, soundness))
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
        let no_power = self.analysis.read(cx).no_power_words().filter(|_| ready).map(|words| {
            let words = format!("{words}.");
            div()
                .id("next-power")
                .debug_selector(|| "next-power".into())
                .tab_index(0)
                .role(Role::Button)
                .aria_label(format!("{words} Show them"))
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
                .child(div().mt(px(5.)).size(px(6.)).flex_none().rounded_full().bg(muted))
                .child(div().min_w_0().child(words))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(InspectorEvent::WithoutPower)))
                .into_any_element()
        });
        let next: Vec<AnyElement> = next.into_iter().chain(no_power).collect();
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
        let advice = soundness.filter(Soundness::has_advice).map(|said| self.advice(&health, said, cx));
        let next = next.into_iter().chain(advice).collect();
        let tasks = watch::list(self.tasks.as_ref(), None, cx);
        let mut out = vec![self.section("Project", None, |_| about, cx)];
        if !tasks.is_empty() {
            out.push(self.section("Tasks", None, |_| tasks, cx));
        }
        out.extend([
            self.section("Logo", None, |_| logo, cx),
            self.section("At a glance", None, |_| numbers, cx),
            self.section("Next", None, |_| next, cx),
        ]);
        out
    }
}

impl Inspector {
    /// What would raise the soundness most. It is advice and not a fault, and says so.
    fn advice(&self, health: &HealthReport, said: Soundness, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // A small network is told what matters most, and not lectured.
        let most = if said.tone == Tone::Neutral { 1 } else { 3 };
        let raises = health.issues.iter().filter(|issue| issue.code != Code::ScanDerived);
        let rows: Vec<AnyElement> = raises
            .take(most)
            .enumerate()
            .map(|(n, issue)| {
                let worth_it = issue.code == Code::SinglePointOfFailure && !said.at_home;
                let weak = issue.objects.first().filter(|id| {
                    worth_it && nexmap_advice::Twins::new(self.session.read(cx).document()).help(id)
                });
                let session = self.session.clone();
                let backup = weak.cloned().map(move |id| {
                    Button::new(ElementId::Name(format!("raise-{n}").into()))
                        .outline()
                        .xsmall()
                        .label("Add a backup")
                        .on_click(move |_, _, cx| {
                            session.update(cx, |session, cx| session.add_twin(&id, cx));
                        })
                });
                div()
                    .debug_selector(move || format!("advice-{n}"))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_1()
                    .child(issue.message.clone())
                    .children(
                        backup.map(|backup| div().debug_selector(move || format!("raise-{n}")).child(backup)),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_1()
            .text_xs()
            .child(
                div()
                    .text_color(muted)
                    .child(said.says.unwrap_or("If something fails, these would help most:")),
            )
            .children(rows)
            .into_any_element()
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
