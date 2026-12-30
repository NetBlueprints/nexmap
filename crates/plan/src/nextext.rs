//! NexText: a network typed as plain lines.
//!
//! ```text
//! # Anything after a hash is a comment
//! router R1 vendor=Acme ip=192.0.2.1
//! switch "Access 1"
//! R1 - "Access 1" vlan=10
//! R1 -> R2                      # an arrow at the far end
//! subnet 192.0.2.0/24 name=Office gateway=192.0.2.1
//! vlan 10 name=Users
//! ```
//!
//! [`serialise`] and [`parse`] share one grammar, so any text the app can hold
//! survives the trip: quoted text may contain `\"`, `\\`, `\n`, `\t` and `\r`.
//!
//! A device's first word is its handle: what links refer to, and how [`plan`] finds
//! it in the design. It is the device's name unless another has the same one; later
//! ones get `name~2`, with `name="…"` for what is shown.
//!
//! Applying text patches the design rather than replacing it. Everything the text
//! cannot say, such as positions, ports and rack slots, stays as it was.

mod lexer;
mod plan;
mod write;

use std::collections::HashMap;

use nexmap_engine::{ip::Cidr, kinds::named_look};
use nexmap_model::{Arrow, DeviceType, LinkMode};

use lexer::{Token, scan};
pub use plan::{DeviceLoss, NexTextPlan, Update, apply, plan};
pub use write::{handles, quote, serialise};

/// The longest text read, in bytes.
pub const MAX_LENGTH: usize = 5_000_000;
/// The most problems listed before giving up on the rest.
const MAX_PROBLEMS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Something was read, but perhaps not as meant.
    Warning,
    /// The line was skipped.
    Error,
}

/// A problem in the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Counting from 1. 0 is the whole text.
    pub line: usize,
    /// In characters, counting from 1.
    pub column: Option<usize>,
    pub severity: Severity,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            0 => f.write_str(&self.message),
            line => write!(f, "Line {line}: {}", self.message),
        }
    }
}

