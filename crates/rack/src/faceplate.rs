//! What gear looks like, as flat rectangles in millimetres.
//!
//! Each part names a material instead of a colour, so the interface can light it
//! to suit the theme. Space is cut up from the outside in and every part is
//! drawn inside its own piece, so nothing can land on a port.

use nexmap_engine::fit::{Connector, Flow, Mode, PowerSize, Serial, bare_connector, connector};
use nexmap_model::{Device, DeviceType, Id, Interface, PartKind, Point, Rect};

use crate::{
    gear::{Side, has_word, is_cable_manager, is_power_shelf, passes_through},
    layout::{UNIT_MM, face_size},
    parts::{self, Placed, arrange},
    placement::{Fixing, Slot, belongs_in_a_rack},
    trace::wired_through,
};

/// Ports beyond this many are not drawn. No real unit comes close.
pub const MAX_PORTS: usize = 1024;

/// How much to draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Detail {
    #[default]
    Full,
    /// A plate and a few blocks, for a row seen from afar. No ports or lights.
    Low,
}

impl Detail {
    /// Picks the detail for a zoom, given what is showing now. The two limits
    /// differ, so resting near one does not make the drawing flicker.
    pub fn for_zoom(self, pixels_per_unit: f64) -> Self {
        match self {
            Self::Full if pixels_per_unit < 9. => Self::Low,
            Self::Low if pixels_per_unit >= 12. => Self::Full,
            same => same,
        }
    }
}

/// What a part is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Material {
    /// The painted front of most gear.
    Plate,
    /// The bare steel of patch panels and shelves.
    Steel,
    /// The back of a chassis.
    BackPlate,
    /// The mounting flange at each end.
    Ear,
    Screw,
    /// A hole or a deep shadow.
    Recess,
    /// Slots or mesh that air goes through.
    Vent,
    Fan,
    FanHub,
    DriveBay,
    /// The catch on a drive, blade or tape magazine.
    Latch,
    /// A removable part such as a blade, battery or power supply.
    Module,
    Handle,
    Screen,
    /// What a screen shows.
    ScreenInk,
    Button,
    /// A stripe that tells one kind of gear from another.
    Accent,
    Bristle,
    /// The rings and fingers of a cable manager.
    Plastic,
    /// The body around a copper jack.
    Jack,
    /// The metal cage of a pluggable port.
    Cage,
    /// The coloured adapter of a fibre port.
    Coupler,
    Outlet,
    /// The contacts in a jack or outlet.
    Contact,
    /// Stands for a whole block of ports in low detail.
    PortBlock,
}

/// One rectangle. Parts are listed from back to front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub rect: Rect,
    pub material: Material,
    /// Corner radius. Half the size makes a circle.
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Socket {
    /// An RJ45 jack.
    Copper,
    /// A pluggable port up to 25G.
    Cage,
    /// A pluggable port of 40G and up.
    WideCage,
    /// A jack in a patch panel.
    Keystone,
    /// A fibre coupler in a panel.
    Fibre,
    /// A threaded or locking coax socket.
    Coax,
    /// A 10 A outlet.
    C13,
    /// A 16 A outlet.
    C19,
    /// A 10 A inlet, with its three blades.
    C14,
    /// A 16 A inlet.
    C20,
    /// Two screws for direct current.
    Terminals,
    /// Nine pins between two screws.
    Serial,
    Usb,
    /// A wide, flat port that only stacks.
    Stack,
}

impl Socket {
    /// Real width and height, and the gap to the next one.
    fn size(self) -> (f64, f64, f64) {
        match self {
            Self::Copper => (13.2, 11.6, 1.2),
            Self::Cage => (14.2, 10., 1.2),
            Self::WideCage => (19., 10.2, 1.6),
            Self::Keystone => (14.6, 14.6, 1.8),
            Self::Fibre => (13.4, 10., 2.4),
            Self::Coax => (14.5, 14.5, 5.),
            Self::C13 => (27., 20., 3.),
            Self::C19 => (27., 23., 3.),
            Self::C14 => (27., 19.8, 3.),
            Self::C20 => (30., 23., 3.),
            Self::Terminals => (24., 13., 3.),
            Self::Serial => (30.8, 12.5, 3.),
            Self::Usb => (13.1, 5.8, 3.),
            Self::Stack => (27., 9., 4.),
        }
    }

    /// How to draw what [`connector`] says a port takes. Something has to be drawn, so what
    /// it cannot tell looks like the usual port of such a device.
    pub fn of(device: &Device, port: &Interface) -> Self {
        let is_panel = device.device_type == DeviceType::PatchPanel;
        match bare_connector(device, port) {
            Connector::Power(power) if power.flow == Some(Flow::Inlet) => match power.size {
                Some(PowerSize::C19) => Self::C20,
                Some(PowerSize::Dc) => Self::Terminals,
                _ => Self::C14,
            },
            Connector::Power(power) if power.size == Some(PowerSize::C19) => Self::C19,
            Connector::Power(_) => Self::C13,
            Connector::Coax(_) => Self::Coax,
            Connector::Fibre(_) | Connector::Cage(_) | Connector::WideCage(_) if is_panel => Self::Fibre,
            _ if is_panel => Self::Keystone,
            Connector::WideCage(_) => Self::WideCage,
            // A port that names its connector has it. PON ports and the like take a module.
            Connector::Fibre(fibre) if fibre.plug.is_some() => Self::Fibre,
            Connector::Cage(_) | Connector::Fibre(_) | Connector::Network { fast: true } => Self::Cage,
            Connector::Console(Some(Serial::Db9)) => Self::Serial,
            Connector::Console(Some(Serial::Usb)) | Connector::Usb => Self::Usb,
            Connector::Stack(_) => Self::Stack,
            _ => Self::Copper,
        }
    }

    pub(crate) fn is_pluggable(self) -> bool {
        matches!(self, Self::Cage | Self::WideCage)
    }
}

/// A port on a face. This is both where it is drawn and where it can be pressed.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub id: Id,
    pub rect: Rect,
    pub socket: Socket,
    /// What a module in it shows.
    pub module: Option<InPort>,
    /// The latch of its plug is on the upper side, where nothing is in the way, and not on
    /// the lower. The contacts are on the other.
    pub latch_up: bool,
}

/// The face of a module in a cage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InPort {
    /// A copper jack.
    Copper,
    /// Two holes for a duplex plug. Single-mode ones have a blue latch, and others a black.
    Light(Mode),
    /// Anything else, such as an adapter.
    Other,
}

impl InPort {
    fn of(device: &Device, port: &Interface, socket: Socket) -> Option<Self> {
        port.module.as_ref().filter(|m| !m.trim().is_empty() && socket.is_pluggable())?;
        Some(match connector(device, port) {
            Connector::Rj45 => Self::Copper,
            Connector::Fibre(fibre) => Self::Light(fibre.mode.unwrap_or(Mode::Multi)),
            _ => Self::Other,
        })
    }
}

impl Port {
    pub fn centre(&self) -> Point {
        self.rect.center()
    }

