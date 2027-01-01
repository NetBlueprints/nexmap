//! The palette of devices, and the design's layers.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Device as Art, Icon, Look};
use nexmap_model::{Device, DeviceType, Id, Layer};

use super::{
    fields::{self, Field, icon_button},
    hardware::{HARDWARE, Hardware},
    picker::Choice,
    session::{Event, Session},
    sprites::{Finish, Sprites},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    settings,
    theme::MONO,
    ui::eyebrow,
};

pub(crate) const GROUPS: [(&str, &[DeviceType]); 12] = {
    use DeviceType::*;
    [
        ("Common", &[Router, Switch, Firewall, AccessPoint, Server, Cloud, EndUser, Generic]),
        (
            "Network",
            &[
                WirelessController,
                LoadBalancer,
                Modem,
                Isp,
                SdwanEdge,
                CellularRouter,
                MediaConverter,
                PoeInjector,
                NetworkTap,
                KvmSwitch,
                TimeServer,
                PhoneSystem,
            ],
        ),
        ("Security", &[IntrusionDetection, AccessControl, WebFirewall, Proxy]),
        ("Compute and storage", &[Vm, Container, Storage, Nas]),
        ("Endpoints", &[Laptop, Mobile, IpPhone, Printer, Iot, Camera]),
        ("Physical", &[Rack, PatchPanel, Ups]),
        ("Carrier and radio", &[Ont, Olt, Dslam, OpticalMux, SatelliteTerminal, MicrowaveLink, BaseStation]),
        (
            "Shop, sound and screen",
            &[
                PointOfSale,
                DigitalSign,
                Tv,
                ConferenceUnit,
                Projector,
                SetTopBox,
                MediaPlayer,
                Speaker,
                VideoRecorder,
            ],
        ),
        (
            "Building and industry",
            &[Plc, Machine, IotGateway, Sensor, Meter, EvCharger, DoorController, Intercom],
        ),
        ("Home", &[SmartSpeaker, Thermostat, Doorbell, Light, GameConsole, Wearable, Appliance]),
        (
            "Cloud",
            &[
                Vpc,
                CloudSubnet,
                InternetGateway,
                NatGateway,
                RouteTable,
                SecurityGroup,
                VpnGateway,
                Kubernetes,
                ManagedDb,
                ObjectStorage,
            ],
        ),
        (
            "Software and services",
            &[
                WebApp,
                ApiGateway,
                Serverless,
                Queue,
                MessageBroker,
                Cache,
                Cdn,
                Dns,
                Identity,
                SecretStore,
                Monitoring,
                MailServer,
                Repository,
            ],
        ),
    ]
};

/// Groups that start closed, so that what most drawings need is not far down.
const CLOSED: [&str; 5] =
    ["Carrier and radio", "Shop, sound and screen", "Building and industry", "Home", "Software and services"];

/// Other words people look for a device by.
fn also(kind: &DeviceType) -> &'static str {
    use DeviceType::*;
    match kind {
        EndUser => "pc computer workstation desktop imac",
        Router => "gateway",
        Server => "hypervisor host proxmox esxi virtualization homelab computer",
        Laptop => "notebook computer dock docking station macbook",
        Modem => "cable dsl vdsl docsis broadband",
        Isp => "internet provider wan carrier line",
        AccessPoint => "wifi wi-fi wireless ap wlan hotspot",
        WirelessController => "wifi wi-fi wlc",
        LoadBalancer => "adc lb",
        IpPhone => "voip telephone",
        Mobile => "phone tablet smartphone",
        Iot => "sensor smart home",
        Nas => "file share storage synology qnap truenas unraid diskstation",
        Storage => "san disk array",
        Camera => "cctv",
        Kubernetes => "k8s cluster",
        ManagedDb => "database sql",
        ObjectStorage => "bucket blob s3",
        Vm => "virtual machine guest",
        Generic => "other box",
        Ups => "battery power",
        Firewall => "security pfsense opnsense gateway",
        SdwanEdge => "sdwan branch wan",
        CellularRouter => "4g 5g lte mobile",
        MediaConverter => "fibre fiber copper transceiver",
        PoeInjector => "power over ethernet midspan",
        NetworkTap => "span mirror packet broker",
        KvmSwitch => "keyboard screen mouse console ip-kvm pikvm remote",
        TimeServer => "ntp ptp clock",
        PhoneSystem => "pbx voip call manager",
        SatelliteTerminal => "vsat dish",
        MicrowaveLink => "radio bridge point-to-point wireless",
        BaseStation => "cell tower mast 4g 5g lte antenna",
        Dslam => "dsl access exchange",
        Olt => "fibre fiber gpon pon optical line terminal",
        Ont => "fibre fiber modem onu gpon optical network terminal",
        OpticalMux => "dwdm cwdm wdm roadm transport",
        IntrusionDetection => "ids ips prevention security",
        AccessControl => "nac 802.1x posture security",
        WebFirewall => "waf application security",
        Proxy => "forward reverse gateway",
        PointOfSale => "pos till cash register shop card reader payment",
        DigitalSign => "signage display screen",
        Tv => "television screen",
        ConferenceUnit => "video meeting room",
        Projector => "beamer meeting room",
        SetTopBox => "stb streaming tv",
        MediaPlayer => "signage streaming audio amplifier",
        Speaker => "pa paging audio",
        VideoRecorder => "nvr dvr cctv",
        Plc => "controller automation scada rtu",
        Machine => "robot cnc factory",
        IotGateway => "lorawan zigbee z-wave thread matter coordinator hub bridge smart home edge",
        Sensor => "detector iot",
        Meter => "electricity power",
        EvCharger => "electric car charging",
        DoorController => "access badge lock",
        Intercom => "door entry",
        SmartSpeaker => "voice assistant",
        Thermostat => "heating hvac",
        Doorbell => "door video",
        Light => "lamp lighting",
        GameConsole => "gaming",
        Wearable => "smartwatch fitness",
        Appliance => "kitchen white goods",
        WebApp => "website site frontend",
        ApiGateway => "rest endpoint",
        Serverless => "function lambda",
        Queue => "messages jobs",
        MessageBroker => "event bus stream pub sub",
        Cache => "memory key value",
        Cdn => "content delivery edge",
        Dns => "names resolver",
        Identity => "sso directory login ldap",
        SecretStore => "vault keys passwords",
        Monitoring => "metrics alerts logs siem",
        MailServer => "email smtp",
        Repository => "git code registry",
        Rack => "cabinet enclosure comms data network server frame",
        _ => "",
    }
}