/// A `key=value` list in the order written, a repeated key keeping its last value.
type Attributes = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceLine {
    pub handle: String,
    pub device_type: DeviceType,
    /// Only a link mentions it; no line declares it.
    pub implied: bool,
    attributes: Attributes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkLine {
    pub source: String,
    pub target: String,
    /// `None` for a plain dash.
    arrow: Option<Arrow>,
    attributes: Attributes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubnetLine {
    pub cidr: String,
    attributes: Attributes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VlanLine {
    pub vlan_id: i64,
    attributes: Attributes,
}

/// What a text says. Lines with errors are left out and listed in `problems`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub devices: Vec<DeviceLine>,
    pub links: Vec<LinkLine>,
    pub subnets: Vec<SubnetLine>,
    pub vlans: Vec<VlanLine>,
    pub problems: Vec<Problem>,
}

impl Parsed {
    /// Text with errors must not be applied: the skipped lines would read as deleted.
    pub fn has_errors(&self) -> bool {
        self.problems.iter().any(|p| p.severity == Severity::Error)
    }
}

fn find<'a>(attributes: &'a Attributes, key: &str) -> Option<&'a str> {
    attributes.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Every word accepted for a type. The first for each type is the one written.
const TYPES: &[(DeviceType, &str)] = &[
    (DeviceType::Router, "router r rtr"),
    (DeviceType::Switch, "switch sw"),
    (DeviceType::Firewall, "firewall fw"),
    (DeviceType::AccessPoint, "ap access-point accesspoint wifi"),
    (DeviceType::WirelessController, "wlc wireless-controller"),
    (DeviceType::Server, "server srv"),
    (DeviceType::Storage, "storage san"),
    (DeviceType::LoadBalancer, "lb load-balancer loadbalancer"),
    (DeviceType::EndUser, "pc host endpoint end-user user client"),
    (DeviceType::Printer, "printer"),
    (DeviceType::Iot, "iot"),
    (DeviceType::Isp, "isp wan internet"),
    (DeviceType::Cloud, "cloud"),
    (DeviceType::Vm, "vm"),
    (DeviceType::Container, "container docker"),
    (DeviceType::Rack, "rack"),
    (DeviceType::PatchPanel, "patch-panel patchpanel patch"),
    (DeviceType::Ups, "ups"),
    (DeviceType::Camera, "camera cam"),
    (DeviceType::Laptop, "laptop notebook"),
    (DeviceType::IpPhone, "phone ip-phone voip"),
    (DeviceType::Mobile, "mobile smartphone tablet"),
    (DeviceType::Modem, "modem cpe"),
    (DeviceType::Nas, "nas"),
    (DeviceType::Vpc, "vpc vnet"),
    (DeviceType::CloudSubnet, "cloud-subnet"),
    (DeviceType::InternetGateway, "igw internet-gateway"),
    (DeviceType::NatGateway, "nat nat-gateway"),
    (DeviceType::RouteTable, "route-table routetable"),
    (DeviceType::SecurityGroup, "sg security-group"),
    (DeviceType::VpnGateway, "vpn vpn-gateway"),
    (DeviceType::Kubernetes, "k8s kubernetes kube"),
    (DeviceType::ManagedDb, "db managed-db database"),
    (DeviceType::ObjectStorage, "s3 object-storage bucket"),
    (DeviceType::SdwanEdge, "sdwan sdwan-edge sd-wan"),
    (DeviceType::CellularRouter, "cellular cellular-router lte"),
    (DeviceType::MediaConverter, "media-converter converter"),
    (DeviceType::PoeInjector, "poe poe-injector"),
    (DeviceType::NetworkTap, "tap network-tap"),
    (DeviceType::KvmSwitch, "kvm kvm-switch"),
    (DeviceType::TimeServer, "ntp time-server"),
    (DeviceType::PhoneSystem, "pbx phone-system"),
    (DeviceType::SatelliteTerminal, "satellite satellite-terminal vsat"),
    (DeviceType::MicrowaveLink, "microwave microwave-link"),
    (DeviceType::BaseStation, "base-station cell-tower"),
    (DeviceType::Dslam, "dslam"),
    (DeviceType::Olt, "olt"),
    (DeviceType::Ont, "ont onu"),
    (DeviceType::OpticalMux, "wdm optical-mux dwdm cwdm"),
    (DeviceType::IntrusionDetection, "ids ips"),
    (DeviceType::AccessControl, "nac"),
    (DeviceType::WebFirewall, "waf"),
    (DeviceType::Proxy, "proxy"),
    (DeviceType::PointOfSale, "pos till"),
    (DeviceType::DigitalSign, "sign digital-sign signage"),
    (DeviceType::Tv, "tv television"),
    (DeviceType::ConferenceUnit, "conference conference-unit"),
    (DeviceType::Projector, "projector"),
    (DeviceType::SetTopBox, "set-top-box stb"),
    (DeviceType::MediaPlayer, "media-player player"),
    (DeviceType::Speaker, "speaker"),
    (DeviceType::VideoRecorder, "nvr video-recorder dvr"),
    (DeviceType::Plc, "plc"),
    (DeviceType::Machine, "machine robot"),
    (DeviceType::IotGateway, "iot-gateway"),
    (DeviceType::Sensor, "sensor"),
    (DeviceType::Meter, "meter"),
    (DeviceType::EvCharger, "ev-charger charger"),
    (DeviceType::DoorController, "door door-controller"),
    (DeviceType::Intercom, "intercom"),
    (DeviceType::SmartSpeaker, "smart-speaker"),
    (DeviceType::Thermostat, "thermostat"),
    (DeviceType::Doorbell, "doorbell"),
    (DeviceType::Light, "light lamp"),
    (DeviceType::GameConsole, "game-console console"),
    (DeviceType::Wearable, "wearable watch"),
    (DeviceType::Appliance, "appliance"),
    (DeviceType::WebApp, "web web-app website"),
    (DeviceType::ApiGateway, "api api-gateway"),
    (DeviceType::Serverless, "serverless function lambda"),
    (DeviceType::Queue, "queue"),
    (DeviceType::MessageBroker, "broker message-broker"),
    (DeviceType::Cache, "cache"),
    (DeviceType::Cdn, "cdn"),
    (DeviceType::Dns, "dns"),
    (DeviceType::Identity, "identity idp"),
    (DeviceType::SecretStore, "secrets secret-store vault"),
    (DeviceType::Monitoring, "monitoring monitor"),
    (DeviceType::MailServer, "mail mail-server email"),
    (DeviceType::Repository, "repo repository git"),
    (DeviceType::Generic, "node generic device"),
];

/// The words for a type of device, the usual one first.
pub fn type_words(device_type: &DeviceType) -> &'static str {
    TYPES.iter().find(|(t, _)| t == device_type).map_or("node", |(_, words)| words)
}