    /// The rectangles that draw it, from back to front.
    pub fn parts(&self) -> [Part; 3] {
        let r = self.rect;
        let inner = |x: f64, y: f64, w: f64, h: f64, material| Part {
            rect: Rect {
                x: r.x + r.width * x,
                y: r.y + r.height * y,
                width: r.width * w,
                height: r.height * h,
            },
            material,
            radius: 0.,
        };
        let body = |material, radius: f64| Part { rect: r, material, radius: radius.min(r.height / 4.) };
        // Something that stands on its head when the latch is on the upper side.
        let turned = |x: f64, y: f64, w: f64, h: f64, material| {
            inner(x, if self.latch_up { 1. - y - h } else { y }, w, h, material)
        };
        match self.module {
            Some(InPort::Copper) => {
                return [
                    body(Material::Cage, 0.5),
                    turned(0.14, 0.12, 0.72, 0.8, Material::Recess),
                    turned(0.26, 0.12, 0.48, 0.16, Material::Contact),
                ];
            }
            Some(InPort::Light(mode)) => {
                let latch = if mode == Mode::Single { Material::Accent } else { Material::Cage };
                return [
                    body(latch, 0.5),
                    inner(0.12, 0.28, 0.32, 0.5, Material::Recess),
                    inner(0.56, 0.28, 0.32, 0.5, Material::Recess),
                ];
            }
            Some(InPort::Other) => {
                return [
                    body(Material::Cage, 0.5),
                    inner(0.2, 0.2, 0.6, 0.6, Material::Module),
                    inner(0.28, 0.32, 0.44, 0.36, Material::Recess),
                ];
            }
            None => {}
        }
        match self.socket {
            Socket::Copper | Socket::Keystone => [
                body(Material::Jack, 1.),
                turned(0.12, 0.2, 0.76, 0.68, Material::Recess),
                turned(0.24, 0.2, 0.52, 0.14, Material::Contact),
            ],
            Socket::Cage | Socket::WideCage => [
                body(Material::Cage, 0.5),
                inner(0.07, 0.16, 0.86, 0.68, Material::Recess),
                turned(0.18, 0.24, 0.64, 0.1, Material::Contact),
            ],
            Socket::Fibre => [
                body(Material::Coupler, 0.8),
                inner(0.12, 0.24, 0.32, 0.52, Material::Recess),
                inner(0.56, 0.24, 0.32, 0.52, Material::Recess),
            ],
            Socket::Coax => {
                let round = |part: Part| Part { radius: part.rect.width.min(part.rect.height) / 2., ..part };
                [
                    round(body(Material::Cage, 0.)),
                    round(inner(0.2, 0.2, 0.6, 0.6, Material::Recess)),
                    round(inner(0.4, 0.4, 0.2, 0.2, Material::Contact)),
                ]
            }
            Socket::C13 | Socket::C19 => [
                body(Material::Outlet, 2.),
                inner(0.12, 0.14, 0.76, 0.72, Material::Recess),
                inner(0.28, 0.42, 0.44, 0.16, Material::Contact),
            ],
            // The well of an inlet, with the earth blade over the other two.
            Socket::C14 | Socket::C20 => [
                body(Material::Recess, 2.),
                inner(0.46, 0.2, 0.08, 0.26, Material::Contact),
                inner(0.27, 0.56, 0.46, 0.2, Material::Contact),
            ],
            Socket::Terminals => {
                let screw = |x: f64| {
                    let part = inner(x, 0.22, 0.3, 0.56, Material::Screw);
                    Part { radius: part.rect.width.min(part.rect.height) / 2., ..part }
                };
                [body(Material::Recess, 1.), screw(0.14), screw(0.56)]
            }
            Socket::Serial => [
                body(Material::Cage, 3.),
                Part { radius: r.height / 5., ..inner(0.2, 0.18, 0.6, 0.64, Material::Recess) },
                inner(0.28, 0.42, 0.44, 0.16, Material::Contact),
            ],
            Socket::Usb => [
                body(Material::Cage, 0.4),
                inner(0.07, 0.16, 0.86, 0.68, Material::Recess),
                inner(0.18, 0.5, 0.64, 0.24, Material::Contact),
            ],
            Socket::Stack => [
                body(Material::Cage, 0.8),
                inner(0.06, 0.2, 0.88, 0.6, Material::Recess),
                inner(0.14, 0.44, 0.72, 0.12, Material::Contact),
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Light {
    Power,
    Status,
    /// Lit when this port has a cable.
    Link(Id),
    Drive,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Led {
    pub rect: Rect,
    pub light: Light,
}

/// One side of a unit. The origin is its top left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Faceplate {
    pub width: f64,
    pub height: f64,
    pub parts: Vec<Part>,
    pub ports: Vec<Port>,
    pub leds: Vec<Led>,
    /// Where the unit's name goes. Strips have no room for one.
    pub label: Option<Rect>,
    /// What each part is called, over its ports.
    pub tags: Vec<Tag>,
}

/// The name of a part, small, where it is printed on the metal.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub part: Id,
    pub rect: Rect,
    pub text: String,
    /// Printed on something dark, so written light.
    pub dark: bool,
}

impl Faceplate {
    /// Turns the ports that have another right under them and none right above: in two rows
    /// the latches are on the outer sides, where a finger can reach them.
    fn latched(mut self) -> Self {
        let next_to = |r: &Rect, above: bool| {
            self.ports.iter().any(|p| {
                let gap = if above { r.y - p.rect.y - p.rect.height } else { p.rect.y - r.y - r.height };
                (p.rect.x - r.x).abs() < 2. && gap > -1. && gap < 5.
            })
        };
        let up: Vec<bool> =
            self.ports.iter().map(|p| next_to(&p.rect, false) && !next_to(&p.rect, true)).collect();
        self.ports.iter_mut().zip(up).for_each(|(port, up)| port.latch_up = up);
        self
    }

    /// The port under a point.
    pub fn port_at(&self, point: Point) -> Option<&Port> {
        self.ports.iter().find(|p| p.rect.contains(point))
    }
}

/// The kinds of front there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Switch,
    Firewall,
    /// A router, load balancer or wireless controller.
    Appliance,
    Console,
    Server,
    Gpu,
    Blade,
    Storage,
    Nas,
    Tape,
    Desktop,
    Drawer,
    Ups,
    PowerShelf,
    Strip,
    Patch,
    CableManager,
    VerticalManager,
    Brush,
    Shelf,
    Blank,
    /// Cards that slide into one frame.
    Chassis,
    /// An appliance with a screen to read it by.
    Instrument,
    Recorder,
    Flash,
    /// Drawers of drives reached from above.
    TopLoading,
    /// Four servers in one box.
    MultiNode,
    Battery,
    Breakers,
    /// A power strip that lies across the rack.
    FlatStrip,
    Transfer,
    /// Plug-in fibre modules.
    Cassettes,
    Angled,
    Vented,
    FanTray,
    Locker,
    Duct,
    Lacing,
    Slack,
    Earth,
    RackScreen,
}

impl Style {
    /// The front a look asks for, where it asks for one.
    fn of_look(device: &Device, span: i32) -> Option<Self> {
        use DeviceType::*;
        Some(match (&device.device_type, device.look.as_deref()?) {
            (Switch | Router | Firewall | Olt | Dslam | OpticalMux | MediaConverter, "chassis") => {
                if span >= 3 { Self::Chassis } else { return None }
            }
            (Storage, "flash") => Self::Flash,
            (Storage, "top-loading") => Self::TopLoading,
            (Storage, "tape") => Self::Tape,
            (Server, "blade") => Self::Blade,
            (Server, "gpu") => Self::Gpu,
            (Server, "multi-node") => Self::MultiNode,
            (KvmSwitch, "drawer") => Self::Drawer,
            (EndUser, "rack-screen") => Self::RackScreen,
            (Ups, "strip") => Self::FlatStrip,
            (Ups, "transfer") => Self::Transfer,
            (Ups, "battery") => Self::Battery,
            (Ups, "breakers") => Self::Breakers,
            (Ups, "rectifier") => Self::PowerShelf,
            (PatchPanel, "cassette") | (OpticalMux, "passive") => Self::Cassettes,
            (PatchPanel, "angled") => Self::Angled,
            (Generic, "vented") => Self::Vented,
            (Generic, "brush") => Self::Brush,
            (Generic, "shelf") => Self::Shelf,
            (Generic, "drawer") => Self::Locker,
            (Generic, "fans") => Self::FanTray,
            (Generic, "rings") => Self::CableManager,
            (Generic, "duct") => Self::Duct,
            (Generic, "lacing") => Self::Lacing,
            (Generic, "slack") => Self::Slack,
            (Generic, "earth") => Self::Earth,
            (Generic, "blank") => Self::Blank,
            _ => return None,
        })
    }

    /// Parts with nothing in them to run, which leave their middle to any ports.
    fn is_passive(self) -> bool {
        matches!(
            self,
            Self::CableManager
                | Self::Brush
                | Self::Shelf
                | Self::Vented
                | Self::Locker
                | Self::Duct
                | Self::Lacing
                | Self::Slack
                | Self::Earth
        )
    }

    pub fn of(device: &Device) -> Self {
        use DeviceType::*;
        let slot = Slot::of(device);
        let manager = is_cable_manager(device);
        if slot.fixing == Fixing::Rail {
            return if manager { Self::VerticalManager } else { Self::Strip };
        }
        if let Some(style) = Self::of_look(device, slot.span) {
            return style;
        }
        if manager {
            return Self::CableManager;
        }
        let texts = [Some(device.name.as_str()), device.vendor.as_deref(), device.model.as_deref()];
        let says = |word: &str| texts.iter().flatten().any(|t| has_word(t, word));
        let ports = &device.interfaces;
        match device.device_type {
            Switch => {
                let serial =
                    !ports.is_empty() && ports.iter().all(|p| p.name.to_ascii_lowercase().starts_with("tty"));
                if serial || says("console") { Self::Console } else { Self::Switch }
            }
            Firewall => Self::Firewall,
            Router | LoadBalancer | AccessPoint | WirelessController | Modem | SdwanEdge | CellularRouter => {
                Self::Appliance
            }
            Olt | Dslam | OpticalMux if slot.span >= 3 => Self::Chassis,
            Olt | Dslam | OpticalMux | MediaConverter | PoeInjector | NetworkTap | KvmSwitch => Self::Switch,
            TimeServer | PhoneSystem | MediaPlayer | IntrusionDetection | AccessControl | WebFirewall => {
                Self::Instrument
            }
            VideoRecorder => Self::Recorder,
            Server | Vm | Container if slot.span >= 4 && (says("blade") || says("chassis")) => Self::Blade,
            Server | Vm | Container if slot.span >= 5 && ports.is_empty() => Self::Blade,
            Server | Vm | Container if slot.span >= 2 && says("gpu") => Self::Gpu,
            Server | Vm | Container => Self::Server,
            Storage | Nas if says("tape") || says("lto") || says("autoloader") => Self::Tape,
            Storage | Nas if slot.span == 1 => Self::Nas,
            Storage | Nas => Self::Storage,
            Ups if is_power_shelf(device) => Self::PowerShelf,
            Ups => Self::Ups,
            PatchPanel => Self::Patch,
            _ if says("kvm") || says("drawer") => Self::Drawer,
            EndUser | Laptop => Self::Desktop,
            _ if says("brush") => Self::Brush,
            _ if says("shelf") => Self::Shelf,
            _ => Self::Blank,
        }
    }
}

/// A free piece of a face. Cutting one off shrinks it, so pieces never overlap.
#[derive(Clone, Copy)]
struct Area(Rect);

impl Area {
    fn left(&mut self, width: f64, gap: f64) -> Rect {
        let width = width.clamp(0., self.0.width);
        let piece = Rect { width, ..self.0 };
        let used = (width + gap).min(self.0.width);
        self.0.x += used;
        self.0.width -= used;
        piece
    }

    fn right(&mut self, width: f64, gap: f64) -> Rect {
        let width = width.clamp(0., self.0.width);
        let piece = Rect { x: self.0.x + self.0.width - width, width, ..self.0 };
        self.0.width -= (width + gap).min(self.0.width);
        piece
    }

    fn top(&mut self, height: f64, gap: f64) -> Rect {
        let height = height.clamp(0., self.0.height);
        let piece = Rect { height, ..self.0 };
        let used = (height + gap).min(self.0.height);
        self.0.y += used;
        self.0.height -= used;
        piece
    }

    fn bottom(&mut self, height: f64, gap: f64) -> Rect {
        let height = height.clamp(0., self.0.height);
        let piece = Rect { y: self.0.y + self.0.height - height, height, ..self.0 };
        self.0.height -= (height + gap).min(self.0.height);
        piece
    }
}

fn inset(r: Rect, by: f64) -> Rect {
    let (x, y) = (by.min(r.width / 2.), by.min(r.height / 2.));
    Rect { x: r.x + x, y: r.y + y, width: r.width - 2. * x, height: r.height - 2. * y }
}

/// How a block of ports is set out.
#[derive(Clone, Copy)]
struct Grid {
    rows: usize,
    /// A wider gap follows every this many columns. 0 for none.
    bank: usize,
    /// Numbered along each row, as on a patch panel, rather than down each
    /// column, as on a switch.
    along: bool,
}

const BANK_GAP: f64 = 5.;

impl Grid {
    fn columns(&self, count: usize) -> usize {
        count.div_ceil(self.rows.max(1)).max(1)
    }

    fn natural(&self, count: usize, socket: Socket) -> (f64, f64) {
        let (width, height, gap) = socket.size();
        let columns = self.columns(count);
        let banks = (columns - 1).checked_div(self.bank).unwrap_or(0);
        let rows = self.rows.max(1) as f64;
        let columns = columns as f64;
        (columns * (width + gap) - gap + banks as f64 * BANK_GAP, rows * (height + gap) - gap)
    }

    /// Uses more rows when the ports do not fit in the ones asked for.
    fn fitted(mut self, count: usize, socket: Socket, area: Rect) -> Self {
        let scale = |grid: Self| {
            let (width, height) = grid.natural(count, socket);
            (area.width / width).min(area.height / height).min(1.)
        };
        let (_, height, gap) = socket.size();
        let most = ((area.height + gap) / (height + gap) * 1.5).clamp(1., 64.) as usize;
        for rows in self.rows + 1..=most.min(count) {
            let more = Self { rows, ..self };
            if scale(self) < 0.8 && scale(more) > scale(self) {
                self = more;
            }
        }
        self
    }

    /// A cell for each port, centred in `area` and never outside it.
    fn cells(&self, count: usize, socket: Socket, area: Rect) -> Vec<Rect> {
        if count == 0 || area.width <= 0. || area.height <= 0. {
            return Vec::new();
        }
        let (width, height, gap) = socket.size();
        let (all_width, all_height) = self.natural(count, socket);
        let scale = (area.width / all_width).min(area.height / all_height).min(1.);
        let x0 = area.x + (area.width - all_width * scale) / 2.;
        let y0 = area.y + (area.height - all_height * scale) / 2.;
        let columns = self.columns(count);
        (0..count)
            .map(|i| {
                let (column, row) =
                    if self.along { (i % columns, i / columns) } else { (i / self.rows, i % self.rows) };
                let banks = column.checked_div(self.bank).unwrap_or(0);
                Rect {
                    x: x0 + (column as f64 * (width + gap) + banks as f64 * BANK_GAP) * scale,
                    y: y0 + row as f64 * (height + gap) * scale,
                    width: width * scale,
                    height: height * scale,
                }
            })
            .collect()
    }
}

struct Painter<'a> {
    full: bool,
    /// Draws the supplies that a back usually has, when the device does not say.
    guess: bool,
    face: Faceplate,
    device: &'a Device,
    ports: Vec<(&'a Interface, Socket)>,
}

impl<'a> Painter<'a> {
    fn part(&mut self, rect: Rect, material: Material) {
        self.round(rect, material, 0.);
    }

    fn round(&mut self, rect: Rect, material: Material, radius: f64) {
        if rect.width > 0.2 && rect.height > 0.2 {
            self.face.parts.push(Part { rect, material, radius });
        }
    }

    fn led(&mut self, x: f64, y: f64, light: Light) {
        if self.full {
            self.face.leds.push(Led { rect: Rect { x, y, width: 2., height: 2. }, light });
        }
    }

    fn label(&mut self, rect: Rect) {
        if rect.width >= 20. && rect.height >= 5. {
            self.face.label = Some(rect);
        }
    }

    /// Room for the name at the left, with the status lights under it.
    /// Returns the strip the lights are on, clear to their right.
    fn marking(&mut self, area: &mut Area, width: f64) -> Rect {
        let mut piece = Area(area.left(width.min(area.0.width * 0.2), 5.));
        let lights = piece.bottom(5., 1.);
        self.label(Area(piece.0).top(12., 0.));
        self.led(lights.x, lights.y + 1.5, Light::Power);
        self.led(lights.x + 4., lights.y + 1.5, Light::Status);
        Rect { x: lights.x + 9., width: (lights.width - 9.).max(0.), ..lights }
    }

    /// What people service a unit by: a USB port, a mode button and a pinhole to
    /// reset it, in a row beside the lights.
    fn service(&mut self, strip: Rect) {
        if !self.full || strip.width < 26. {
            return;
        }
        let mut row = Area(strip);
        let hole = row.right(2., 4.);
        self.round(Rect { y: hole.y + 1.5, height: 2., ..hole }, Material::Recess, 1.);
        let button = row.right(4., 4.);
        self.round(Rect { y: button.y + 0.5, height: 4., ..button }, Material::Button, 2.);
        let usb = row.right(10., 0.);
        self.round(usb, Material::Cage, 0.5);
        self.part(inset(usb, 0.9), Material::Recess);
        self.part(Rect { x: usb.x + 2., y: usb.y + 2., width: 6., height: 1. }, Material::Contact);
    }

    /// Trays that slide out, each with a handle at either end and mesh between.
    fn trays(&mut self, area: Rect, columns: usize, rows: usize) {
        self.cells(area, columns, rows, Material::Module, |p, cell| {
            let mut cell = Area(inset(cell, 2.5));
            for handle in [cell.left(4., 3.), cell.right(4., 3.)] {
                let short = Rect { y: handle.y + handle.height * 0.2, height: handle.height * 0.6, ..handle };
                p.round(short, Material::Handle, 1.5);
            }
            p.vent(cell.0);
        });
    }

    fn vent(&mut self, area: Rect) {
        if area.width < 4. || area.height < 4. {
            return;
        }
        if !self.full {
            return self.part(area, Material::Vent);
        }
        let columns = (area.width / 5.).clamp(1., 60.) as usize;
        let pitch = area.width / columns as f64;
        for i in 0..columns {
            let slot = Rect { x: area.x + (i as f64 + 0.25) * pitch, width: pitch * 0.5, ..area };
            self.round(slot, Material::Vent, pitch * 0.25);
        }
    }

    /// Equal cells with something in each: drives, blades, magazines.
    fn cells(
        &mut self,
        area: Rect,
        columns: usize,
        rows: usize,
        material: Material,
        mut fill: impl FnMut(&mut Self, Rect),
    ) {
        if !self.full || columns == 0 || rows == 0 {
            return self.part(area, material);
        }
        let (width, height) = (area.width / columns as f64, area.height / rows as f64);
        for i in 0..columns * rows {
            let cell = Rect {
                x: area.x + (i % columns) as f64 * width,
                y: area.y + (i / columns) as f64 * height,
                width,
                height,
            };
            let cell = inset(cell, 0.6);
            self.round(cell, material, 0.8);
            fill(self, cell);
        }
    }

    /// Drives lying down, each with a catch and a light at its right.
    fn drives(&mut self, area: Rect, columns: usize, rows: usize) {
        self.cells(area, columns, rows, Material::DriveBay, |p, cell| {
            let mut cell = Area(inset(cell, 1.2));
            let end = cell.right(4., 1.);
            p.part(end, Material::Latch);
            p.led(cell.0.x, cell.0.y + cell.0.height / 2. - 1., Light::Drive);
            let grille = Rect { x: cell.0.x + 4., width: (cell.0.width - 5.).max(0.), ..cell.0 };
            p.part(inset(grille, 1.), Material::Vent);
        });
    }

    /// Drives standing up, each with a catch at its top.
    fn tall_drives(&mut self, area: Rect, columns: usize) {
        self.cells(area, columns, 1, Material::DriveBay, |p, cell| {
            let mut cell = Area(inset(cell, 1.));
            let catch = cell.top(cell.0.height * 0.16, 1.);
            p.part(catch, Material::Latch);
            let foot = cell.bottom(4., 1.);
            p.led(foot.x + foot.width / 2. - 1., foot.y + 1., Light::Drive);
            p.part(cell.0, Material::Vent);
        });
    }

    fn fans(&mut self, area: Rect, columns: usize, rows: usize) {
        self.cells(area, columns, rows, Material::Vent, |p, cell| {
            let size = cell.width.min(cell.height) - 2.;
            let middle = cell.center();
            let disc = |size: f64| Rect {
                x: middle.x - size / 2.,
                y: middle.y - size / 2.,
                width: size,
                height: size,
            };
            p.round(disc(size), Material::Fan, size / 2.);
            p.round(disc(size * 0.3), Material::FanHub, size * 0.15);
        });
    }

    fn supplies(&mut self, area: Rect, count: usize) {
        self.cells(area, count, 1, Material::Module, |p, cell| {
            let mut cell = Area(inset(cell, 2.));
            let handle = cell.right(4., 2.);
            p.round(handle, Material::Handle, 1.5);
            p.led(cell.0.x, cell.0.y, Light::Power);
            cell.left(4., 0.);
            let inlet = cell.left(24f64.min(cell.0.width * 0.4), 3.);
            p.round(Area(inlet).top(18., 0.), Material::Recess, 1.5);
            p.vent(cell.0);
        });
    }

    fn screen(&mut self, area: Rect) {
        if area.width < 8. {
            return;
        }
        let height = area.height.min(area.width * 0.7).min(60.);
        let screen = Rect { y: area.y + (area.height - height) / 2., height, ..area };
        self.round(screen, Material::Screen, 1.);
        if self.full {
            let line = inset(screen, screen.height * 0.2);
            for (i, share) in [0.8, 0.5].into_iter().enumerate() {
                let y = line.y + i as f64 * line.height * 0.6;
                let ink = Rect { y, width: line.width * share, height: line.height * 0.25, ..line };
                self.part(ink, Material::ScreenInk);
            }
        }
    }

    /// Room the waiting ports need at their real size, at most `share` of `area`.
    fn port_room(&self, grid: Grid, area: Rect, share: f64) -> f64 {
        let Some((_, socket)) = self.ports.first() else { return 0. };
        let most = area.width * share;
        let grid = grid.fitted(self.ports.len(), *socket, Rect { width: most, ..area });
        grid.natural(self.ports.len(), *socket).0.min(most)
    }

    /// Sets out the waiting ports that `pick` accepts.
    fn set_ports(&mut self, area: Rect, grid: Grid, pick: impl Fn(Socket) -> bool) {
        let (mine, rest): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.ports).into_iter().partition(|(_, s)| pick(*s));
        self.ports = rest;
        // Cells are as large as the largest socket in the block.
        let Some(largest) = largest(&mine.iter().map(|(_, s)| *s).collect::<Vec<_>>()) else { return };
        let grid = grid.fitted(mine.len(), largest, area);
        let cells = grid.cells(mine.len(), largest, area);
        if !self.full {
            if let Some(block) = cells.into_iter().reduce(|a, b| a.union(&b)) {
                self.part(block, Material::PortBlock);
            }
            return;
        }
        let cell_size = largest.size();
        for ((port, socket), cell) in mine.into_iter().zip(cells) {
            // A small socket among larger ones is no larger than it is.
            let (width, height, _) = socket.size();
            let scale = cell.width / cell_size.0;
            let (width, height) = (cell.width.min(width * scale), cell.height.min(height * scale));
            let centre = cell.center();
            let cell = Rect { x: centre.x - width / 2., y: centre.y - height / 2., width, height };
            self.face.ports.push({
                let module = InPort::of(self.device, port, socket);
                Port { id: port.id.clone(), rect: cell, socket, module, latch_up: false }
            });
        }
    }

    /// Sets out the next few of the waiting ports.
    fn some_ports(&mut self, area: Rect, grid: Grid, count: usize) {
        let rest = self.ports.split_off(count.min(self.ports.len()));
        self.all_ports(area, grid);
        self.ports = rest;
    }

    fn all_ports(&mut self, area: Rect, grid: Grid) {
        self.set_ports(area, grid, |_| true);
    }
}

const ONE_ROW: Grid = Grid { rows: 1, bank: 0, along: false };

/// One side of a unit: its own front, or its rear.
pub fn face(device: &Device, side: Side, detail: Detail) -> Faceplate {
    draw(device, side, detail, true)
}

/// The same without the power supplies that nobody has put in, for whoever is putting it
/// together: what looks like a part can be taken hold of.
pub fn face_as_built(device: &Device, side: Side) -> Faceplate {
    draw(device, side, Detail::Full, false)
}

fn draw(device: &Device, side: Side, detail: Detail, guess: bool) -> Faceplate {
    let slot = Slot::of(device);
    let (width, height) = face_size(&slot);
    let style = Style::of(device);
    let whole = Rect { x: 0., y: 0., width, height };
    if side == Side::Rear
        && matches!(style, Style::Patch | Style::Angled | Style::Cassettes)
        && let Some(face) = behind(device, detail, guess)
    {
        return face;
    }
    let arranged = (!device.parts.is_empty()).then(|| arrange(device, side));
    let own = |p: &&Interface| Side::of(p.side.as_ref()) == side;
    let ports: Vec<&Interface> = match &arranged {
        Some(arranged) => arranged.loose.clone(),
        None => device.interfaces.iter().filter(own).take(MAX_PORTS).collect(),
    };
    let ports = ports.into_iter().map(|p| (p, Socket::of(device, p))).collect();
    let empty = Faceplate {
        width,
        height,
        parts: Vec::new(),
        ports: Vec::new(),
        leds: Vec::new(),
        label: None,
        tags: Vec::new(),
    };
    let mut p = Painter { full: detail == Detail::Full, guess, face: empty, device, ports };

    let plate = match (style, side) {
        (Style::Patch | Style::Angled | Style::Cassettes | Style::Shelf | Style::Slack, _) => Material::Steel,
        (_, Side::Rear) => Material::BackPlate,
        _ => Material::Plate,
    };
    p.round(whole, plate, 1.);
    let mut area = Area(inset(whole, 2.));
    if let Some(arranged) = arranged.filter(|a| !a.parts.is_empty()) {
        composed(&mut p, area, style, side, slot, arranged.parts);
        return p.face.latched();
    }
    match (style, side) {
        (Style::Strip, _) => strip(&mut p, area),
        // One with ports is no manager, whatever it is called: show them.
        (Style::VerticalManager, _) if p.ports.is_empty() => vertical_manager(&mut p, area),
        (Style::VerticalManager, _) => strip(&mut p, area),
        (_, Side::Front) => {
            ears(&mut p, &mut area, slot.width);
            front(&mut p, area, style, slot.span.clamp(1, 1000));
        }
        (_, Side::Rear) => rear(&mut p, area, style),
    }
    p.face.latched()
}

/// A panel from behind: the front the other way round, with the port at the back of each jack,
/// or its bare end where it is not wired through. `None` where the back has something of its
/// own.
fn behind(device: &Device, detail: Detail, guess: bool) -> Option<Faceplate> {
    let at_back = |p: &&Interface| parts::own_side(device, p) == Side::Rear;
    let front = face(device, Side::Front, detail);
    let turned = |r: Rect| Rect { x: front.width - r.x - r.width, ..r };
    let whole = Rect { x: 0., y: 0., width: front.width, height: front.height };
    let mut parts = vec![Part { rect: whole, material: Material::Steel, radius: 1. }];
    let mut ports = Vec::new();
    for jack in &front.ports {
        let rect = turned(jack.rect);
        match device.interface(jack.id.as_str()).and_then(|p| wired_through(device, p)).filter(at_back) {
            Some(port) => ports.push(Port {
                id: port.id.clone(),
                rect,
                socket: Socket::of(device, port),
                module: None,
                latch_up: false,
            }),
            None => {
                parts.push(Part { rect, material: Material::Jack, radius: 1. });
                let slot = inset(rect, rect.width.min(rect.height) * 0.25);
                parts.push(Part { rect: slot, material: Material::Recess, radius: 0. });
            }
        }
    }
    if detail == Detail::Low {
        let blocks = front.parts.iter().filter(|p| p.material == Material::PortBlock);
        parts.extend(blocks.map(|p| Part { rect: turned(p.rect), ..*p }));
    } else if device.interfaces.iter().filter(at_back).count() != ports.len() {
        return None;
    }
    // Whoever puts it together takes hold of its blocks where they are.
    let block = |p: &nexmap_model::DevicePart| guess && p.kind == PartKind::Ports;
    if device.parts.iter().any(|p| Side::of(p.side.as_ref()) == Side::Rear && !block(p)) {
        return None;
    }
    let leds = Vec::new();
    let face = Faceplate { parts, ports, leds, label: None, tags: Vec::new(), ..front };
    Some(face.latched())
}

/// Room the ports of a part need, side by side at their real size.
pub(crate) fn natural_size(sockets: &[Socket], rows: usize) -> (f64, f64) {
    let Some(largest) = largest(sockets) else { return (0., 0.) };
    Grid { rows, bank: part_bank(sockets), along: false }.natural(sockets.len(), largest)
}

/// The socket whose size the cells of a block have.
fn largest(sockets: &[Socket]) -> Option<Socket> {
    // The widest, and of those the highest.
    let by = |s: &Socket| (s.size().0, s.size().1);
    sockets.iter().copied().max_by(|a, b| by(a).partial_cmp(&by(b)).unwrap_or(std::cmp::Ordering::Equal))
}

fn part_bank(sockets: &[Socket]) -> usize {
    match sockets.len() {
        0..=12 => 0,
        _ if sockets.iter().any(|s| s.is_pluggable()) => 4,
        _ => 6,
    }
}

/// A side whose parts say where they stand. What such a unit usually shows, such as drives
/// or fans, fills the widest stretch that is left.
fn composed<'a>(
    p: &mut Painter<'a>,
    area: Area,
    style: Style,
    side: Side,
    slot: Slot,
    parts: Vec<Placed<'a>>,
) {
    let ground = parts::ground(p.device, side);
    if side == Side::Front && slot.fixing == Fixing::Rack {
        let mut edges = area;
        ears(p, &mut edges, slot.width);
    }
    // The stretches from left to right that no part reaches into.
    let mut spans: Vec<(f64, f64)> = parts.iter().map(|p| (p.rect.x, p.rect.x + p.rect.width)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut gaps = Vec::new();
    let mut from = ground.x;
    for (start, end) in spans.into_iter().chain([(ground.x + ground.width, f64::INFINITY)]) {
        if start - from > 6. {
            gaps.push(Rect { x: from, width: start - from, ..ground });
        }
        from = from.max(end);
    }
    let widest = (0..gaps.len()).max_by(|a, b| gaps[*a].width.total_cmp(&gaps[*b].width));
    if !p.full {
        for part in parts.iter().take(5) {
            let material = if part.ports.is_empty() { Material::Module } else { Material::PortBlock };
            p.part(inset(part.rect, 1.5), material);
        }
        return;
    }
    let all_loose = p.ports.clone();
    let loose = !all_loose.is_empty();
    for (i, gap) in gaps.into_iter().enumerate() {
        let inner = Area(Rect { x: gap.x + 1.5, width: gap.width - 3., ..gap });
        if Some(i) != widest {
            if gap.width > 14. {
                p.vent(inset(inner.0, 5.));
            }
        } else if side == Side::Front {
            // A name needs some room. Narrower, only what is in the way of no port is left.
            if gap.width > 90. || loose {
                front(p, inner, style, slot.span.clamp(1, 1000));
            } else {
                p.marking(&mut Area(inner.0), inner.0.width * 5.);
            }
        } else if passes_through(&p.device.device_type) {
            // No fans in a panel.
            let rows = p.ports.len().div_ceil(24).max(1);
            p.all_ports(inner.0, Grid { rows, bank: 0, along: true });
        } else if gap.width > 40. || loose {
            rear_middle(p, inner);
        } else {
            p.vent(inset(inner.0, 5.));
        }
    }
    let drawn: std::collections::HashSet<&Id> = p.face.ports.iter().map(|port| &port.id).collect();
    p.ports = all_loose.into_iter().filter(|(port, _)| !drawn.contains(&port.id)).collect();
    if !p.ports.is_empty() {
        // Nothing is left between the parts. Better drawn small than not at all.
        let foot = Rect { y: ground.y + ground.height, height: 1.8, ..ground };
        p.all_ports(foot, ONE_ROW);
    }
    for part in parts {
        draw_part(p, part);
    }
    link_lights(p);
}

/// One part: what it is set in, its name, its ports, and what it has besides.
fn draw_part<'a>(p: &mut Painter<'a>, placed: Placed<'a>) {
    let Placed { part, rect, ports } = placed;
    let mut area = Area(inset(rect, 0.4));
    if part.is_empty() {
        // A blank, with the screws that hold it.
        p.round(area.0, Material::Module, 1.);
        let c = area.0.center();
        for x in [area.0.x + 4., area.0.x + area.0.width - 4.] {
            p.round(Rect { x: x - 1.6, y: c.y - 1.6, width: 3.2, height: 3.2 }, Material::Screw, 1.6);
        }
        return;
    }
    let sockets: Vec<Socket> = ports.iter().map(|port| Socket::of(p.device, port)).collect();
    let rows = parts::rows_of(part, &sockets);
    let hot = part.hot_swap == Some(true);
    match part.kind {
        PartKind::Supply => {
            p.round(area.0, if hot { Material::Module } else { Material::Recess }, 1.);
        }
        PartKind::NetworkCard | PartKind::StorageAdapter => {
            p.round(area.0, Material::Steel, 0.6);
            let tab = area.right(5., 1.);
            p.round(
                Rect { x: tab.x + 1., y: tab.center().y - 1.5, width: 3., height: 3. },
                Material::Screw,
                1.5,
            );
        }
        PartKind::LineCard | PartKind::Uplinks => {
            p.round(area.0, Material::Module, 1.);
            let grip = if part.kind == PartKind::LineCard { 5. } else { 3.4 };
            for handle in [area.left(grip, 1.), area.right(grip, 1.)] {
                p.round(inset(handle, 0.6), Material::Handle, 1.2);
            }
        }
        PartKind::Fans => {
            p.round(area.0, Material::Module, 1.);
            let count = (area.0.width / area.0.height.max(1.)).round().clamp(1., 8.);
            p.fans(inset(area.0, 1.), count as usize, 1);
        }
        PartKind::Management | PartKind::Stacking => {
            // A line round it sets it apart from the ports beside it.
            p.round(area.0, Material::Ear, 1.);
            let inner = inset(area.0, 0.7);
            p.round(inner, Material::Recess, 0.6);
        }
        _ => {}
    }
    let mut inner = Area(inset(area.0, parts::PAD_MM - 0.4));
    let tag = inner.top(parts::TAG_MM - 0.6, 0.6);
    let called = parts::title(part);
    // A plain block of ports has a name only if somebody gave it one.
    if part.kind != PartKind::Ports || part.name.as_deref().is_some_and(|n| !n.trim().is_empty()) {
        let dark = matches!(part.kind, PartKind::Management | PartKind::Stacking)
            || part.kind == PartKind::Supply && !hot;
        p.face.tags.push(Tag { part: part.id.clone(), rect: tag, text: called.to_owned(), dark });
    }
    if part.kind == PartKind::Supply && hot {
        // The handle it comes out by, its light, and the grille of its fan.
        let handle = inner.right(4., 2.);
        p.round(handle, Material::Handle, 1.5);
        let (width, height) = natural_size(&sockets, rows);
        let block = if ports.is_empty() { Rect { width: 0., ..inner.0 } } else { inner.left(width, 4.) };
        let height = height.min(block.height);
        let block = Rect { height, ..block };
        let mut fan = Area(inner.0);
        let light = fan.top(4., 0.);
        p.led(light.x + 1., light.y + 1., Light::Power);
        p.vent(fan.0);
        inner = Area(block);
    }
    let bank = part_bank(&sockets);
    let kept = std::mem::take(&mut p.ports);
    p.ports = ports.into_iter().zip(sockets).collect();
    p.all_ports(inner.0, Grid { rows, bank, along: false });
    p.ports = kept;
}