pub fn art(kind: &DeviceType) -> Art {
    Art::from_slug(kind.as_str()).unwrap_or(Art::Generic)
}

/// How a device is drawn: its type, in the look it has. One from a newer version is
/// drawn as usual.
pub fn look(device: &Device) -> Look {
    Look::named(art(&device.device_type), device.drawn_look())
}

/// What a device is in a few words: `Camera`, or `Camera, dome` when it does not look
/// as usual.
pub fn described(device: &Device) -> String {
    let kind = match Art::from_slug(device.device_type.as_str()) {
        Some(art) => art.label(),
        None => device.device_type.as_str(),
    };
    device.known_look().map_or_else(|| kind.to_owned(), |look| titled(kind, look))
}

/// `Camera, dome`. Names that are all capitals or figures keep them.
fn titled(kind: &str, look: &nexmap_model::Look) -> String {
    // These two are no kind of UPS.
    if look.is_no_ups() {
        return look.label.to_owned();
    }
    let word = look.label.split(' ').next().unwrap_or_default();
    let plain = word.len() > 1 && word.chars().skip(1).all(|c| !c.is_uppercase() && !c.is_ascii_digit());
    let mut label = look.label.to_owned();
    if plain && let Some(first) = label.get_mut(..1) {
        first.make_ascii_lowercase();
    }
    format!("{kind}, {label}")
}

/// What a word means to most people, where the names alone would put something else first: a
/// cabinet is a rack, and not the box of a provider in the street. Only the order goes by it.
const MEANT: [(&str, &str); 5] = [
    ("cabinet", "rack"),
    ("enclosure", "rack"),
    ("card reader", "pos/card"),
    ("card reader", "door-controller/reader"),
    ("card terminal", "pos/card"),
];

/// Whether a choice is what is mostly meant by what is typed, also while it is not all there yet. The
/// best at 0.
pub(super) fn meant(key: &str, typed: &str) -> usize {
    let own = MEANT.iter().position(|(word, own)| {
        *own == key && (*word == typed || typed.len() >= 5 && word.starts_with(typed))
    });
    own.unwrap_or(MEANT.len())
}

/// How well a name fits what was typed, the best at 0. The last word of a name says what
/// a thing is: an IP phone is a phone, and a phone system is not.
pub(super) fn fit(name: &str, also: &str, typed: &str) -> u8 {
    let name = name.to_lowercase();
    let last = name.rsplit([' ', ',']).next().unwrap_or_default();
    let known = also.split(' ').any(|word| word == typed);
    match typed {
        // Nothing typed yet, so all are as good.
        "" => 0,
        _ if name == typed => 0,
        _ if last == typed => 1,
        _ if name.strip_prefix(typed).is_some_and(|rest| rest.starts_with([' ', ','])) => 2,
        // A short name such as AP comes before an API gateway. "Desk" is a desktop first, and
        // not one look of a phone.
        _ if known && !name.contains(',') => 3,
        _ if name.starts_with(typed) => 4,
        _ if name.contains(typed) => 5,
        _ if known => 6,
        _ => 7,
    }
}

