//! The forms each type of device comes in.
//!
//! A look changes how a device is drawn and nothing else. The document stores its
//! key in [`Device::look`], or nothing for the usual one, so files from before
//! looks need no change and versions from before looks keep the field unread.

use crate::{Device, DeviceType, Mount};

/// One form a type of device comes in, such as a dome among the cameras.
#[derive(Debug, PartialEq, Eq)]
pub struct Look {
    /// The word stored in files.
    pub key: &'static str,
    pub label: &'static str,
    /// Other words people look for it by, in lower case.
    pub also: &'static str,
    /// How many ports one like this usually has. 0 where that says nothing.
    pub ports: usize,
    /// How many rack units it usually takes. 0 when it is not made for a rack.
    pub units: i32,
}

const fn look(key: &'static str, label: &'static str, also: &'static str) -> Look {
    Look { key, label, also, ports: 0, units: 0 }
}

const fn sized(key: &'static str, label: &'static str, also: &'static str, ports: usize, units: i32) -> Look {
    Look { key, label, also, ports, units }
}

impl DeviceType {
    /// The looks to choose from, the usual one first. A type with one form, or one
    /// this version does not know, has none.
    pub fn looks(&self) -> &'static [Look] {
        match self {
            Self::Router => {
                &const {
                    [
                        look("wifi", "Wi-Fi router", "wireless aerials home"),
                        sized("rack", "Rack router", "1u branch", 8, 1),
                        sized("chassis", "Chassis", "modular core carrier", 0, 10),
                        sized("desktop", "Small, wired", "soho office desktop", 5, 0),
                        sized("rail", "Rail-mount", "industrial din", 4, 0),
                        look("virtual", "Virtual", "software vrouter"),
                    ]
                }
            }
            Self::Switch => {
                &const {
                    [
                        sized("rack-24", "24-port", "24 1u access", 24, 1),
                        sized("desktop", "Small desktop", "8-port unmanaged soho", 8, 0),
                        sized("rack-48", "48-port", "48 1u access", 48, 1),
                        sized("fibre", "Fibre, 32-port", "fiber sfp qsfp spine leaf optical", 32, 1),
                        sized("stack", "Stack", "stacked", 0, 3),
                        sized("chassis", "Chassis", "modular core", 0, 10),
                        sized("rail", "Rail-mount", "industrial din", 8, 0),
                    ]
                }
            }
            Self::Firewall => {
                &const {
                    [
                        look("wall", "Brick wall", ""),
                        sized("desktop", "Small desktop", "soho branch", 5, 0),
                        sized("rack", "Rack firewall", "1u", 10, 1),
                        sized("chassis", "Large, 3U", "modular chassis data centre", 18, 3),
                        look("virtual", "Virtual", "software"),
                    ]
                }
            }
            Self::AccessPoint => {
                &const {
                    [
                        look("ceiling", "Ceiling", "indoor"),
                        look("wall", "Wall plate", "in-wall room hotel"),
                        look("outdoor", "Outdoor", "pole weatherproof"),
                        look("omni", "Outside aerials", "omni antennas external"),
                        look("sector", "Directional panel", "sector antenna"),
                        look("mesh", "Mesh unit", "home satellite repeater extender"),
                    ]
                }
            }
            Self::WirelessController => {
                &const {
                    [
                        sized("rack", "Rack controller", "1u appliance", 8, 1),
                        sized("desktop", "Small desktop", "branch", 4, 0),
                        look("virtual", "Virtual", "software cloud"),
                    ]
                }
            }
            Self::Server => {
                &const {
                    [
                        look("group", "Rack servers", "stack several"),
                        sized("tower", "Tower", "office pedestal", 2, 0),
                        sized("rack-1u", "1U", "pizza box", 2, 1),
                        sized("rack-2u", "2U", "", 2, 2),
                        sized("gpu", "GPU, 4U", "ai compute graphics accelerator", 4, 4),
                        sized("blade", "Blade chassis", "blades enclosure", 0, 6),
                        sized("mini", "Mini", "nuc edge small", 1, 0),
                    ]
                }
            }
            Self::Storage => {
                &const {
                    [
                        sized("shelf", "Storage shelf", "drives", 2, 4),
                        sized("flash", "Flash array, 2U", "ssd nvme all-flash", 4, 2),
                        sized("top-loading", "Top-loading, 4U", "jbod dense drawer", 2, 4),
                        sized("tape", "Tape library", "lto backup autoloader", 1, 4),
                        sized("cabinet", "Storage cabinet", "san array enterprise", 0, 0),
                    ]
                }
            }
            Self::LoadBalancer => {
                &const {
                    [
                        sized("appliance", "Classic", "", 0, 0),
                        sized("rack", "Rack unit", "1u adc", 6, 1),
                        look("virtual", "Virtual", "software adc"),
                    ]
                }
            }
            Self::EndUser => {
                &const {
                    [
                        look("desktop", "Screen and keys", "desktop"),
                        look("tower", "With a tower", "gaming case"),
                        look("all-in-one", "All-in-one", "integrated"),
                        look("two-screens", "Two screens", "dual monitor workstation"),
                        look("thin", "Thin client", "vdi terminal"),
                    ]
                }
            }
            Self::Printer => {
                &const {
                    [
                        look("desktop", "Desktop", "laser inkjet"),
                        look("office", "Office copier", "multifunction mfp scanner floor"),
                        look("plotter", "Large format", "plotter wide"),
                        look("label", "Label printer", "barcode receipt thermal"),
                    ]
                }
            }
            Self::Iot => {
                &const {
                    [
                        look("board", "Board", "chip module"),
                        look("hub", "Hub", "zigbee bridge matter"),
                        look("plug", "Smart plug", "socket outlet"),
                        look("tag", "Tag or beacon", "tracker bluetooth button"),
                    ]
                }
            }
            Self::Isp => {
                &const {
                    [
                        look("tower", "Radio tower", "mast"),
                        look("exchange", "Exchange", "central office building pop"),
                        look("cabinet", "Street cabinet", "roadside dslam"),
                    ]
                }
            }
            Self::Cloud => {
                &const {
                    [
                        look("cloud", "Cloud", "public"),
                        look("internet", "Internet", "globe world www"),
                        look("private", "Private cloud", "lock on-premises"),
                    ]
                }
            }
            Self::Vm => {
                &const {
                    [
                        look("single", "One machine", ""),
                        look("desktop", "Virtual desktop", "vdi"),
                        look("group", "Several machines", "cluster pool"),
                    ]
                }
            }
            Self::Container => {
                &const {
                    [
                        look("single", "One container", "docker"),
                        look("group", "Several containers", "stack compose pod"),
                    ]
                }
            }
            Self::Rack => {
                &const {
                    [
                        look("cabinet", "Closed cabinet", "enclosure"),
                        look("two-post", "Open, two posts", "relay telecom"),
                        look("four-post", "Open, four posts", "frame"),
                        look("wall", "Wall cabinet", "small"),
                    ]
                }
            }
            Self::PatchPanel => {
                &const {
                    [
                        sized("copper-24", "24-port copper", "cat6 rj45", 24, 1),
                        sized("copper-48", "48-port copper", "cat6 rj45", 48, 2),
                        sized("fibre", "Fibre, 24 LC", "fiber optical enclosure odf", 24, 1),
                        sized("angled", "Angled", "24-port copper", 24, 1),
                        sized("wall-box", "Fibre wall box", "fiber splice termination", 12, 0),
                        sized("punch-down", "Punch-down block", "110 krone voice", 0, 0),
                    ]
                }
            }
            Self::Ups => {
                &const {
                    [
                        look("tower", "Tower", "office"),
                        sized("rack", "Rack, 2U", "rackmount", 0, 2),
                        look("block", "Desk block", "small home strip"),
                        look("cabinet", "Floor cabinet", "three-phase data centre large"),
                    ]
                }
            }
            Self::Camera => {
                &const {
                    [
                        look("bullet", "Bullet", "outdoor"),
                        look("dome", "Dome", "ceiling vandal"),
                        look("turret", "Turret", "eyeball"),
                        look("ptz", "Pan, tilt, zoom", "ptz moving"),
                        look("fisheye", "Fisheye", "360 panoramic"),
                    ]
                }
            }
            Self::Laptop => {
                &const {
                    [
                        look("laptop", "Laptop", ""),
                        look("convertible", "Two-in-one", "convertible tablet pen"),
                        look("rugged", "Rugged", "field toughened"),
                        look("docked", "In a dock", "docking station monitor"),
                    ]
                }
            }
            Self::IpPhone => {
                &const {
                    [
                        look("desk", "Desk phone", ""),
                        look("conference", "Conference phone", "meeting speakerphone"),
                        look("cordless", "Cordless", "dect handset wireless"),
                        look("video", "Video phone", "screen"),
                    ]
                }
            }
            Self::Mobile => {
                &const {
                    [
                        look("phone", "Phone", "smartphone"),
                        look("tablet", "Tablet", "ipad"),
                        look("scanner", "Handheld scanner", "barcode warehouse rugged"),
                    ]
                }
            }
            Self::Modem => {
                &const {
                    [
                        look("upright", "Upright", "cable dsl"),
                        look("flat", "Flat box", "cable dsl"),
                        look("stick", "USB stick", "dongle cellular 4g 5g lte"),
                    ]
                }
            }
            Self::Nas => {
                &const {
                    [
                        sized("four-bay", "Four bays", "4", 2, 0),
                        sized("two-bay", "Two bays", "2 home", 1, 0),
                        sized("eight-bay", "Eight bays", "8 large", 4, 0),
                        sized("rack", "Rack, 1U", "rackmount", 2, 1),
                    ]
                }
            }
            Self::VpnGateway => {
                &const {
                    [
                        look("tunnel", "Tunnel", "cloud"),
                        sized("concentrator", "VPN concentrator", "appliance remote access 1u", 6, 1),
                    ]
                }
            }
            Self::ManagedDb => {
                &const {
                    [
                        look("single", "One database", ""),
                        look("replicas", "With replicas", "cluster read copies"),
                    ]
                }
            }
            Self::SdwanEdge => {
                &const {
                    [
                        sized("desktop", "Small desktop", "branch", 5, 0),
                        sized("rack", "Rack unit", "1u hub", 10, 1),
                        look("virtual", "Virtual", "software cloud"),
                    ]
                }
            }
            Self::CellularRouter => {
                &const {
                    [
                        sized("desktop", "Desktop", "office backup", 4, 0),
                        sized("rugged", "Vehicle or machine", "rugged industrial bus", 1, 0),
                        sized("outdoor", "Outdoor", "pole cpe", 1, 0),
                    ]
                }
            }
            Self::MediaConverter => {
                &const {
                    [
                        sized("box", "Small box", "", 2, 0),
                        sized("rail", "Rail-mount", "industrial din", 2, 0),
                        sized("chassis", "Chassis", "rack cards", 0, 2),
                    ]
                }
            }
            Self::PoeInjector => {
                &const {
                    [sized("single", "Single port", "", 2, 0), sized("rack", "Midspan, 1U", "rack 24", 24, 1)]
                }
            }
            Self::NetworkTap => {
                &const {
                    [
                        sized("inline", "Inline tap", "", 4, 0),
                        sized("rack", "Packet broker", "rack aggregation 1u", 24, 1),
                    ]
                }
            }
            Self::KvmSwitch => {
                &const {
                    [
                        sized("desktop", "Desktop", "", 4, 0),
                        sized("drawer", "Console drawer", "rack screen keyboard 1u", 8, 1),
                    ]
                }
            }
            Self::TimeServer => {
                &const {
                    [
                        sized("rack", "Rack unit", "1u", 4, 1),
                        sized("aerial", "With an aerial", "gps gnss antenna", 4, 0),
                    ]
                }
            }
            Self::PhoneSystem => {
                &const {
                    [sized("rack", "Rack unit", "2u", 24, 2), sized("wall", "Wall box", "small office", 4, 0)]
                }
            }
            Self::SatelliteTerminal => {
                &const {
                    [
                        look("dish", "Dish", "vsat parabolic"),
                        look("flat", "Flat panel", "phased array leo"),
                        look("radome", "Dome", "ship marine vehicle"),
                    ]
                }
            }
            Self::MicrowaveLink => {
                &const {
                    [
                        look("drum", "Drum dish", "licensed backhaul"),
                        look("flat", "Flat radio", "ptp bridge outdoor"),
                        look("grid", "Grid dish", "long distance"),
                    ]
                }
            }
            Self::BaseStation => {
                &const {
                    [
                        look("mast", "Mast", "tower macro"),
                        look("small-cell", "Small cell", "street lamp micro"),
                        look("rooftop", "Rooftop", "building"),
                    ]
                }
            }
            Self::Dslam => {
                &const {
                    [
                        sized("chassis", "Chassis", "exchange", 48, 6),
                        look("cabinet", "Street cabinet", "roadside vdsl"),
                    ]
                }
            }
            Self::Olt => {
                &const { [sized("chassis", "Chassis", "exchange", 16, 6), sized("rack", "Compact, 1U", "", 16, 1)] }
            }
            Self::Ont => {
                &const {
                    [
                        look("wall", "Wall box", ""),
                        look("upright", "Upright", "desktop"),
                        look("module", "Pluggable module", "sfp gpon"),
                    ]
                }
            }
            Self::OpticalMux => {
                &const {
                    [
                        sized("chassis", "Chassis", "active roadm", 0, 3),
                        look("passive", "Passive", "cwdm filter"),
                    ]
                }
            }
            Self::IntrusionDetection => {
                &const { [look("appliance", "Appliance", ""), look("virtual", "Virtual", "software")] }
            }
            Self::AccessControl => {
                &const { [look("appliance", "Appliance", ""), look("virtual", "Virtual", "software")] }
            }
            Self::WebFirewall => {
                &const { [look("appliance", "Appliance", ""), look("virtual", "Virtual", "software cloud")] }
            }
            Self::PointOfSale => {
                &const {
                    [
                        look("till", "Till", "cash register drawer"),
                        look("tablet", "Tablet stand", ""),
                        look("kiosk", "Self-service kiosk", "checkout ordering"),
                        look("card", "Card terminal", "payment chip contactless"),
                    ]
                }
            }
            Self::DigitalSign => {
                &const {
                    [
                        look("totem", "Totem", "standing"),
                        look("wall", "Wall screen", "display"),
                        look("menu", "Menu boards", "restaurant hanging"),
                    ]
                }
            }
            Self::ConferenceUnit => {
                &const {
                    [
                        look("bar", "Video bar", "soundbar camera"),
                        look("cart", "Screen on a stand", "cart trolley"),
                        look("table", "Table microphone", "speaker"),
                    ]
                }
            }
            Self::Projector => {
                &const { [look("table", "On a table", "portable"), look("ceiling", "On the ceiling", "mounted")] }
            }
            Self::SetTopBox => {
                &const {
                    [
                        look("box", "Box and remote", "cable satellite"),
                        look("stick", "Streaming stick", "dongle hdmi"),
                    ]
                }
            }
            Self::MediaPlayer => {
                &const {
                    [
                        look("box", "Small box", "signage"),
                        sized("rack", "Rack unit", "receiver amplifier audio", 1, 2),
                    ]
                }
            }
            Self::Speaker => {
                &const {
                    [
                        look("ceiling", "Ceiling", "paging"),
                        look("horn", "Horn", "outdoor tannoy"),
                        look("column", "Column", "wall"),
                    ]
                }
            }
            Self::VideoRecorder => {
                &const { [sized("desktop", "Desktop", "", 4, 0), sized("rack", "Rack unit", "2u", 2, 2)] }
            }
            Self::Plc => {
                &const {
                    [
                        look("modular", "Modules on a rail", "rack din"),
                        look("compact", "Compact", "small din"),
                        look("panel", "With a screen", "hmi operator panel touch"),
                    ]
                }
            }
            Self::Machine => {
                &const {
                    [
                        look("robot", "Robot arm", ""),
                        look("tool", "Machine tool", "cnc mill lathe"),
                        look("vehicle", "Guided vehicle", "agv amr warehouse"),
                    ]
                }
            }
            Self::IotGateway => {
                &const {
                    [
                        sized("desktop", "Box with aerials", "", 2, 0),
                        sized("rail", "Rail-mount", "industrial din", 2, 0),
                        sized("outdoor", "Outdoor", "lorawan pole", 1, 0),
                    ]
                }
            }
            Self::Sensor => {
                &const {
                    [
                        look("climate", "Temperature", "humidity climate"),
                        look("motion", "Motion", "pir occupancy presence"),
                        look("contact", "Door contact", "window magnet"),
                        look("probe", "Probe on a lead", "leak water cable"),
                        look("smoke", "Smoke alarm", "fire detector co2"),
                    ]
                }
            }
            Self::Meter => {
                &const {
                    [
                        look("wall", "Wall meter", "electricity utility"),
                        look("rail", "Rail-mount", "din submeter"),
                    ]
                }
            }
            Self::EvCharger => {
                &const { [look("wall", "Wall box", "home"), look("post", "Post", "car park pedestal")] }
            }
            Self::DoorController => {
                &const {
                    [
                        look("panel", "Control panel", "access"),
                        look("reader", "Card reader", "badge rfid"),
                        look("keypad", "Keypad", "pin code"),
                        look("lock", "Smart lock", "handle"),
                    ]
                }
            }
            Self::Intercom => {
                &const {
                    [
                        look("door", "Door station", "audio"),
                        look("video", "Video door station", "camera"),
                        look("indoor", "Indoor screen", "monitor"),
                    ]
                }
            }
            Self::SmartSpeaker => {
                &const {
                    [
                        look("round", "Round", "puck"),
                        look("tall", "Tall", "cylinder"),
                        look("display", "With a screen", "smart display"),
                    ]
                }
            }
            Self::Thermostat => {
                &const {
                    [
                        look("round", "Round", "dial"),
                        look("square", "Square", ""),
                        look("valve", "Radiator valve", "trv"),
                    ]
                }
            }
            Self::Doorbell => {
                &const { [look("slim", "Slim", "video"), look("wide", "Wide", "video battery")] }
            }
            Self::Light => {
                &const {
                    [
                        look("bulb", "Bulb", "lamp"),
                        look("panel", "Ceiling panel", "office led"),
                        look("street", "Street light", "lamp post"),
                        look("switch", "Wall switch", "dimmer"),
                    ]
                }
            }
            Self::GameConsole => {
                &const {
                    [
                        look("upright", "Upright", ""),
                        look("flat", "Flat", "classic"),
                        look("handheld", "Handheld", "portable"),
                    ]
                }
            }
            Self::Wearable => {
                &const {
                    [
                        look("watch", "Watch", "smartwatch"),
                        look("band", "Band", "fitness tracker"),
                        look("headset", "Headset", "vr ar glasses goggles"),
                    ]
                }
            }
            Self::Appliance => {
                &const {
                    [
                        look("washer", "Washing machine", "dryer laundry"),
                        look("fridge", "Fridge", "freezer kitchen"),
                        look("vacuum", "Robot vacuum", "cleaner"),
                    ]
                }
            }
            Self::Generic => {
                &const {
                    [
                        look("box", "Box", ""),
                        sized("rack", "Rack unit", "1u", 0, 1),
                        look("wall", "Wall box", "enclosure"),
                    ]
                }
            }
            _ => &[],
        }
    }

    /// Looks that only mean something on the front of a rack. The network diagram
    /// draws most of these as the type's usual one.
    pub fn rack_looks(&self) -> &'static [Look] {
        match self {
            Self::Generic => {
                &const {
                    [
                        look("blank", "Blanking panel", ""),
                        look("vented", "Vented panel", ""),
                        look("brush", "Brush panel", ""),
                        look("shelf", "Shelf", ""),
                        look("drawer", "Storage drawer", ""),
                        look("fans", "Fan tray", ""),
                        look("rings", "Cable rings", ""),
                        look("duct", "Finger duct", ""),
                        look("lacing", "Lacing bar", ""),
                        look("slack", "Fibre slack tray", ""),
                        look("earth", "Earth bar", ""),
                    ]
                }
            }
            Self::Ups => {
                &const {
                    [
                        look("strip", "Power strip", "pdu"),
                        look("transfer", "Transfer switch", "ats"),
                        look("battery", "Battery pack", ""),
                        look("rectifier", "Rectifier shelf", "dc"),
                        look("breakers", "Breaker panel", "dc fuse"),
                    ]
                }
            }
            Self::PatchPanel => {
                &const {
                    [
                        look("cassette", "Fibre cassettes", "mpo"),
                        look("coax", "Coax panel", "bnc"),
                        look("voice", "Voice panel", "telephone"),
                        look("keystone", "Keystone frame", ""),
                    ]
                }
            }
            Self::Server => &const { [look("multi-node", "Four in one, 2U", "dense nodes")] },
            Self::EndUser => &const { [look("rack-screen", "Rack screen", "monitor")] },
            _ => &[],
        }
    }

    /// The looks to choose from away from a rack too. A power strip and a transfer switch are found
    /// there as well.
    pub fn loose_looks(&self) -> impl Iterator<Item = &'static Look> {
        self.looks().iter().chain(self.rack_looks().iter().filter(|l| l.is_no_ups()))
    }

    /// The look with this key, if this version knows it.
    pub fn look(&self, key: &str) -> Option<&'static Look> {
        self.looks().iter().chain(self.rack_looks()).find(|look| look.key == key)
    }

    /// The look a cell such as `Dome`, `dome` or `48-port` names.
    pub fn look_named(&self, text: &str) -> Option<&'static Look> {
        let plain = |text: &str| -> String {
            text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
        };
        let wanted = plain(text);
        let looks = || self.looks().iter().chain(self.rack_looks()).filter(|_| !wanted.is_empty());
        looks().find(|l| plain(l.key) == wanted).or_else(|| looks().find(|l| plain(l.label) == wanted))
    }
}