/// Fans in the middle of a back, with any ports that have no part beside them.
fn rear_middle(p: &mut Painter, mut area: Area) {
    let grid = Grid { rows: if p.ports.len() > 8 { 2 } else { 1 }, bank: 0, along: false };
    let room = p.port_room(grid, area.0, 0.7);
    let block = area.left(room, if room > 0. { 6. } else { 0. });
    p.all_ports(block, grid);
    let rows = (area.0.height / 90.).ceil().clamp(1., 40.);
    let columns = (area.0.width / (area.0.height / rows).max(1.)).clamp(1., 8.);
    p.fans(area.0, columns as usize, rows as usize);
}

/// What a viewer standing at `view` sees of a mounted device: its front, its
/// back when it is mounted on the other side and can be seen from this one, or nothing.
/// Whether something stands before it is for [`crate::placement::is_covered`].
pub fn face_seen(device: &Device, view: Side, detail: Detail) -> Option<Faceplate> {
    let slot = Slot::of(device);
    if slot.side == view {
        Some(face(device, Side::Front, detail))
    } else {
        (slot.fixing == Fixing::Rack && (slot.full_depth || passes_through(&device.device_type)))
            .then(|| face(device, Side::Rear, detail))
    }
}

/// The side of the rack a port faces.
pub fn port_side(device: &Device, port: &Interface) -> Side {
    let mounted = Side::of(device.side.as_ref());
    if parts::own_side(device, port) == Side::Rear { mounted.opposite() } else { mounted }
}