/// What to add: a type of device, and which of its looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub device_type: DeviceType,
    /// Nothing means the one chosen last time.
    pub look: Option<&'static str>,
}

impl From<DeviceType> for Kind {
    fn from(device_type: DeviceType) -> Self {
        Self { device_type, look: None }
    }
}

impl Kind {
    /// Reads the key of a [`Choice`], such as `camera` or `camera/dome`.
    pub fn from_key(key: &str) -> Self {
        let (kind, look) = key.split_once('/').unwrap_or((key, ""));
        let device_type = DeviceType::from(kind);
        let look = device_type.look(look).map(|look| look.key);
        Self { device_type, look }
    }

    /// The key it is read from.
    pub fn key(&self) -> String {
        match self.look {
            Some(look) => format!("{}/{look}", self.device_type.as_str()),
            None => self.device_type.as_str().to_owned(),
        }
    }

    /// Settles on the look last chosen for this type, unless it has one already.
    pub fn as_last_time(self, cx: &App) -> Self {
        let last =
            |kind: &DeviceType| settings::with(cx, |s| Some(kind.look(s.looks.get(kind.as_str())?)?.key));
        Self { look: self.look.or_else(|| last(&self.device_type)), ..self }
    }

    /// Makes its look the one to start from next time.
    pub fn remember(&self, cx: &mut App) {
        let Some(look) = self.look else { return };
        // Whoever adds a UPS after a power strip means a UPS.
        if self.device_type.look(look).is_some_and(nexmap_model::Look::is_no_ups) {
            return;
        }
        let kind = self.device_type.as_str().to_owned();
        if settings::with(cx, |s| s.looks.get(&kind).map(String::as_str) != Some(look)) {
            settings::change(cx, |s| drop(s.looks.insert(kind, look.to_owned())));
        }
    }

    fn drawn(&self) -> Look {
        Look::named(art(&self.device_type), self.look)
    }

    /// Whether its look has just this name.
    fn is_called(&self, name: &str) -> bool {
        let look = self.look.and_then(|key| self.device_type.look(key));
        look.is_some_and(|look| look.label.eq_ignore_ascii_case(name))
    }

    fn label(&self) -> String {
        let kind = art(&self.device_type).label();
        let look = self.look.and_then(|key| self.device_type.look(key));
        look.map_or_else(|| kind.to_owned(), |look| titled(kind, look))
    }
}

/// Every device type and then every look, for picking one by typing.
pub fn choices() -> Vec<Choice> {
    let choice = |group: &'static str, kind: &DeviceType| Choice {
        key: kind.as_str().to_owned().into(),
        icon: Some(art(kind).icon()),
        title: art(kind).label().into(),
        detail: group.into(),
        also: also(kind).into(),
        deep: false,
    };
    let kinds = GROUPS.iter().flat_map(|(group, kinds)| kinds.iter().map(|k| choice(group, k)));
    let looks = device_looks().map(|(kind, icon, title, also)| Choice {
        key: kind.key().into(),
        icon: Some(icon),
        title: title.into(),
        detail: "".into(),
        also,
        deep: true,
    });
    kinds.chain(looks).collect()
}

/// Every device type, with its icon, its name and other words for it.
pub fn device_types() -> impl Iterator<Item = (DeviceType, Icon, &'static str, &'static str)> {
    let kinds = GROUPS.iter().flat_map(|(_, kinds)| kinds.iter());
    kinds.map(|k| (k.clone(), art(k).icon(), art(k).label(), also(k)))
}

/// Every look of every type that has a choice of them, in the same way.
pub fn device_looks() -> impl Iterator<Item = (Kind, Icon, String, String)> {
    GROUPS.iter().flat_map(|(_, kinds)| kinds.iter()).flat_map(|kind| {
        kind.loose_looks().map(move |look| {
            let name = art(kind).label();
            let words = format!("{} {} {name} {}", look.label, look.also, also(kind)).to_lowercase();
            let this = Kind { device_type: kind.clone(), look: Some(look.key) };
            (this, art(kind).icon(), titled(name, look), words)
        })
    })
}

pub fn device_icon(kind: &DeviceType) -> Icon {
    art(kind).icon()
}

/// A device being dragged out of the palette.
#[derive(Clone)]
pub struct Carried {
    pub kind: Kind,
    pub hardware: Option<&'static Hardware>,
}

impl Carried {
    fn hardware(hardware: &'static Hardware) -> Self {
        let kind = Kind { device_type: hardware.device_type(), look: Some(hardware.look) };
        Self { kind, hardware: Some(hardware) }
    }
}