impl Look {
    /// A power strip or a transfer switch, which files keep as a UPS.
    pub fn is_no_ups(&self) -> bool {
        matches!(self.key, "strip" | "transfer")
    }
}

impl Device {
    /// The word for the look it is drawn in. A UPS on a rail of a rack is a power strip.
    pub fn drawn_look(&self) -> Option<&str> {
        let is_strip = self.device_type == DeviceType::Ups && self.mount == Some(Mount::Rail);
        self.look.as_deref().or(is_strip.then_some("strip"))
    }

    /// Its look, when it is one that this version knows and not the usual one.
    pub fn known_look(&self) -> Option<&'static Look> {
        self.device_type.look(self.look_word()?)
    }

    /// The word for its look, or nothing when it looks as usual.
    pub fn look_word(&self) -> Option<&str> {
        let usual = self.device_type.looks().first().map(|usual| usual.key);
        self.look.as_deref().filter(|look| Some(*look) != usual)
    }

    /// The look it is drawn with: its own, or the usual one of its type.
    pub fn shown_look(&self) -> Option<&'static Look> {
        self.known_look().or_else(|| self.device_type.looks().first())
    }

    /// Gives it a look by its key. The usual one is stored as nothing, which is what
    /// it means. Ports, links and figures stay as they are.
    pub fn set_look(&mut self, key: &str) {
        let usual = self.device_type.looks().first().is_none_or(|usual| usual.key == key);
        self.look = (!key.is_empty() && !usual).then(|| key.to_owned());
    }

    /// Changes its type. A look stays when the new type has one of that name, since
    /// what stands on a wall as one thing stands there as another.
    pub fn set_type(&mut self, to: DeviceType) {
        if self.device_type == to {
            return;
        }
        self.device_type = to;
        if self.known_look().is_none() {
            self.look = None;
        }
    }

    /// What its look usually has and it has not got yet: ports, and a height in rack
    /// units. Nothing a person has set is ever part of this.
    pub fn look_offers(&self) -> (usize, Option<i32>) {
        let Some(look) = self.shown_look() else { return (0, None) };
        let ports = if self.interfaces.is_empty() { look.ports } else { 0 };
        (ports, (look.units > 0 && self.ru_span.is_none()).then_some(look.units))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn looks_have_their_own_keys_and_names() {
        for kind in DeviceType::ALL {
            assert_ne!(kind.looks().len(), 1, "{kind}: one look is no choice");
            let looks: Vec<&Look> = kind.looks().iter().chain(kind.rack_looks()).collect();
            assert_eq!(looks.iter().map(|l| l.key).collect::<HashSet<_>>().len(), looks.len(), "{kind}");
            assert_eq!(looks.iter().map(|l| l.label).collect::<HashSet<_>>().len(), looks.len(), "{kind}");
            for look in &looks {
                assert!(look.also.chars().all(|c| !c.is_uppercase()), "{kind} {}", look.key);
                assert_eq!(kind.look_named(look.label), Some(*look), "{kind}");
                assert_eq!(kind.look_named(&look.key.to_uppercase()), Some(*look), "{kind}");
            }
        }
        assert_eq!(DeviceType::Camera.look_named(""), None);
        assert_eq!(DeviceType::from("quantum-switch").looks(), &[]);
    }

    fn device(kind: DeviceType) -> Device {
        Device::new(kind, 0., 0., "l".into())
    }

    #[test]
    fn the_usual_look_is_stored_as_nothing() {
        let mut camera = device(DeviceType::Camera);
        camera.set_look("dome");
        assert_eq!(camera.look.as_deref(), Some("dome"));
        camera.set_look("bullet");
        assert_eq!(camera.look, None);
        assert_eq!(camera.shown_look().map(|l| l.key), Some("bullet"));
    }

    #[test]
    fn a_new_type_keeps_a_look_only_if_it_has_one_of_that_name() {
        let mut d = device(DeviceType::Router);
        d.set_look("virtual");
        d.set_type(DeviceType::Firewall);
        assert_eq!(d.look.as_deref(), Some("virtual"));
        d.set_type(DeviceType::Camera);
        assert_eq!(d.look, None);
        // Choosing the type it already has is no change at all.
        d.look = Some("from-the-future".into());
        d.set_type(DeviceType::Camera);
        assert_eq!(d.look.as_deref(), Some("from-the-future"));
    }

    #[test]
    fn a_look_offers_only_what_is_not_there() {
        let mut d = device(DeviceType::Switch);
        d.set_look("rack-48");
        assert_eq!(d.look_offers(), (48, Some(1)));
        d.interfaces.push(crate::Interface::new("eth0"));
        assert_eq!(d.look_offers(), (0, Some(1)));
        d.ru_span = Some(2);
        assert_eq!(d.look_offers(), (0, None));
        assert_eq!(device(DeviceType::Queue).look_offers(), (0, None));
    }
}