fn ears(p: &mut Painter, area: &mut Area, width: crate::gear::Width) {
    use crate::gear::Width::*;
    let whole = area.0;
    let mut flanges = Vec::new();
    if width != Right {
        flanges.push(area.left(14., 3.));
    }
    if width != Left {
        flanges.push(area.right(14., 3.));
    }
    // What stands on a desk or hangs on a wall has none.
    if !p.full || !belongs_in_a_rack(p.device) {
        return;
    }
    for ear in flanges {
        p.part(ear, Material::Ear);
        for y in [whole.y + 5., whole.y + whole.height - 12.] {
            p.round(Rect { x: ear.x + 3.5, y, width: 7., height: 7. }, Material::Screw, 3.5);
        }
    }
}

fn front(p: &mut Painter, mut area: Area, style: Style, span: i32) {
    let units = span as usize;
    let half = area.0.width < 300.;
    let across = |full: usize| if half { full.div_ceil(2) } else { full };
    if style.is_passive() && !p.ports.is_empty() {
        let room = p.port_room(ONE_ROW, area.0, 0.5);
        let block = area.right(room, 6.);
        p.all_ports(block, ONE_ROW);
    }
    match style {
        Style::Switch | Style::Firewall => {
            // A chassis has its ports in the top unit, over the trays that cool it.
            if units > 1 && p.ports.len() <= 48 {
                let trays = area.bottom(UNIT_MM * (units - 1) as f64 - 2., 4.);
                p.trays(trays, across(2), units - 1);
            }
            let strip = p.marking(&mut area, 52.);
            p.service(strip);
            if style == Style::Firewall {
                let stripe = area.left(4., 4.);
                p.part(stripe, Material::Accent);
            }
            let copper = p.ports.iter().filter(|(_, s)| !s.is_pluggable()).count();
            let pluggable = p.ports.len() - copper;
            let rows = |count: usize| if count > 8 { 2 } else { 1 };
            if copper > 0 && pluggable > 0 {
                let socket =
                    p.ports.iter().map(|(_, s)| *s).find(|s| s.is_pluggable()).unwrap_or(Socket::Cage);
                let grid = Grid { rows: if pluggable > 1 { 2 } else { 1 }, bank: 0, along: false };
                let room = grid.natural(pluggable, socket).0.min(area.0.width * 0.4);
                let uplinks = area.right(room, 7.);
                p.set_ports(uplinks, grid, Socket::is_pluggable);
            }
            let grid = Grid { rows: rows(p.ports.len()), bank: if copper > 0 { 6 } else { 4 }, along: false };
            let room = p.port_room(grid, area.0, 1.);
            let block = area.left(room, 8.);
            p.all_ports(block, grid);
            link_lights(p);
            p.vent(inset(area.0, 4.));
        }
        Style::Appliance => {
            let strip = p.marking(&mut area, 70.);
            p.service(strip);
            let stripe = area.left(4., 6.);
            p.part(stripe, Material::Accent);
            let grid = Grid { rows: 1, bank: 4, along: false };
            let room = p.port_room(grid, area.0, 0.8);
            let block = area.right(room, 8.);
            p.all_ports(block, grid);
            link_lights(p);
            p.vent(inset(area.0, 5.));
        }
        Style::Console => {
            p.marking(&mut area, 60.);
            let end = area.right(34., 6.);
            let grid = Grid { rows: if p.ports.len() > 16 { 2 } else { 1 }, bank: 8, along: false };
            p.all_ports(area.0, grid);
            p.screen(inset(end, 6.));
        }
        Style::Server => {
            let strip = p.marking(&mut area, 60.);
            p.service(strip);
            let mut controls = Area(inset(area.left(9., 4.), 1.));
            let power = controls.top(7., 3.);
            p.round(power, Material::Button, 3.5);
            if p.full {
                // The tag that pulls out, with the serial number on it.
                let tag = controls.bottom(controls.0.height.min(16.), 0.);
                p.round(tag, Material::Module, 0.8);
            }
            let room = p.port_room(ONE_ROW, area.0, 0.5);
            let block = area.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            if units == 1 {
                let mesh = area.left(area.0.width * 0.12, 4.);
                p.vent(mesh);
                p.drives(area.0, across(4), 2);
            } else {
                let mesh = area.top(6., 2.);
                p.vent(mesh);
                p.tall_drives(area.0, across(16));
            }
        }
        Style::Gpu => {
            let mut deck = Area(area.bottom(UNIT_MM - 6., 4.));
            p.marking(&mut deck, 60.);
            let room = p.port_room(ONE_ROW, deck.0, 0.5);
            let block = deck.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            p.drives(deck.0, across(4), 2);
            p.fans(area.0, across(units.clamp(2, 6)), (units / 3).clamp(1, 8));
        }
        Style::Blade => {
            let mut bezel = Area(area.top(16., 3.));
            p.marking(&mut bezel, 110.);
            let room = p.port_room(ONE_ROW, bezel.0, 0.7);
            let block = bezel.left(room, 4.);
            p.all_ports(block, ONE_ROW);
            p.cells(area.0, across(8), 2, Material::Module, |p, cell| {
                let mut blade = Area(inset(cell, 2.));
                let handle = blade.bottom(5., 2.);
                p.round(handle, Material::Handle, 1.5);
                let head = blade.top(4., 2.);
                p.led(head.x + 1., head.y + 1., Light::Power);
                p.led(head.x + 5., head.y + 1., Light::Status);
                p.vent(blade.0);
            });
        }
        Style::Storage | Style::Nas => {
            p.marking(&mut area, 40.);
            let room = p.port_room(ONE_ROW, area.0, 0.4);
            let block = area.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            if style == Style::Nas {
                p.drives(area.0, across(4), 1);
            } else {
                p.drives(area.0, across(4), (units * 3 / 2).clamp(2, 24));
            }
        }
        Style::Tape => {
            p.marking(&mut area, 40.);
            let room = p.port_room(ONE_ROW, area.0, 0.3);
            let block = area.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            let middle = Area(area.0).0.width * 0.2;
            let left = area.left((area.0.width - middle) / 2. - 4., 4.);
            let screen = area.left(middle, 4.);
            p.screen(inset(screen, 4.));
            for magazine in [left, area.0] {
                p.cells(magazine, 1, 1, Material::Module, |p, cell| {
                    let mut cell = Area(inset(cell, 4.));
                    let handle = cell.bottom(6., 3.);
                    p.round(handle, Material::Handle, 2.);
                    p.part(cell.0, Material::Recess);
                });
            }
        }
        Style::Desktop => {
            p.marking(&mut area, 70.);
            let room = p.port_room(ONE_ROW, area.0, 0.4);
            let block = area.right(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            let button = area.right(12., 6.);
            p.round(Rect { height: button.height.min(12.), ..button }, Material::Button, 6.);
            p.vent(area.0);
        }
        Style::Drawer => {
            let lip = area.bottom(9., 3.);
            let grip = Rect { x: lip.x + lip.width * 0.3, width: lip.width * 0.4, ..lip };
            p.round(grip, Material::Handle, 3.);
            let room = p.port_room(ONE_ROW, area.0, 0.4);
            let block = area.right(room, 6.);
            p.all_ports(block, ONE_ROW);
            p.marking(&mut area, 90.);
        }
        Style::Ups => {
            p.marking(&mut area, 60.);
            let grid = Grid { rows: units, bank: 0, along: true };
            let room = p.port_room(grid, area.0, 0.55);
            let block = area.right(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, grid);
            let panel = area.left(52., 6.);
            p.screen(inset(panel, 4.));
            p.cells(area.0, 1, 1, Material::Module, |p, cell| {
                let mut cell = Area(inset(cell, 3.));
                let handle = cell.right(6., 4.);
                p.round(handle, Material::Handle, 2.);
                p.vent(cell.0);
            });
        }
        Style::PowerShelf => {
            p.marking(&mut area, 50.);
            let grid = Grid { rows: units, bank: 0, along: true };
            let room = p.port_room(grid, area.0, 0.4);
            let block = area.right(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, grid);
            p.supplies(area.0, across(4));
        }
        Style::Patch => {
            let foot = area.bottom(8., 0.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            if p.full && foot.width > 200. {
                // A holder for the paper strip that names the ports.
                let holder = Rect { x: foot.x + 156., width: foot.width - 156., ..foot };
                p.round(inset(holder, 1.2), Material::Module, 0.8);
            }
            let grid = Grid { rows: p.ports.len().div_ceil(across(24)).max(1), bank: 6, along: true };
            p.all_ports(area.0, grid);
        }
        Style::CableManager => {
            // Rings on a plain bar, with the name on the bar under them.
            let foot = area.bottom(8., 1.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            p.part(area.0, Material::Recess);
            if p.full {
                let count = across(5);
                let pitch = area.0.width / count as f64;
                for i in 0..count {
                    let ring = Rect { x: area.0.x + (i as f64 + 0.5) * pitch - 6., width: 12., ..area.0 };
                    p.round(ring, Material::Plastic, 4.);
                    p.round(inset(ring, 3.), Material::Recess, 2.);
                }
            }
        }
        Style::Brush => {
            let foot = area.bottom(8., 1.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            p.round(area.0, Material::Recess, 2.);
            let mut bristles = Area(inset(area.0, 3.));
            let upper = bristles.top(bristles.0.height / 2. - 0.6, 1.2);
            p.part(upper, Material::Bristle);
            p.part(bristles.0, Material::Bristle);
        }
        Style::Shelf => {
            let lip = area.bottom(12., 0.);
            p.label(Rect { width: lip.width.min(150.), ..lip });
            p.part(area.0, Material::Recess);
        }
        Style::Blank | Style::Strip | Style::VerticalManager => {
            p.marking(&mut area, 150.);
            p.all_ports(area.0, ONE_ROW);
        }
        Style::Chassis => chassis(p, area, units, half),
        Style::Instrument => {
            let strip = p.marking(&mut area, 66.);
            p.service(strip);
            let panel = area.left(58., 6.);
            p.screen(inset(panel, 5.));
            let grid = Grid { rows: if p.ports.len() > 12 { 2 } else { 1 }, bank: 4, along: false };
            let room = p.port_room(grid, area.0, 0.8);
            let block = area.right(room, 8.);
            p.all_ports(block, grid);
            link_lights(p);
            p.vent(inset(area.0, 5.));
        }
        Style::Recorder => {
            p.marking(&mut area, 44.);
            let room = p.port_room(ONE_ROW, area.0, 0.3);
            let block = area.right(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            // The dial that winds a picture back.
            let dial = area.right(40., 5.);
            let size = (dial.height - 6.).min(dial.width).max(0.);
            let c = dial.center();
            let round =
                |size: f64| Rect { x: c.x - size / 2., y: c.y - size / 2., width: size, height: size };
            p.round(round(size), Material::Button, size / 2.);
            if p.full {
                p.round(round(size * 0.45), Material::FanHub, size * 0.225);
            }
            p.drives(area.0, across(4), units.min(4));
        }
        Style::Flash => {
            p.marking(&mut area, 40.);
            let room = p.port_room(ONE_ROW, area.0, 0.4);
            let block = area.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            p.tall_drives(area.0, across(24));
        }
        Style::TopLoading => {
            p.marking(&mut area, 40.);
            let room = p.port_room(ONE_ROW, area.0, 0.4);
            let block = area.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            p.trays(area.0, 1, units.div_ceil(2).min(6));
        }
        Style::MultiNode => {
            let room = p.port_room(ONE_ROW, area.0, 0.3);
            p.marking(&mut area, 40.);
            let block = area.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            let nodes = across(4);
            let width = area.0.width / nodes as f64;
            for _ in 0..nodes {
                let mut node = Area(area.left(width, 0.));
                node.right(4., 0.);
                if p.full {
                    let head = node.top(7., 2.);
                    p.round(Rect { width: 6., height: 6., ..head }, Material::Button, 3.);
                    p.led(head.x + 9., head.y + 2., Light::Power);
                    p.led(head.x + 13., head.y + 2., Light::Status);
                }
                p.tall_drives(node.0, 6);
            }
        }
        Style::Battery => {
            p.marking(&mut area, 60.);
            let room = p.port_room(ONE_ROW, area.0, 0.4);
            let block = area.right(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            let stripe = area.left(4., 5.);
            p.part(stripe, Material::Accent);
            p.cells(area.0, across(2), 1, Material::Module, |p, cell| {
                let mut cell = Area(inset(cell, 4.));
                for handle in [cell.left(6., 4.), cell.right(6., 4.)] {
                    p.round(handle, Material::Handle, 2.);
                }
                let middle =
                    Rect { height: cell.0.height * 0.4, y: cell.0.y + cell.0.height * 0.3, ..cell.0 };
                p.vent(middle);
            });
        }
        Style::Breakers => {
            p.marking(&mut area, 60.);
            let room = p.port_room(ONE_ROW, area.0, 0.4);
            let block = area.right(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            p.cells(area.0, across(16), units.min(4), Material::Module, |p, cell| {
                let cell = inset(cell, 2.);
                let slot = inset(cell, cell.width * 0.2);
                p.part(slot, Material::Recess);
                p.round(Rect { height: slot.height * 0.5, ..slot }, Material::Button, 1.);
            });
        }
        Style::FlatStrip | Style::Transfer => {
            p.marking(&mut area, 44.);
            let changes_over = style == Style::Transfer;
            let panel = area.left(if changes_over { 62. } else { 34. }, 5.);
            p.screen(inset(panel, 5.));
            if changes_over {
                // One light for each supply, and the button that chooses.
                let mut choice = Area(area.left(14., 5.));
                for light in [Light::Power, Light::Status] {
                    let place = choice.top(8., 0.);
                    p.led(place.x + 2., place.y + 4., light);
                }
                let button = choice.bottom(12., 0.);
                p.round(Rect { width: button.height, ..button }, Material::Button, button.height / 2.);
            }
            let grid = Grid { rows: units.min(4), bank: 4, along: true };
            p.all_ports(area.0, grid);
        }
        Style::Cassettes => {
            let foot = area.bottom(8., 0.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            let (columns, rows) = (across(4), units.min(8));
            if !p.full {
                let grid = Grid { rows: units, bank: 6, along: true };
                return p.all_ports(area.0, grid);
            }
            let each = p.ports.len().div_ceil(columns * rows);
            let height = area.0.height / rows as f64;
            for _ in 0..rows {
                let mut row = Area(area.top(height, 0.));
                let width = row.0.width / columns as f64;
                for _ in 0..columns {
                    let mut cell = Area(inset(row.left(width, 0.), 1.5));
                    for catch in [cell.left(3.5, 2.), cell.right(3.5, 2.)] {
                        p.round(catch, Material::Latch, 1.);
                    }
                    if p.ports.is_empty() {
                        p.part(inset(cell.0, 2.), Material::Module);
                    } else {
                        p.some_ports(cell.0, Grid { rows: 1, bank: 0, along: true }, each);
                    }
                }
            }
        }
        Style::Angled => {
            let foot = area.bottom(8., 0.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            // Two halves that lean back from a ridge in the middle.
            let rows = units.max(p.ports.len().div_ceil(across(24))).max(1);
            let half = (area.0.width - 10.).max(0.) / 2.;
            let count = p.ports.len().div_ceil(2);
            if !p.full {
                let grid = Grid { rows, bank: 6, along: true };
                return p.all_ports(area.0, grid);
            }
            let (left, right) = (area.left(half, 0.), area.right(half, 0.));
            let mut ridge = Area(inset(area.0, 1.));
            let lit = ridge.left(ridge.0.width / 2., 0.);
            p.part(lit, Material::Ear);
            p.part(ridge.0, Material::Vent);
            let grid = Grid { rows, bank: 6, along: true };
            p.some_ports(left, grid, count);
            p.all_ports(right, grid);
        }
        Style::Vented => {
            let foot = area.bottom(8., 1.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            let rows = units.min(3);
            let height = area.0.height / rows as f64;
            for _ in 0..rows {
                let row = area.top(height, 0.);
                p.vent(inset(row, 2.));
            }
        }
        Style::FanTray => {
            p.marking(&mut area, 60.);
            let room = p.port_room(ONE_ROW, area.0, 0.3);
            let block = area.right(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            p.fans(area.0, across(6), 1);
        }
        Style::Locker => {
            let foot = area.bottom(10., 2.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            p.round(area.0, Material::Module, 1.5);
            if p.full {
                let c = area.0.center();
                let grip = Rect { x: c.x - 40., y: c.y - 4., width: 80f64.min(area.0.width), height: 8. };
                if grip.x > area.0.x {
                    p.round(grip, Material::Handle, 4.);
                }
                let lock = area.right(18., 0.);
                let lock = Rect { x: lock.x + 4., y: lock.center().y - 4., width: 8., height: 8. };
                p.round(lock, Material::Screw, 4.);
            }
        }
        Style::Duct => {
            // A cover between two rows of fingers.
            let foot = area.bottom(8., 0.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            p.part(area.0, Material::Recess);
            let cover = inset(area.0, 0.);
            let depth = (cover.height * 0.24).min(11.);
            if p.full {
                let count = (cover.width / 12.).clamp(1., 60.) as usize;
                let pitch = cover.width / count as f64;
                for i in 0..count {
                    let x = cover.x + (i as f64 + 0.25) * pitch;
                    let finger = Rect { x, width: pitch * 0.5, height: depth, ..cover };
                    p.round(finger, Material::Plastic, 1.);
                    p.round(Rect { y: cover.y + cover.height - depth, ..finger }, Material::Plastic, 1.);
                }
            }
            let lid = Rect { y: cover.y + depth, height: (cover.height - 2. * depth).max(0.), ..cover };
            p.round(lid, Material::Plastic, 1.);
        }
        Style::Lacing => {
            let foot = area.bottom(8., 1.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            p.part(area.0, Material::Recess);
            let bar = Rect { y: area.0.center().y - 4., height: 8f64.min(area.0.height), ..area.0 };
            let bar = Rect { y: bar.y.max(area.0.y), ..bar };
            p.round(bar, Material::Handle, 2.);
            if p.full {
                let count = across(9);
                let pitch = bar.width / count as f64;
                for i in 0..count {
                    let x = bar.x + (i as f64 + 0.5) * pitch - 4.;
                    p.round(Rect { x, y: bar.y + 2.5, width: 8., height: 3. }, Material::Recess, 1.5);
                }
            }
        }
        Style::Slack => {
            let foot = area.bottom(8., 1.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            p.round(area.0, Material::Recess, 2.);
            if p.full {
                let count = across(4);
                let pitch = area.0.width / count as f64;
                let size = (area.0.height - 4.).min(pitch - 4.).max(1.);
                for i in 0..count {
                    let c = Point { x: area.0.x + (i as f64 + 0.5) * pitch, y: area.0.center().y };
                    let ring = |size: f64| Rect {
                        x: c.x - size / 2.,
                        y: c.y - size / 2.,
                        width: size,
                        height: size,
                    };
                    p.round(ring(size), Material::Coupler, size / 2.);
                    p.round(ring(size * 0.84), Material::Recess, size * 0.42);
                    p.round(ring(size * 0.5), Material::Plastic, size * 0.25);
                }
            }
        }
        Style::Earth => {
            let foot = area.bottom(8., 1.);
            p.label(Rect { width: foot.width.min(150.), ..foot });
            let bar = inset(area.0, (area.0.height * 0.18).min(8.));
            p.round(bar, Material::Latch, 1.);
            if p.full {
                let count = across(14);
                let pitch = bar.width / count as f64;
                let size = (bar.height * 0.5).min(pitch * 0.6);
                for i in 0..count {
                    let x = bar.x + (i as f64 + 0.5) * pitch - size / 2.;
                    let hole = Rect { x, y: bar.center().y - size / 2., width: size, height: size };
                    p.round(hole, Material::Screw, size / 2.);
                }
            }
        }
        Style::RackScreen => {
            let mut lip = Area(area.bottom(12., 2.));
            p.marking(&mut lip, 90.);
            let room = p.port_room(ONE_ROW, lip.0, 0.4);
            let block = lip.right(room, 4.);
            p.all_ports(block, ONE_ROW);
            p.round(area.0, Material::Screen, 1.5);
            if p.full {
                // A few lines and a graph, as on a wall of monitoring.
                let view = inset(area.0, area.0.height.min(area.0.width) * 0.08);
                for (i, share) in [0.32, 0.22, 0.27].into_iter().enumerate() {
                    let y = view.y + i as f64 * view.height * 0.1;
                    let line = Rect { y, width: view.width * share, height: view.height * 0.035, ..view };
                    p.part(line, Material::ScreenInk);
                }
                for (i, share) in [0.3, 0.5, 0.42, 0.66, 0.58, 0.8, 0.7].into_iter().enumerate() {
                    let (width, height) = (view.width * 0.06, view.height * 0.8 * share);
                    let x = view.x + view.width * (0.42 + 0.083 * i as f64);
                    let bar = Rect { x, y: view.y + view.height - height, width, height };
                    p.part(bar, Material::ScreenInk);
                }
            }
        }
    }
}

/// Cards on their sides, one above another, over the supplies that feed them.
fn chassis(p: &mut Painter, mut area: Area, units: usize, half: bool) {
    let mut head = Area(area.top(16., 3.));
    p.marking(&mut head, 110.);
    p.vent(inset(head.0, 3.));
    let feet = (area.0.height * 0.2).clamp(UNIT_MM * 0.7, UNIT_MM * 3.);
    let supplies = area.bottom(feet, 3.);
    p.supplies(supplies, if half { 2 } else { 4 });
    let count = p.ports.len();
    if !p.full {
        if count == 0 {
            return p.part(area.0, Material::Module);
        }
        let grid = Grid { rows: (units - 1).clamp(1, 32), bank: 0, along: true };
        return p.all_ports(area.0, grid);
    }
    let cards = ((area.0.height / UNIT_MM).round() as usize).clamp(1, 40);
    let height = area.0.height / cards as f64;
    // The card in the middle runs the others and has no ports to give.
    let brain = (cards >= 3).then_some(cards / 2);
    let live = cards - usize::from(brain.is_some());
    let each = count.div_ceil(live);
    for i in 0..cards {
        let mut card = Area(inset(area.top(height, 0.), 1.2));
        if i > 0 {
            let seam = Rect { y: card.0.y - 1.6, height: 0.8, ..card.0 };
            p.part(seam, Material::Vent);
        }
        for grip in [card.left(5., 3.), card.right(5., 3.)] {
            p.round(inset(grip, 0.6), Material::Handle, 1.5);
        }
        let lights = card.left(7., 2.);
        p.led(lights.x, lights.y + 4., Light::Power);
        p.led(lights.x, lights.y + 9., Light::Status);
        if brain == Some(i) {
            let stripe = card.left(4., 5.);
            p.part(stripe, Material::Accent);
            let screen = card.left(46., 6.);
            p.screen(inset(screen, 4.));
            p.vent(inset(card.0, 5.));
        } else if p.ports.is_empty() {
            p.vent(inset(card.0, 6.));
        } else {
            let grid = Grid { rows: if each > 24 { 2 } else { 1 }, bank: 6, along: false };
            p.some_ports(card.0, grid, each);
        }
    }
    link_lights(p);
}

/// Puts a light in the frame at the top corner of each jack.
fn link_lights(p: &mut Painter) {
    let lights: Vec<Led> = p
        .face
        .ports
        .iter()
        .filter(|port| port.rect.height > 8.)
        .map(|port| Led {
            rect: Rect { x: port.rect.x + 1., y: port.rect.y + 0.4, width: 1.8, height: 1.2 },
            light: Light::Link(port.id.clone()),
        })
        .collect();
    p.face.leds.extend(lights);
}

/// Power supplies on the right, ports in the middle, fans in the rest.
fn rear(p: &mut Painter, mut area: Area, style: Style) {
    match style {
        Style::Patch | Style::Angled | Style::Cassettes => {
            let grid = Grid { rows: p.ports.len().div_ceil(24).max(1), bank: 6, along: true };
            return p.all_ports(area.0, grid);
        }
        Style::Blank | Style::Drawer | Style::Breakers | Style::RackScreen => {
            return p.all_ports(area.0, ONE_ROW);
        }
        style if style.is_passive() => return p.all_ports(area.0, ONE_ROW),
        Style::Battery | Style::FlatStrip | Style::Transfer => {
            // The heavy connectors that join it to the rest, or feed it.
            let ends = area.right((area.0.width * 0.3).min(130.), 6.);
            p.cells(ends, 2, 1, Material::Module, |p, cell| {
                p.round(inset(cell, cell.width.min(cell.height) * 0.22), Material::Recess, 2.);
            });
            let room = p.port_room(ONE_ROW, area.0, 0.6);
            let block = area.left(room, if room > 0. { 6. } else { 0. });
            p.all_ports(block, ONE_ROW);
            return p.vent(inset(area.0, 6.));
        }
        _ => {}
    }
    if style == Style::Ups {
        let vents = area.right((area.0.width * 0.4).min(180.), 6.);
        p.vent(inset(vents, 6.));
    } else if p.guess {
        let supplies = area.right((area.0.width * 0.4).min(180.), 6.);
        p.supplies(supplies, 2);
    }
    let grid = Grid { rows: if p.ports.len() > 8 { 2 } else { 1 }, bank: 0, along: false };
    let room = p.port_room(grid, area.0, 0.5);
    let block = area.left(room, if room > 0. { 6. } else { 0. });
    p.all_ports(block, grid);
    // Fans come up to about 90 mm across, so a tall unit has several rows.
    let rows = (area.0.height / 90.).ceil().clamp(1., 40.);
    let columns = (area.0.width / (area.0.height / rows).max(1.)).clamp(1., 8.);
    p.fans(area.0, columns as usize, rows as usize);
}

/// A meter at the top, then a column of outlets down the strip.
fn strip(p: &mut Painter, mut area: Area) {
    let head = area.top((area.0.height * 0.15).min(70.), 4.);
    p.screen(inset(head, 5.));
    area.bottom(6., 0.);
    p.part(area.0, Material::Recess);
    let count = p.ports.len();
    if count == 0 {
        return;
    }
    if !p.full {
        let block = inset(area.0, 6.);
        return p.part(block, Material::PortBlock);
    }
    // Spread down the whole strip, as on the real thing.
    let pitch = area.0.height / count as f64;
    for (i, (port, socket)) in std::mem::take(&mut p.ports).into_iter().enumerate() {
        let (width, height, gap) = socket.size();
        let scale = ((pitch - gap.min(pitch * 0.15)) / height).min((area.0.width - 2.) / width).min(1.);
        let (width, height) = (width * scale, height * scale);
        let rect = Rect {
            x: area.0.x + (area.0.width - width) / 2.,
            y: area.0.y + pitch * (i as f64 + 0.5) - height / 2.,
            width,
            height,
        };
        let module = InPort::of(p.device, port, socket);
        p.face.ports.push(Port { id: port.id.clone(), rect, socket, module, latch_up: false });
    }
}

/// Fingers down both edges of an open duct.
fn vertical_manager(p: &mut Painter, area: Area) {
    p.part(area.0, Material::Recess);
    if !p.full {
        return;
    }
    let count = (area.0.height / (UNIT_MM / 2.)).clamp(1., 400.) as usize;
    let pitch = area.0.height / count as f64;
    for i in 0..count {
        let finger =
            Rect { y: area.0.y + (i as f64 + 0.3) * pitch, width: 10., height: pitch * 0.4, ..area.0 };
        p.round(finger, Material::Plastic, 1.);
        let across = Rect { x: area.0.x + area.0.width - 10., ..finger };
        p.round(across, Material::Plastic, 1.);
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Bay, DeviceType::*, Mount};

    use super::*;
    use crate::{
        catalogue::GEAR,
        testing::{strip, *},
    };

    fn inside(outer: &Rect, r: &Rect) -> bool {
        const E: f64 = 1e-6;
        r.x >= outer.x - E
            && r.y >= outer.y - E
            && r.x + r.width <= outer.x + outer.width + E
            && r.y + r.height <= outer.y + outer.height + E
    }
    fn overlap(a: &Rect, b: &Rect) -> bool {
        const E: f64 = 1e-6;
        a.x + E < b.x + b.width
            && b.x + E < a.x + a.width
            && a.y + E < b.y + b.height
            && b.y + E < a.y + a.height
    }

    /// Everything a face must hold to, whatever the unit.
    fn check(device: &Device, what: &str) {
        for side in [Side::Front, Side::Rear] {
            let full = face(device, side, Detail::Full);
            let whole = Rect { x: 0., y: 0., width: full.width, height: full.height };
            let ports: Vec<&Port> = full.ports.iter().collect();
            let wanted = device.interfaces.iter().filter(|p| Side::of(p.side.as_ref()) == side).count();
            assert_eq!(ports.len(), wanted.min(MAX_PORTS), "{what} {side}: every port is there to press");
            for (i, port) in ports.iter().enumerate() {
                assert!(inside(&whole, &port.rect), "{what} {side}: port {i} is outside {:?}", port.rect);
                assert!(port.rect.width > 0. && port.rect.height > 0.);
                assert!(port.parts().iter().all(|p| inside(&port.rect, &p.rect)));
                if i < 100 {
                    assert!(
                        ports[..i].iter().all(|o| !overlap(&o.rect, &port.rect)),
                        "{what} {side}: ports overlap"
                    );
                }
                let hidden = full.parts.iter().find(|p| {
                    // What a port stands on as a whole is the plate of its part.
                    overlap(&p.rect, &port.rect)
                        && !inside(&p.rect, &port.rect)
                        && !matches!(
                            p.material,
                            Material::Plate | Material::Steel | Material::BackPlate | Material::Recess
                        )
                });
                assert!(hidden.is_none(), "{what} {side}: {hidden:?} is drawn on port {i}");
                if let Some(label) = &full.label {
                    assert!(!overlap(label, &port.rect), "{what} {side}: the name runs over port {i}");
                }
            }
            for rect in
                full.parts.iter().map(|p| &p.rect).chain(full.leds.iter().map(|l| &l.rect)).chain(&full.label)
            {
                assert!(inside(&whole, rect), "{what} {side}: {rect:?} is outside {whole:?}");
                assert!(rect.width.is_finite() && rect.height > 0.);
            }
            let low = face(device, side, Detail::Low);
            assert!(low.parts.len() <= 8, "{what} {side}: {} parts in low detail", low.parts.len());
            assert!(low.ports.is_empty() && low.leds.is_empty());
            assert!(low.parts.iter().all(|p| inside(&whole, &p.rect)));
            assert_eq!((low.width, low.height), (full.width, full.height));
        }
    }

    #[test]
    fn every_kind_of_gear_draws_cleanly_front_and_rear() {
        for gear in &GEAR {
            let device = gear.device(gear.base_name(), "l".into());
            check(&device, gear.key);
            // As older versions made it: a list of ports without parts, here at the back.
            let mut reversed = device.clone();
            reversed.parts.clear();
            reversed.interfaces.truncate(gear.ports);
            for port in &mut reversed.interfaces {
                (port.side, port.part_id) = (Some(nexmap_model::Face::Rear), None);
            }
            check(&reversed, gear.key);
            if !gear.rail {
                for bay in [Bay::Left, Bay::Right] {
                    check(&Device { bay: Some(bay), ..device.clone() }, gear.key);
                }
            }
        }
    }

    #[test]
    fn any_port_count_and_height_draws_cleanly() {
        for device_type in [Switch, Router, Firewall, Server, Storage, Ups, PatchPanel, Generic, EndUser] {
            for name in ["unit", "gpu", "tape", "blade", "psu", "kvm", "brush", "shelf", "cm-1"] {
                for span in [1, 2, 4, 6, 42] {
                    for ports in [0, 1, 5, 24, 49, 130] {
                        let mut d = with_ports(racked("d", device_type.clone(), 1, span), ports);
                        d.name = name.into();
                        let what = format!("{device_type} {name} {span}U {ports} ports");
                        check(&d, &what);
                        check(&Device { mount: Some(Mount::Rail), ..d }, &what);
                    }
                }
            }
        }
    }

    #[test]
    fn every_look_draws_cleanly_at_any_height_and_port_count() {
        for device_type in nexmap_model::DeviceType::ALL {
            for look in device_type.looks().iter().chain(device_type.rack_looks()) {
                for span in [1, 2, 3, 7, 13, 42] {
                    for ports in [0, 1, 8, 48, 288] {
                        let mut d = with_ports(racked("d", device_type.clone(), 1, span), ports);
                        d.look = Some(look.key.into());
                        let what = format!("{device_type} {} {span}U {ports} ports", look.key);
                        check(&d, &what);
                        check(&Device { bay: Some(Bay::Left), ..d }, &what);
                    }
                }
            }
        }
    }

    #[test]
    fn a_damaged_file_cannot_make_a_face_without_end() {
        for span in [i32::MIN, 0, i32::MAX] {
            for mount in [Mount::Rack, Mount::Rail] {
                let d = with_ports(racked("d", Switch, 1, span), 3000);
                let d = Device { mount: Some(mount), ..d };
                assert_eq!(face(&d, Side::Front, Detail::Full).ports.len(), MAX_PORTS);
                face(&d, Side::Rear, Detail::Full);
            }
        }
    }

    #[test]
    fn a_24_port_panel_is_one_row_at_real_size_and_a_48_port_panel_two() {
        let rows = |key: &str| {
            let f = face(
                &crate::catalogue::gear(key).unwrap().device("p", "l".into()),
                Side::Front,
                Detail::Full,
            );
            let mut ys: Vec<i64> = f.ports.iter().map(|p| p.rect.y.round() as i64).collect();
            ys.dedup();
            (ys.len(), f.ports[0].rect.width)
        };
        assert_eq!(rows("patch-24"), (1, 14.6));
        assert_eq!(rows("patch-48").0, 2);
        assert!(rows("patch-48").1 > 14.);
        assert!(
            face(
                &crate::catalogue::gear("sw-48").unwrap().device("s", "l".into()),
                Side::Front,
                Detail::Full
            )
            .ports
            .iter()
            .all(|p| p.rect.width > 13.)
        );
    }

    #[test]
    fn a_strip_has_its_first_outlet_at_the_top() {
        let f = face(&strip("p", nexmap_model::PowerFeed::A, 24, 42), Side::Front, Detail::Full);
        assert!(f.ports.is_sorted_by(|a, b| a.rect.y < b.rect.y && a.rect.x == b.rect.x));
        assert_eq!(f.port_at(f.ports[3].centre()).unwrap().id, "p-o4".into());
        assert!(f.port_at(Point { x: -1., y: 0. }).is_none());
    }

    #[test]
    fn a_port_is_drawn_as_the_socket_it_is() {
        let socket = |device_type, name: &str, kind: Option<&str>, speed: Option<&str>| {
            let p = Interface {
                name: name.into(),
                kind: kind.map(Into::into),
                speed: speed.map(Into::into),
                ..port("p")
            };
            Socket::of(&device("d", device_type), &p)
        };
        assert_eq!(socket(Switch, "Gi1/0/1", None, None), Socket::Copper);
        assert_eq!(socket(Switch, "tty1", None, None), Socket::Copper);
        assert_eq!(socket(Switch, "Te1/1", None, None), Socket::Cage);
        assert_eq!(socket(Switch, "Te1/1", Some("RJ45"), None), Socket::Copper);
        assert_eq!(socket(Switch, "xe-0/0/1", None, None), Socket::Cage);
        assert_eq!(socket(Switch, "Hu1/0/1", None, None), Socket::WideCage);
        assert_eq!(socket(Switch, "p1", None, Some("25 Gbps")), Socket::Cage);
        assert_eq!(socket(Server, "nic0", Some("QSFP28"), None), Socket::WideCage);
        assert_eq!(socket(PatchPanel, "7", None, None), Socket::Keystone);
        assert_eq!(socket(PatchPanel, "LC1", None, None), Socket::Fibre);
        assert_eq!(socket(PatchPanel, "1", Some("LC/UPC"), None), Socket::Fibre);
        assert_eq!(socket(Ups, "C19-1", Some("C13"), None), Socket::C19);
        assert_eq!(socket(Ups, "é", None, None), Socket::C13);
        assert_eq!(socket(Switch, "日本g", Some("gg"), Some("10日g")), Socket::Copper);
    }

    #[test]
    fn a_unit_mounted_at_the_rear_shows_its_back_to_the_front() {
        let mut d = with_ports(racked("d", Switch, 1, 1), 2);
        d.side = Some(nexmap_model::Face::Rear);
        assert_eq!(face_seen(&d, Side::Rear, Detail::Full).unwrap().ports.len(), 2);
        assert!(face_seen(&d, Side::Front, Detail::Full).unwrap().ports.is_empty());
        assert_eq!(port_side(&d, &d.interfaces[0]), Side::Rear);
        let blank = Device { device_type: DeviceType::Generic, interfaces: Vec::new(), ..d };
        assert!(face_seen(&blank, Side::Front, Detail::Full).is_none(), "it does not reach the other side");
    }

    #[test]
    fn a_panel_from_behind_is_its_front_the_other_way_round() {
        let mut d = Device { device_type: PatchPanel, ..with_ports(racked("d", Switch, 1, 1), 24) };
        let bare = face_seen(&d, Side::Rear, Detail::Full).unwrap();
        assert!(bare.ports.is_empty() && bare.parts.len() > 24, "the ends of its jacks");
        crate::trace::wire_panel(&mut d);
        let [front, back] = [Side::Front, Side::Rear].map(|s| face_seen(&d, s, Detail::Full).unwrap());
        assert_eq!((front.ports.len(), back.ports.len()), (24, 24));
        for jack in &front.ports {
            let through = d.interface(jack.id.as_str()).unwrap().through_to.clone().unwrap();
            let behind = back.ports.iter().find(|p| p.id == through).unwrap();
            let (a, b) = (jack.centre(), behind.centre());
            assert!((a.x + b.x - front.width).abs() < 0.01 && (a.y - b.y).abs() < 0.01);
        }
        // Made of blocks it looks the same, and in the editor each block is where it was put.
        let mut built = d.clone();
        parts::adopt(&mut built);
        let same = |(a, b): (&Port, &Port)| a.id == b.id && (a.rect.x - b.rect.x).abs() < 0.1;
        assert!(face(&built, Side::Rear, Detail::Full).ports.iter().zip(&back.ports).all(same));
        let fans = |f: Faceplate| f.parts.iter().filter(|p| p.material == Material::Fan).count();
        assert_eq!(fans(face_as_built(&built, Side::Rear)), 0, "a panel has no fans");
        // A port at the back that belongs to no jack: they are set out as they are.
        d.interfaces.push(Interface { side: Some(nexmap_model::Face::Rear), ..Interface::new("X") });
        assert_eq!(face(&d, Side::Rear, Detail::Full).ports.len(), 25);
    }

    #[test]
    fn detail_does_not_flicker_at_the_limit() {
        let mut detail = Detail::Full;
        for zoom in [10., 9.1, 8.9, 9.1, 11.9] {
            detail = detail.for_zoom(zoom);
        }
        assert_eq!(detail, Detail::Low);
        assert_eq!(detail.for_zoom(12.), Detail::Full);
    }

    /// In two rows the latches are on the outer sides, and the contacts in between.
    #[test]
    fn jacks_in_two_rows_stand_foot_to_foot() {
        let contact = |p: &Port| p.parts()[2].rect.center().y - p.rect.center().y;
        let full = face(&with_ports(racked("sw", Switch, 1, 1), 48), Side::Front, Detail::Full);
        let middle = full.ports.iter().map(|p| p.rect.y).sum::<f64>() / 48.;
        for port in &full.ports {
            assert_eq!(port.latch_up, port.rect.y < middle);
            assert_eq!(contact(port) > 0., port.latch_up);
        }
        let single = face(&with_ports(racked("sw", Switch, 1, 1), 4), Side::Front, Detail::Full);
        assert!(single.ports.iter().all(|p| !p.latch_up && contact(p) < 0.));
    }
}