struct Ghost(Carried, Rc<RefCell<Sprites>>);

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let image = self.1.borrow_mut().get(self.0.kind.drawn(), 72., window, cx);
        div().size(px(72.)).opacity(0.85).children(image.map(|i| img(i).size_full()))
    }
}

pub enum LibraryEvent {
    Add(Carried),
}

pub struct Library {
    session: Entity<Session>,
    search: Entity<InputState>,
    sprites: Rc<RefCell<Sprites>>,
    folded: Vec<&'static str>,
    /// The type whose looks are shown.
    open: Option<DeviceType>,
    /// The first of those looks, and the button that opened them.
    first_look: FocusHandle,
    opener: FocusHandle,
    layers_open: bool,
    scroll: ScrollHandle,
    pub(super) focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<LibraryEvent> for Library {}

impl Library {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search devices"));
        let typing = cx.subscribe(&search, |this, _, event, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                if let Some(first) = this.found(cx).into_iter().next() {
                    cx.emit(LibraryEvent::Add(first));
                }
            }
            _ => {}
        });
        let edits = cx.subscribe(&session, |_, _, event, cx| {
            if matches!(event, Event::Edited) {
                cx.notify();
            }
        });
        Self {
            session,
            search,
            sprites: Rc::default(),
            folded: CLOSED.into(),
            open: None,
            first_look: cx.focus_handle().tab_stop(true),
            opener: cx.focus_handle().tab_stop(true),
            layers_open: true,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _subscriptions: [typing, edits],
        }
    }

    fn matches(text: &str, words: &[&str]) -> bool {
        words.iter().all(|w| text.contains(w))
    }

    /// What the search finds: device types, then looks, then hardware by name.
    fn found(&self, cx: &App) -> Vec<Carried> {
        let typed = self.search.read(cx).value().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        let says = |k: &DeviceType| {
            let text = format!("{} {} {}", art(k).label(), k.as_str(), also(k)).to_lowercase();
            Self::matches(&text, &words)
        };
        let mut kinds: Vec<&DeviceType> =
            GROUPS.iter().flat_map(|(_, kinds)| kinds.iter()).filter(|k| says(k)).collect();
        kinds.sort_by_cached_key(|k| {
            (meant(k.as_str(), typed.trim()), fit(art(k).label(), also(k), typed.trim()))
        });
        // A type that is found stands for all its looks, unless it is the only one.
        let alone = kinds.len() == 1;
        // A look that is called just that is what is meant: a tablet, and not any phone.
        let (called, looks): (Vec<Kind>, Vec<Kind>) = device_looks()
            .filter(|(kind, _, _, text)| match kinds.contains(&&kind.device_type) {
                true => alone || kind.is_called(typed.trim()),
                false => Self::matches(text, &words),
            })
            .map(|(kind, ..)| kind)
            .partition(|kind| kind.is_called(typed.trim()));
        let called = if kinds.first().is_some_and(|k| fit(art(k).label(), "", typed.trim()) <= 1) {
            // A type is called that too, and comes in any of its looks.
            (Vec::new(), called)
        } else {
            (called, Vec::new())
        };
        let hardware = HARDWARE
            .iter()
            .filter(|h| Self::matches(&format!("{} {}", h.vendor, h.model).to_lowercase(), &words));
        let first = called.0.into_iter().map(|kind| Carried { kind, hardware: None });
        let looks = called.1.into_iter().chain(looks);
        let all = first
            .chain(kinds.into_iter().map(|k| Carried { kind: k.clone().into(), hardware: None }))
            .chain(looks.map(|kind| Carried { kind, hardware: None }))
            .chain(hardware.map(Carried::hardware));
        let mut all: Vec<Carried> = all.collect();
        // Everything stays in its order but what is meant.
        all.sort_by_key(|c| match c.hardware {
            Some(_) => usize::MAX,
            None => meant(&c.kind.key(), typed.trim()),
        });
        all
    }

    fn picture(&self, look: Look, side: f32, window: &mut Window, cx: &App) -> Div {
        let image = self.sprites.borrow_mut().get(look, side, window, cx);
        div().size(px(side)).flex_none().children(image.map(|i| img(i).size_full()))
    }

    /// Shows the looks of a type, or puts them away.
    pub fn open_looks(&mut self, kind: Option<DeviceType>, window: &mut Window, cx: &mut Context<Self>) {
        let open = kind.filter(|k| self.open.as_ref() != Some(k));
        audio::play(if open.is_some() { Sound::Open } else { Sound::Close }, cx);
        // The keyboard goes in with what opens, and comes back when it closes.
        let to = if open.is_some() { &self.first_look } else { &self.opener };
        window.focus(to, cx);
        self.open = open;
        cx.notify();
    }

    pub fn search_for(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        cx.notify();
    }

    /// A square for one thing to add: its model, over its name.
    #[allow(clippy::too_many_arguments)]
    fn square(
        &self,
        id: SharedString,
        kind: Kind,
        label: SharedString,
        (side, text): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let (hover, border, ring) = (theme.accent, theme.border, theme.ring);
        let spoken = kind.label();
        let picture = self.picture(kind.drawn(), side, window, cx);
        let carried = Carried { kind, hardware: None };
        let (added, sprites) = (carried.clone(), self.sprites.clone());
        div()
            .id(id.clone())
            .relative()
            .child(crate::tour::mark(format!("library-{id}")))
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("Add {spoken}"))
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .pt_1p5()
            .pb_1p5()
            .px_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_grab()
            .hover(move |el| el.bg(hover).border_color(border))
            .focus_visible(move |el| el.border_color(ring))
            .child(picture)
            .child(
                div()
                    .w_full()
                    .text_size(px(text))
                    .line_height(px(text + 2.))
                    .text_center()
                    .text_color(theme.foreground.opacity(0.85))
                    .child(label),
            )
            .on_drag(carried, move |carried, _, _, cx| {
                let (carried, sprites) = (carried.clone(), sprites.clone());
                cx.new(|_| Ghost(carried, sprites))
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(LibraryEvent::Add(added.clone()))))
    }

    /// A type of device, in the look it was last given, with a way to the others.
    fn tile(&self, kind: &DeviceType, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let name = art(kind).label();
        let shown = Kind::from(kind.clone()).as_last_time(cx);
        let square =
            self.square(kind.as_str().to_owned().into(), shown, name.into(), (38., 11.), window, cx).w_full();
        let tile = div().relative().child(square);
        let looks = kind.loose_looks().count();
        if looks < 2 {
            return tile;
        }
        let open = self.open.as_ref() == Some(kind);
        let theme = cx.theme();
        let (ring, hover, muted) = (theme.ring, theme.border, theme.muted_foreground);
        let (opened, id) = (kind.clone(), SharedString::from(format!("looks-{}", kind.as_str())));
        tile.child(
            div()
                .id(id.clone())
                .debug_selector(move || id.to_string())
                .tab_index(0)
                .when(open, |el| el.track_focus(&self.opener))
                .role(Role::Button)
                .aria_label(format!("{looks} looks of {name}"))
                .aria_expanded(open)
                .tooltip(move |window, cx| {
                    component::tooltip::Tooltip::new(format!("{looks} looks")).build(window, cx)
                })
                .absolute()
                .top(px(2.))
                .right(px(2.))
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .focus_visible(move |el| el.border_color(ring))
                .child(
                    icon(if open { Icon::ChevronUp } else { Icon::ChevronDown })
                        .size(px(11.))
                        .text_color(if open { muted } else { muted.opacity(0.7) }),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_looks(Some(opened.clone()), window, cx);
                })),
        )
    }

    /// The looks of one type, set into the palette under the row it is in.
    fn looks(&self, kind: &DeviceType, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let last = Kind::from(kind.clone()).as_last_time(cx).look.or(kind.looks().first().map(|l| l.key));
        let squares: Vec<AnyElement> = kind
            .loose_looks()
            .enumerate()
            .map(|(i, look)| {
                let this = Kind { device_type: kind.clone(), look: Some(look.key) };
                let chosen = this.look == last;
                let id = format!("{}-{}", kind.as_str(), look.key);
                let line = cx.theme().border;
                self.square(id.into(), this, look.label.into(), (36., 10.5), window, cx)
                    .when(i == 0, |el| el.track_focus(&self.first_look))
                    .when(chosen, |el| el.border_color(line))
                    .into_any_element()
            })
            .collect();
        let theme = cx.theme();
        div()
            .id("looks")
            .col_span_full()
            .role(Role::Group)
            .aria_label(format!("Looks of {}", art(kind).label()))
            .my_1()
            .p_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.open_looks(None, window, cx);
                }
            }))
            .child(grid().children(squares))
            .into_any_element()
    }

    /// Tiles in rows of three, with the looks of the open one under its row.
    fn tiles(&self, kinds: &[DeviceType], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut out = Vec::new();
        for row in kinds.chunks(COLUMNS) {
            out.extend(row.iter().map(|k| self.tile(k, window, cx).into_any_element()));
            if let Some(open) = row.iter().find(|k| self.open.as_ref() == Some(*k)) {
                // The row is filled up, so that the looks start on a new one.
                out.extend((row.len()..COLUMNS).map(|_| div().into_any_element()));
                out.push(self.looks(open, window, cx));
            }
        }
        grid().children(out)
    }

    /// A row for a model of hardware, found by searching.
    fn hardware_row(
        &self,
        hardware: &'static Hardware,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (hover, ring, muted) = (theme.accent, theme.ring, theme.muted_foreground);
        let carried = Carried::hardware(hardware);
        let drawn = carried.kind.drawn();
        let (added, sprites) = (carried.clone(), self.sprites.clone());
        div()
            .id(hardware.model)
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("Add {} {}", hardware.vendor, hardware.model))
            .flex()
            .items_center()
            .gap_2()
            .px_1()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_grab()
            .hover(move |el| el.bg(hover))
            .focus_visible(move |el| el.border_color(ring))
            .child(self.picture(drawn, 28., window, cx))
            .child(div().min_w_0().child(div().text_xs().truncate().child(hardware.model)).child(
                div().text_size(px(10.5)).truncate().text_color(muted).child(format!(
                    "{}, {}",
                    hardware.vendor,
                    hardware.summary()
                )),
            ))
            .on_drag(carried, move |carried, _, _, cx| {
                let (carried, sprites) = (carried.clone(), sprites.clone());
                cx.new(|_| Ghost(carried, sprites))
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(LibraryEvent::Add(added.clone()))))
    }

    fn layer_row(
        &self,
        layer: &Layer,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = layer.id.clone();
        let edit = |label: &'static str, change: fn(&mut Layer)| {
            let (id, session) = (id.clone(), self.session.clone());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                session.update(cx, |session, cx| {
                    session.edit(label, cx, |document| {
                        document.layers.update(id.as_str(), change);
                    })
                });
                audio::play(Sound::Toggle, cx);
            }
        };
        let (eye, eye_name) =
            if layer.visible { (Icon::Show, "Hide this layer") } else { (Icon::Hide, "Show this layer") };
        let (lock, lock_name) =
            if layer.locked { (Icon::Lock, "Unlock this layer") } else { (Icon::Unlock, "Lock this layer") };
        let quiet = cx.theme().muted_foreground;
        let on = |id: &Id, name: &str| ElementId::Name(format!("{name}-{id}").into());
        let session = self.session.clone();
        let only = self.session.read(cx).document().layers.len() == 1;
        let (up, down, gone, home) = (id.clone(), id.clone(), id.clone(), id.clone());
        div()
            .id(on(&id, "layer"))
            .flex()
            .items_center()
            .gap_0p5()
            .h(px(30.))
            .child(
                icon_button(on(&id, "eye"), eye, eye_name)
                    .xsmall()
                    .when(!layer.visible, |b| b.text_color(quiet))
                    .on_click(edit("Show or hide layer", |l| l.visible = !l.visible)),
            )
            .child(div().flex_1().min_w_0().child(fields::cell(
                &self.session,
                Field::LayerName,
                &layer.id,
                window,
                cx,
            )))
            .child(div().px_1().font_family(MONO).text_xs().text_color(quiet).child(count.to_string()))
            .child(
                icon_button(on(&id, "lock"), lock, lock_name)
                    .xsmall()
                    .when(!layer.locked, |b| b.text_color(quiet.opacity(0.6)))
                    .on_click(edit("Lock or unlock layer", |l| l.locked = !l.locked)),
            )
            .child(icon_button(on(&id, "more"), Icon::More, "More").xsmall().dropdown_menu(
                move |menu, _, _| {
                    let act = |id: &Id, run: fn(&mut Session, &Id, &mut Context<Session>) -> bool| {
                        let (id, session) = (id.clone(), session.clone());
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            session.update(cx, |s, cx| run(s, &id, cx));
                        }
                    };
                    menu.item(
                        PopupMenuItem::new("Move the selection here")
                            .on_click(act(&home, |s, id, cx| s.move_to_layer(id, cx))),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new("Move up").on_click(act(&up, |s, id, cx| s.move_layer(id, 1, cx))),
                    )
                    .item(
                        PopupMenuItem::new("Move down")
                            .on_click(act(&down, |s, id, cx| s.move_layer(id, -1, cx))),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new("Remove, and keep what is on it")
                            .disabled(only)
                            .on_click(act(&gone, |s, id, cx| s.remove_layer(id, cx))),
                    )
                },
            ))
    }
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let finish = if cx.theme().is_dark() { Finish::Dark } else { Finish::Light };
        self.sprites.borrow_mut().begin(finish, window, cx);
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let searching = !self.search.read(cx).value().trim().is_empty();

        let mut palette = div().flex().flex_col().gap_1().px_2().pb_3();
        if searching {
            let found = self.found(cx);
            let nothing = found.is_empty();
            let hardware: Vec<&'static Hardware> = found.iter().filter_map(|c| c.hardware).collect();
            let (types, looks): (Vec<Kind>, Vec<Kind>) = found
                .into_iter()
                .filter(|c| c.hardware.is_none())
                .map(|c| c.kind)
                .partition(|k| k.look.is_none());
            if !types.is_empty() {
                let types: Vec<DeviceType> = types.into_iter().map(|k| k.device_type).collect();
                palette = palette.child(self.tiles(&types, window, cx));
            }
            if !looks.is_empty() {
                let title = match looks.len() {
                    all if all > MOST_LOOKS => format!("Looks · {MOST_LOOKS} of {all}"),
                    _ => "Looks".to_owned(),
                };
                palette = palette.child(div().px_1().pt_2().child(eyebrow(title, cx)));
                let squares: Vec<AnyElement> = looks
                    .into_iter()
                    .take(MOST_LOOKS)
                    .map(|kind| {
                        let id =
                            format!("found-{}-{}", kind.device_type.as_str(), kind.look.unwrap_or_default());
                        let label = kind.label();
                        self.square(id.into(), kind, label.into(), (38., 10.5), window, cx).into_any_element()
                    })
                    .collect();
                palette = palette.child(grid().children(squares));
            }
            if !hardware.is_empty() {
                palette = palette.child(div().px_1().pt_2().child(eyebrow("Hardware", cx)));
                for h in hardware {
                    palette = palette.child(self.hardware_row(h, window, cx));
                }
            }
            if nothing {
                palette = palette.child(
                    div()
                        .px_2()
                        .py_6()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .text_center()
                        .child(icon(Icon::Search).large().text_color(muted))
                        .child(div().pt_1().text_sm().child("No device is called that"))
                        .child(div().text_xs().text_color(muted).child(
                            "Try a type, such as switch, a look, such as dome, or a model, such as R650.",
                        )),
                );
            }
        } else {
            for (group, kinds) in GROUPS {
                let folded = self.folded.contains(&group);
                let tiles = (!folded).then(|| self.tiles(kinds, window, cx));
                palette = palette
                    .child(
                        div()
                            .id(group)
                            .tab_index(0)
                            .role(Role::Button)
                            .aria_label(group)
                            .aria_expanded(!folded)
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_1()
                            .pt_2()
                            .pb_0p5()
                            .cursor_pointer()
                            .rounded(cx.theme().radius)
                            .focus_visible(|el| el.border_1().border_color(cx.theme().ring))
                            .child(eyebrow(group, cx))
                            .child(
                                div()
                                    .ml_auto()
                                    .pr_1()
                                    .text_size(px(10.5))
                                    .text_color(muted)
                                    .when(folded, |el| el.child(kinds.len().to_string())),
                            )
                            .child(
                                icon(if folded { Icon::ChevronRight } else { Icon::ChevronDown })
                                    .xsmall()
                                    .text_color(muted),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match this.folded.iter().position(|g| *g == group) {
                                    Some(i) => drop(this.folded.remove(i)),
                                    None => this.folded.push(group),
                                }
                                cx.notify();
                            })),
                    )
                    .children(tiles);
            }
        }

        let document = self.session.read(cx).document().clone();
        let mut layers: Vec<Layer> = document.layers.iter().cloned().collect();
        // The layer on top of the drawing is at the top of the list.
        layers.sort_by(|a, b| b.order.total_cmp(&a.order));
        let rows: Vec<_> = if self.layers_open {
            let count = |id: &Id| document.devices.iter().filter(|d| d.layer_id == *id).count();
            layers.iter().map(|l| self.layer_row(l, count(&l.id), window, cx)).collect()
        } else {
            Vec::new()
        };

        div()
            .id("library")
            .track_focus(&self.focus)
            .tab_group()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .child(
                div().debug_selector(|| "library-search".into()).p_2().child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .aria_label("Search devices")
                        .prefix(icon(Icon::Search).small().text_color(muted)),
                ),
            )
            .child(
                div()
                    .id("palette")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(palette),
            )
            .child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(border)
                    .px_2()
                    .py_1p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pl_1()
                            .child(
                                div()
                                    .id("layers")
                                    .tab_index(0)
                                    .role(Role::Button)
                                    .aria_label("Layers")
                                    .aria_expanded(self.layers_open)
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .child(
                                        icon(if self.layers_open {
                                            Icon::ChevronDown
                                        } else {
                                            Icon::ChevronRight
                                        })
                                        .xsmall()
                                        .text_color(muted),
                                    )
                                    .child(eyebrow("Layers", cx))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.layers_open = !this.layers_open;
                                        cx.notify();
                                    })),
                            )
                            .child(icon_button("add-layer", Icon::Plus, "Add a layer").xsmall().on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.layers_open = true;
                                    this.session.update(cx, |session, cx| session.add_layer(cx));
                                }),
                            )),
                    )
                    .child(div().id("layer-rows").max_h(px(168.)).overflow_y_scroll().children(rows)),
            )
    }
}