/// The details that can follow each kind of line, for telling people about them. Each
/// holds every spelling of one detail, the usual one first.
pub fn details() -> [(&'static str, &'static [&'static str]); 4] {
    [("device", DEVICE_KEYS), ("link", LINK_KEYS), ("subnet", SUBNET_KEYS), ("vlan", VLAN_KEYS)]
}

fn type_from_word(word: &str) -> Option<DeviceType> {
    let word = word.to_lowercase();
    TYPES.iter().find(|(_, words)| words.split(' ').any(|w| w == word)).map(|(t, _)| t.clone())
}

/// Spellings of each attribute, the written one first.
const DEVICE_KEYS: &[&str] =
    &["look", "vendor", "model", "role", "ip mgmt managementip", "location loc", "notes", "name", "fill"];
const LINK_KEYS: &[&str] = &["vlan", "bandwidth bw", "mode", "type", "native", "lacp", "circuit", "name"];
const SUBNET_KEYS: &[&str] = &["name", "gateway gw", "zone", "vlan"];
const VLAN_KEYS: &[&str] = &["name", "color colour", "zone"];

fn known_key(keys: &[&'static str], key: &str) -> Option<&'static str> {
    let words = keys.iter().find(|words| words.split(' ').any(|w| w == key))?;
    words.split(' ').next()
}

/// Reads text. Never fails: what cannot be read is described in `problems`.
pub fn parse(text: &str) -> Parsed {
    let mut parser = Parser::default();
    if text.len() > MAX_LENGTH {
        let message = format!(
            "This text is too long. NexText reads up to {} MB. Split it into smaller designs.",
            MAX_LENGTH / 1_000_000
        );
        parser.problem(0, None, Severity::Error, message);
        return parser.parsed;
    }
    for (i, line) in text.lines().enumerate() {
        parser.line = i + 1;
        if parser.parsed.problems.len() >= MAX_PROBLEMS {
            let message = format!("There are more than {MAX_PROBLEMS} problems. The rest was not read.");
            parser.problem(i + 1, None, Severity::Error, message);
            break;
        }
        match scan(line) {
            Ok(tokens) => parser.statement(&tokens),
            Err((column, message)) => parser.error(column, message),
        }
    }
    parser.parsed
}

#[derive(Default)]
struct Parser {
    parsed: Parsed,
    line: usize,
    /// Position in `parsed.devices`, and the line that declares it.
    declared: HashMap<String, (usize, usize)>,
}

impl Parser {
    fn problem(&mut self, line: usize, column: Option<usize>, severity: Severity, message: String) {
        self.parsed.problems.push(Problem { line, column, severity, message });
    }

    fn error(&mut self, column: usize, message: impl Into<String>) {
        self.problem(self.line, Some(column), Severity::Error, message.into());
    }

    fn warn(&mut self, column: usize, message: impl Into<String>) {
        self.problem(self.line, Some(column), Severity::Warning, message.into());
    }

    fn statement(&mut self, tokens: &[Token]) {
        let Some(first) = tokens.first() else { return };
        // Quoted text is always a name, never an operator or keyword.
        if let Some(at) = tokens.iter().position(|t| !t.quoted && is_operator(&t.text)) {
            return self.link(tokens, at);
        }
        let word = if first.quoted { String::new() } else { first.text.to_lowercase() };
        match word.as_str() {
            "subnet" => self.subnet(first, &tokens[1..]),
            "vlan" => self.vlan(first, &tokens[1..]),
            word => match type_from_word(word) {
                Some(device_type) => self.device(device_type, first, &tokens[1..]),
                None => self.error(
                    first.column,
                    format!("\"{}\" is not a device type. Try router, switch or server.", first.text),
                ),
            },
        }
    }

    fn device(&mut self, device_type: DeviceType, word: &Token, rest: &[Token]) {
        let Some((name, rest)) = rest.split_first() else {
            return self
                .error(word.column, format!("This device needs a name, such as \"{} A1\".", word.text));
        };
        let handle = &name.text;
        let known = self.declared.get(handle).copied();
        if let Some((_, line)) = known.filter(|(_, line)| *line > 0) {
            let message = format!(
                "\"{handle}\" is already on line {line}. Give each device its own first word, such as {} name={}.",
                quote(&format!("{handle}~2")),
                quote(handle)
            );
            return self.error(name.column, message);
        }
        let mut attributes = self.attributes(rest, DEVICE_KEYS, None);
        if let Some((_, look)) = attributes.iter_mut().find(|(k, v)| k == "look" && !v.is_empty()) {
            match device_type.look_named(look) {
                Some(known) => *look = known.key.to_owned(),
                None => {
                    let known: Vec<&str> = device_type.looks().iter().map(|l| l.key).take(4).collect();
                    let hint = match &known[..] {
                        [] => "This type has one look.".to_owned(),
                        [others @ .., last] => format!("Try {} or {last}.", others.join(", ")),
                    };
                    self.warn(
                        name.column,
                        format!(
                            "look=\"{look}\" is not a look NexMap knows, so it is drawn as usual. {hint}"
                        ),
                    );
                }
            }
        }
        // The word may say it too: a tablet is no phone.
        if find(&attributes, "look").is_none()
            && let Some((kind, Some(look))) = named_look(&word.text)
            && kind == device_type
        {
            attributes.push(("look".into(), look.key.into()));
        }
        let device = DeviceLine { handle: handle.clone(), device_type, implied: false, attributes };
        let at = match known {
            Some((at, _)) => {
                self.parsed.devices[at] = device;
                at
            }
            None => {
                self.parsed.devices.push(device);
                self.parsed.devices.len() - 1
            }
        };
        self.declared.insert(handle.clone(), (at, self.line));
    }

    fn link(&mut self, tokens: &[Token], at: usize) {
        let (1, [source, operator, target, rest @ ..]) = (at, tokens) else {
            return self.error(tokens[at].column, "Write a link as \"name - name\", with details after it.");
        };
        for end in [source, target] {
            if !end.quoted && is_keyword(&end.text) {
                let message =
                    format!("\"{0}\" is a keyword. Write \"{0}\" in quotes to use it as a name.", end.text);
                return self.error(end.column, message);
            }
        }
        // "A <- B" is "B -> A", said from the other side.
        let (source, target) = if operator.text == "<-" { (target, source) } else { (source, target) };
        for end in [source, target] {
            if !self.declared.contains_key(&end.text) {
                self.warn(
                    end.column,
                    format!("\"{}\" is not declared, so it is added as a plain node.", end.text),
                );
                self.declared.insert(end.text.clone(), (self.parsed.devices.len(), 0));
                self.parsed.devices.push(DeviceLine {
                    handle: end.text.clone(),
                    device_type: DeviceType::Generic,
                    implied: true,
                    attributes: Vec::new(),
                });
            }
        }
        let mut attributes = self.attributes(rest, LINK_KEYS, None);
        if let Some((_, mode)) = attributes.iter_mut().find(|(k, _)| k == "mode") {
            *mode = mode.to_lowercase();
            if !LinkMode::ALL.contains(&LinkMode::from(mode.as_str())) {
                let message = format!("mode=\"{mode}\" is not access or trunk, so it is left out.");
                attributes.retain(|(k, _)| k != "mode");
                self.warn(operator.column, message);
            }
        }
        let arrow = match operator.text.as_str() {
            "->" | "<-" => Some(Arrow::End),
            "<->" => Some(Arrow::Both),
            _ => None,
        };
        self.parsed.links.push(LinkLine {
            source: source.text.clone(),
            target: target.text.clone(),
            arrow,
            attributes,
        });
    }

    fn subnet(&mut self, word: &Token, rest: &[Token]) {
        let Some((cidr, rest)) = rest.split_first() else {
            return self.error(word.column, "This subnet needs a range, such as \"subnet 10.0.0.0/24\".");
        };
        if Cidr::parse(&cidr.text).is_none() {
            let message = format!("\"{}\" is not an address range. Write it like 10.0.0.0/24.", cidr.text);
            self.warn(cidr.column, message);
        }
        let mut attributes = self.attributes(rest, SUBNET_KEYS, Some("subnet"));
        attributes.retain(|(key, value)| {
            let fits = key != "vlan" || value.trim().parse::<i64>().is_ok();
            if !fits {
                let message = format!("vlan=\"{value}\" is not a number, so it is left out.");
                self.problem(self.line, None, Severity::Warning, message);
            }
            fits
        });
        self.parsed.subnets.push(SubnetLine { cidr: cidr.text.clone(), attributes });
    }

    fn vlan(&mut self, word: &Token, rest: &[Token]) {
        let number = rest.first().and_then(|t| t.text.trim().parse::<i64>().ok());
        let (Some(vlan_id), Some((id, rest))) = (number, rest.split_first()) else {
            let column = rest.first().unwrap_or(word).column;
            return self.error(column, "This VLAN needs a number, such as \"vlan 10 name=Users\".");
        };
        if !(1..=4094).contains(&vlan_id) {
            self.warn(id.column, format!("VLAN numbers go from 1 to 4094, not {vlan_id}."));
        }
        let attributes = self.attributes(rest, VLAN_KEYS, Some("VLAN"));
        self.parsed.vlans.push(VlanLine { vlan_id, attributes });
    }

    /// Collects `key=value` words under their written spelling. Keys that are not
    /// known are kept, except in a `strict` statement, which has nowhere to put them.
    fn attributes(&mut self, tokens: &[Token], keys: &[&'static str], strict: Option<&str>) -> Attributes {
        let mut out = Attributes::new();
        for token in tokens {
            // "vendor=Acme Systems", quoted as a whole, is common and clear enough.
            let pair = token.pair().filter(|(key, _)| !token.quoted || known_key(keys, key).is_some());
            let Some((key, value)) = pair else {
                self.warn(
                    token.column,
                    format!("\"{}\" is ignored. Details look like key=value.", token.text),
                );
                continue;
            };
            let key = match (known_key(keys, &key), strict) {
                (Some(known), _) => known.to_owned(),
                (None, None) => key,
                (None, Some(what)) => {
                    self.warn(token.column, format!("A {what} has no \"{key}\", so it is ignored."));
                    continue;
                }
            };
            out.retain(|(k, _)| *k != key);
            out.push((key, value));
        }
        out
    }
}

fn is_operator(word: &str) -> bool {
    matches!(word, "-" | "--" | "->" | "<->" | "<-")
}

fn is_keyword(word: &str) -> bool {
    word.eq_ignore_ascii_case("subnet") || word.eq_ignore_ascii_case("vlan")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(text: &str) -> Vec<(usize, Option<usize>, Severity)> {
        parse(text).problems.iter().map(|p| (p.line, p.column, p.severity)).collect()
    }

    fn device<'a>(p: &'a Parsed, handle: &str) -> &'a DeviceLine {
        p.devices.iter().find(|d| d.handle == handle).unwrap()
    }

    #[test]
    fn reads_every_kind_of_line() {
        let p = parse(
            "# A branch\n\nRTR R1 vendor=Acme mgmt=192.0.2.1 # edge\nsw \"Access 1\" loc=\"Row 2\"\n\
             R1 - \"Access 1\" bw=10G mode=Trunk vlan=10,20\nsubnet 192.0.2.0/24 gw=192.0.2.1 vlan=10\n\
             vlan 10 name=Users",
        );
        assert_eq!(p.problems, []);
        let r1 = device(&p, "R1");
        assert_eq!((&r1.device_type, find(&r1.attributes, "ip")), (&DeviceType::Router, Some("192.0.2.1")));
        assert_eq!(find(&device(&p, "Access 1").attributes, "location"), Some("Row 2"));
        let link = &p.links[0];
        assert_eq!(
            (find(&link.attributes, "bandwidth"), find(&link.attributes, "mode")),
            (Some("10G"), Some("trunk"))
        );
        assert_eq!(find(&p.subnets[0].attributes, "gateway"), Some("192.0.2.1"));
        assert_eq!((p.vlans[0].vlan_id, find(&p.vlans[0].attributes, "name")), (10, Some("Users")));
    }

    #[test]
    fn every_type_has_a_word_that_reads_back() {
        for device_type in DeviceType::ALL {
            let words = TYPES.iter().find(|(t, _)| t == device_type).unwrap().1;
            for word in words.split(' ') {
                assert_eq!(type_from_word(word).as_ref(), Some(device_type), "{word}");
            }
        }
    }

    #[test]
    fn links_can_come_before_the_devices_they_join() {
        let p = parse("A -> B\nserver B vendor=Acme\nC <-> A\nD <- A");
        assert_eq!(
            problems("A -> B\nserver B"),
            [(1, Some(1), Severity::Warning), (1, Some(6), Severity::Warning)]
        );
        assert_eq!((device(&p, "B").implied, device(&p, "A").implied), (false, true));
        let arrows: Vec<_> = p.links.iter().map(|l| (l.source.as_str(), l.arrow.clone())).collect();
        assert_eq!(arrows, [("A", Some(Arrow::End)), ("C", Some(Arrow::Both)), ("A", Some(Arrow::End))]);
    }

    #[test]
    fn mistakes_name_their_line_and_column_and_skip_only_that_line() {
        let text = "router R0\nrouter R1 notes=\"abc\nbanana X\nrouter\nR0 - \nvlan ten\nsubnet\nrouter R0\nrouter R2";
        let p = parse(text);
        assert_eq!(p.devices.iter().map(|d| d.handle.as_str()).collect::<Vec<_>>(), ["R0", "R2"]);
        let e = Severity::Error;
        assert_eq!(
            problems(text),
            [
                (2, Some(17), e),
                (3, Some(1), e),
                (4, Some(1), e),
                (5, Some(4), e),
                (6, Some(6), e),
                (7, Some(1), e),
                (8, Some(8), e),
            ]
        );
        assert_eq!(
            p.problems[6].to_string(),
            "Line 8: \"R0\" is already on line 1. Give each device its own first word, such as R0~2 name=R0."
        );
        assert!(p.has_errors());
    }

    #[test]
    fn doubtful_lines_are_read_with_a_warning() {
        let text = "router A stray \"loose words\"\nsubnet 10.0.0.0 vlan=ten colour=red\nvlan 5000\nA - A mode=routed";
        let p = parse(text);
        assert!(!p.has_errors());
        assert_eq!(p.problems.iter().map(|p| p.line).collect::<Vec<_>>(), [1, 1, 2, 2, 2, 3, 4]);
        assert_eq!((p.subnets[0].attributes.len(), p.links[0].attributes.len()), (0, 0));
    }

    #[test]
    fn quoted_text_is_never_an_operator_or_keyword() {
        let p = parse("node \"-\"\nnode \"->\"\n\"-\" -> \"->\"\n\"subnet\" - \"vlan\"");
        assert!(!p.has_errors());
        let handles: Vec<_> = p.devices.iter().map(|d| d.handle.as_str()).collect();
        assert_eq!(handles, ["-", "->", "subnet", "vlan"]);
        assert_eq!(problems("\"router\" R1")[0].2, Severity::Error);
        assert_eq!(problems("subnet - A")[0], (1, Some(1), Severity::Error));
        // Quoted as a whole, a known detail still counts; anything else does not.
        let p = parse("router R1 \"vendor=Acme Systems\" \"rack=Row 1\"");
        assert_eq!(find(&p.devices[0].attributes, "vendor"), Some("Acme Systems"));
        assert_eq!(p.problems.len(), 1);
    }

    #[test]
    fn hostile_text_is_bounded() {
        assert!(parse(&"x".repeat(MAX_LENGTH + 1)).has_errors());
        let p = parse(&"banana\n".repeat(100_000));
        assert_eq!(p.problems.len(), MAX_PROBLEMS + 1);
    }
}