/// Tiles to a row.
const COLUMNS: usize = 3;
/// Looks shown for one search. Another word finds the rest.
const MOST_LOOKS: usize = 30;

fn grid() -> Div {
    div().grid().grid_cols(COLUMNS as u16).gap_0p5()
}

#[cfg(test)]
mod tests {
    use nexmap_art::Look;
    use nexmap_model::DeviceType;

    use super::{GROUPS, Kind, also, art, choices, fit};

    #[test]
    fn every_device_type_is_in_the_palette_once() {
        let mut listed: Vec<&str> = GROUPS.iter().flat_map(|(_, k)| k.iter()).map(|k| k.as_str()).collect();
        let mut all: Vec<&str> = DeviceType::ALL.iter().map(|k| k.as_str()).collect();
        listed.sort_unstable();
        all.sort_unstable();
        assert_eq!(listed, all);
        assert_eq!(choices().iter().filter(|c| !c.deep).count(), all.len());
    }

    #[test]
    fn every_look_has_a_name_and_a_drawing_of_its_own() {
        for kind in DeviceType::ALL {
            let drawn: Vec<&str> = Look::of(art(kind)).map(Look::slug).collect();
            let known: Vec<&str> = kind.looks().iter().map(|l| l.key).collect();
            if known.is_empty() {
                assert_eq!(drawn.len(), 1, "{kind}");
            } else {
                assert_eq!(drawn, known, "{kind}: what is drawn and what is offered differ");
            }
        }
    }

    #[test]
    fn a_choice_reads_back_as_the_look_it_stands_for() {
        for choice in choices() {
            let kind = Kind::from_key(&choice.key);
            assert_eq!(kind.look.is_some(), choice.deep, "{}", choice.key);
            assert_eq!(kind.label(), choice.title.as_ref());
        }
        assert_eq!(Kind::from_key("camera/holographic"), DeviceType::Camera.into());
    }

    #[test]
    fn the_last_word_of_a_name_says_what_it_is() {
        let best = |typed: &str| {
            let rank = |k: &DeviceType| fit(art(k).label(), also(k), typed);
            GROUPS.iter().flat_map(|(_, kinds)| kinds.iter()).min_by_key(|k| rank(k)).cloned()
        };
        assert_eq!(best("ap"), Some(DeviceType::AccessPoint));
        assert_eq!(best("api"), Some(DeviceType::ApiGateway));
        assert_eq!(best("phone"), Some(DeviceType::IpPhone));
        assert_eq!(best("switch"), Some(DeviceType::Switch));
        assert_eq!(best("ntp"), Some(DeviceType::TimeServer));
    }

    /// Files keep it as a UPS, but nobody looks for one of those.
    #[test]
    fn a_power_strip_is_found_by_its_name() {
        let all = choices();
        for (typed, key) in [("strip", "ups/strip"), ("pdu", "ups/strip"), ("transfer", "ups/transfer")] {
            let found = super::super::picker::found(&all, typed);
            assert_eq!(all[found[0]].key.as_ref(), key, "{typed}");
        }
        assert_eq!(Kind::from_key("ups/strip").label(), "Power strip");
        assert_eq!(Kind::from_key("ups/rack").label(), "UPS, rack, 2U");
    }

    #[test]
    fn what_a_word_mostly_means_comes_first() {
        let all = choices();
        let found = |typed: &str| -> Vec<&str> {
            super::super::picker::found(&all, typed).into_iter().map(|i| all[i].key.as_ref()).collect()
        };
        for typed in ["cabinet", "cabin", "enclosure", "comms cabinet", "rack"] {
            assert_eq!(found(typed).first(), Some(&"rack"), "{typed}");
        }
        assert!(found("cabinet").contains(&"isp/cabinet"), "nothing is left out");
        assert_eq!(found("card reader")[..2], ["pos/card", "door-controller/reader"]);
        assert_eq!(found("card terminal")[0], "pos/card");
        assert_eq!(found("till")[0], "pos/till");
    }

    #[test]
    fn looks_are_named_after_their_type() {
        let name =
            |kind: DeviceType, look: &'static str| Kind { device_type: kind, look: Some(look) }.label();
        assert_eq!(name(DeviceType::Camera, "dome"), "Camera, dome");
        assert_eq!(name(DeviceType::Server, "gpu"), "Server, GPU, 4U");
        assert_eq!(name(DeviceType::Router, "wifi"), "Router, Wi-Fi router");
        assert_eq!(name(DeviceType::Switch, "rack-48"), "Switch, 48-port");
    }
}
