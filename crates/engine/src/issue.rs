//! What validation and health report.

use nexmap_model::{Document, Id};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    /// Worth knowing, often fine.
    Info,
    /// Probably a mistake, or a risk worth a look.
    Warning,
    /// Definitely wrong.
    Error,
}

macro_rules! codes {
    ($($(#[$meta:meta])* $name:ident = $text:literal, $severity:ident, $several:literal;)*) => {
        /// Which check a finding came from. The text form is stable.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Code { $($(#[$meta])* $name,)* }

        impl Code {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$name => $text,)* }
            }

            pub fn severity(self) -> Severity {
                match self { $(Self::$name => Severity::$severity,)* }
            }

            /// All findings of this kind together, in words that hold for any number.
            pub fn several(self) -> &'static str {
                match self { $(Self::$name => $several,)* }
            }

            pub fn from_text(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$name),)* _ => None }
            }
        }
    };
}

codes! {
    DuplicateIp = "duplicate-ip", Error, "Addresses are used more than once";
    InvalidIp = "invalid-ip", Error, "Addresses are not valid";
    /// An address whose `/prefix` or address part is wrong.
    InvalidCidr = "invalid-cidr", Error, "Addresses with a prefix are not valid";
    IpOutsideSubnet = "ip-outside-subnet", Warning, "Addresses are in none of the subnets";

    InvalidSubnet = "invalid-subnet-cidr", Error, "Subnet ranges are not valid";
    OverlappingSubnet = "overlapping-subnet", Warning, "Subnets overlap";
    SubnetNoGateway = "subnet-no-gateway", Warning, "Subnets have no gateway";
    GatewayInvalid = "subnet-gateway-invalid", Error, "Gateways are not addresses";
    GatewayOutside = "subnet-gateway-outside", Warning, "Gateways are outside their subnets";
    GatewayUnusable = "subnet-gateway-unusable", Warning, "Gateways cannot be used";
    Ipv6Subnet = "ipv6-subnet-unsupported", Info, "IPv6 ranges are not checked";

    DuplicateVlan = "duplicate-vlan", Error, "VLANs are defined more than once";
    VlanRange = "invalid-vlan-range", Error, "VLAN numbers are out of range";
    TrunkWithoutVlans = "trunk-missing-vlan", Warning, "Trunks do not say which VLANs they carry";
    AccessWithSeveralVlans = "access-multi-vlan", Warning, "Access links carry several VLANs";

    MissingEndpoint = "missing-endpoint", Error, "Links have a loose end";
    /// Services keep data on a machine that is known by its address only.
    FoldersElsewhere = "folders-elsewhere", Warning, "Services use folders on machines that are not here";
    UnnamedDevice = "device-no-name", Warning, "Devices have no name";
    DuplicateName = "duplicate-name", Warning, "Devices share a name";
    DisconnectedDevice = "orphaned-device", Info, "Devices have no links";
    CabledNotDrawn = "cabled-no-logical-link", Info, "Devices are cabled but not on the diagram";
    MissingPort = "dangling-interface", Warning, "Links use ports that are gone";
    OverloadedPort = "oversubscribed-interface", Warning, "Ports have several links";
    PortMisfit = "port-misfit", Warning, "Ports are joined that do not fit";
    /// Two ports that are joined and take a module or a converter in between.
    PortBetween = "port-between", Info, "Ports need something in between";

    RackCollision = "rack-ru-collision", Error, "Gear overlaps in the racks";
    RackOverflow = "rack-ru-overflow", Warning, "Gear is outside its rack";
    RackTooDeep = "rack-depth-overflow", Warning, "Gear is too deep for its rack";
    RackDepthClash = "rack-depth-clash", Warning, "Gear back to back is too deep";
    PanelOverCapacity = "patch-panel-over-capacity", Warning, "Panels have too many ports";
    CouplingSelf = "port-coupling-self", Error, "Panel ports are wired to themselves";
    CouplingMissing = "port-coupling-missing", Error, "Panel ports are wired to ports that are gone";
    CouplingCrossDevice = "port-coupling-cross-device", Error, "Panel ports are wired to another device";
    CouplingOneSided = "port-coupling-asymmetric", Error, "Panel ports are wired one way only";

    LocationLoop = "location-cycle", Error, "Places are inside each other";
    LocationOrphan = "location-orphan-ref", Warning, "Places are in places that are gone";
    LocationDuplicate = "location-duplicate-sibling-code", Warning, "Places share a name";
    LocationNesting = "location-odd-nesting", Info, "Places are in an unusual order";
    LocationMissing = "location-missing-ref", Warning, "Places are gone that are still used";

    /// Overlaps were too many to list one by one.
    MoreFindings = "more-findings", Info, "There is more than is listed";

    SinglePointOfFailure = "spof", Warning, "Single points of failure";
    Fragmented = "fragmented-topology", Info, "The network is in separate pieces";
    ConflictingParallelLinks = "conflicting-parallel-links", Warning, "Port channels disagree";
    ScanDerived = "scan-derived-topology", Info, "Links were guessed from a scan";
}

/// One finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub code: Code,
    pub message: String,
    /// What the finding points at, for jumping to it. May be empty.
    pub objects: Vec<Id>,
    /// The canonical address, when the finding is about one.
    pub address: Option<String>,
    /// The port, when it is about one of several on the same device.
    pub port: Option<Id>,
}

impl Issue {
    pub(crate) fn new<'a>(
        code: Code,
        message: impl Into<String>,
        objects: impl IntoIterator<Item = &'a Id>,
    ) -> Self {
        let objects = objects.into_iter().cloned().collect();
        Self { code, message: message.into(), objects, address: None, port: None }
    }

    /// One with nothing but its code and what it is about, to see that every code has words.
    pub fn bare(code: Code, objects: Vec<Id>) -> Self {
        Self { code, message: String::new(), objects, address: None, port: None }
    }

    pub(crate) fn at(self, port: Option<&Id>) -> Self {
        Self { port: port.cloned(), ..self }
    }

    pub fn severity(&self) -> Severity {
        self.code.severity()
    }
}

/// How one finding is told from others with the same code.
enum Told {
    /// By the first thing it is about, and the port.
    First,
    /// By the address.
    Address,
    /// By whom it is about. One of them may have been put right already.
    All,
}

impl Code {
    /// The one code that stands for all that say another thing about the same trouble. A
    /// gateway that is missing, and then mistyped, has not been put right.
    fn trouble(self) -> Self {
        match self {
            Self::GatewayInvalid | Self::GatewayOutside | Self::GatewayUnusable => Self::SubnetNoGateway,
            Self::InvalidCidr => Self::InvalidIp,
            Self::CabledNotDrawn => Self::DisconnectedDevice,
            Self::CouplingMissing | Self::CouplingCrossDevice | Self::CouplingOneSided => Self::CouplingSelf,
            code => code,
        }
    }

    fn told(self) -> Told {
        match self {
            Self::DuplicateIp => Told::Address,
            Self::OverlappingSubnet
            | Self::RackCollision
            | Self::RackDepthClash
            | Self::DuplicateName
            | Self::DuplicateVlan
            | Self::LocationLoop
            | Self::LocationDuplicate
            | Self::ConflictingParallelLinks
            | Self::ScanDerived => Told::All,
            _ => Told::First,
        }
    }

    /// Whether that nothing of this kind was found in a design means that there is nothing.
    /// Some checks stop at a number, or have nothing to go by in some designs.
    pub fn is_settled(self, document: &Document, found: &[Issue]) -> bool {
        let count = |codes: &[Self]| found.iter().filter(|i| codes.contains(&i.code)).count();
        match self.trouble() {
            Self::OverlappingSubnet | Self::RackCollision | Self::RackDepthClash => {
                count(&[Self::MoreFindings]) == 0
            }
            Self::DisconnectedDevice => document.devices.len() > 1,
            Self::IpOutsideSubnet => document.subnets.len() > count(&[Self::InvalidSubnet, Self::Ipv6Subnet]),
            _ => true,
        }
    }

    /// What a finding of this kind is about, when that was deleted and somebody has to say
    /// whether the finding still matters. `None` where deleting is one way to put it right:
    /// links and cables.
    pub fn subject(self) -> Option<&'static str> {
        match self {
            Self::MissingEndpoint
            | Self::TrunkWithoutVlans
            | Self::AccessWithSeveralVlans
            | Self::PortMisfit
            | Self::PortBetween
            | Self::MissingPort
            | Self::ConflictingParallelLinks
            | Self::ScanDerived
            | Self::Fragmented
            | Self::MoreFindings => None,
            Self::InvalidSubnet
            | Self::OverlappingSubnet
            | Self::SubnetNoGateway
            | Self::GatewayInvalid
            | Self::GatewayOutside
            | Self::GatewayUnusable
            | Self::Ipv6Subnet => Some("subnet"),
            Self::DuplicateVlan | Self::VlanRange => Some("VLAN"),
            Self::LocationLoop | Self::LocationOrphan | Self::LocationDuplicate | Self::LocationNesting => {
                Some("place")
            }
            _ => Some("device"),
        }
    }
}

/// What stays the same about a finding while its words change, so that it can be known
/// again after an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub code: Code,
    /// The first of them. More than these add nothing.
    pub objects: Vec<Id>,
    pub port: Option<Id>,
    pub address: Option<String>,
}

impl Key {
    /// As many things as are worth remembering of one finding.
    const MOST: usize = 50;

    pub fn of(issue: &Issue) -> Self {
        Self {
            code: issue.code,
            objects: issue.objects.iter().take(Self::MOST).cloned().collect(),
            port: issue.port.clone(),
            address: issue.address.clone(),
        }
    }

    /// Words that any finding which is this one has in common with it, to look it up by.
    pub fn handles(&self) -> Vec<(Code, &str)> {
        let code = self.code.trouble();
        match self.code.told() {
            Told::First => vec![(code, self.objects.first().map_or("", Id::as_str))],
            Told::Address => vec![(code, self.address.as_deref().unwrap_or_default())],
            Told::All => self.objects.iter().map(|id| (code, id.as_str())).collect(),
        }
    }

    /// Whether all it is about has been deleted, and that needs a word from somebody.
    pub fn is_gone(&self, document: &Document) -> bool {
        let gone = |id: &Id| {
            let id = id.as_str();
            !(document.devices.contains(id)
                || document.subnets.contains(id)
                || document.vlans.contains(id)
                || document.locations.contains(id)
                || document.racks.contains(id))
        };
        let about = match self.code.told() {
            Told::First => &self.objects[..self.objects.len().min(1)],
            _ => &self.objects[..],
        };
        self.code.subject().is_some() && !about.is_empty() && about.iter().all(gone)
    }

    /// Whether a finding is the one this was made from, though it may say so in other words,
    /// or of fewer things.
    pub fn is(&self, issue: &Issue) -> bool {
        if self.code.trouble() != issue.code.trouble() {
            return false;
        }
        match self.code.told() {
            Told::First => self.objects.first() == issue.objects.first() && self.port == issue.port,
            Told::Address => self.address == issue.address,
            Told::All => {
                let shared = self.objects.iter().filter(|id| issue.objects.contains(id)).count();
                shared > 0 && (shared > 1 || shared == self.objects.len() || shared == issue.objects.len())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(code: Code, objects: &[&str]) -> Issue {
        Issue::new(code, "", &objects.iter().map(|id| Id::from(*id)).collect::<Vec<_>>())
    }

    #[test]
    fn a_finding_is_known_again_when_some_of_it_is_put_right() {
        let three = Key::of(&issue(Code::DuplicateName, &["a", "b", "c"]));
        assert!(three.is(&issue(Code::DuplicateName, &["b", "c"])));
        assert!(!three.is(&issue(Code::DuplicateName, &["x", "y"])));
        assert!(!three.is(&issue(Code::DuplicateVlan, &["a", "b", "c"])));
        // Another pair with one of the two is another overlap.
        let pair = Key::of(&issue(Code::OverlappingSubnet, &["a", "b"]));
        assert!(pair.is(&issue(Code::OverlappingSubnet, &["b", "a"])));
        assert!(!pair.is(&issue(Code::OverlappingSubnet, &["a", "c"])));
    }

    #[test]
    fn a_mistyped_gateway_does_not_put_a_missing_one_right() {
        let missing = Key::of(&issue(Code::SubnetNoGateway, &["s"]));
        assert!(missing.is(&issue(Code::GatewayInvalid, &["s"])));
        assert!(!missing.is(&issue(Code::GatewayInvalid, &["t"])));
        assert!(!missing.is(&issue(Code::InvalidSubnet, &["s"])));
    }

    #[test]
    fn an_address_and_a_port_tell_findings_of_one_device_apart() {
        let at =
            |address: &str| Issue { address: Some(address.into()), ..issue(Code::DuplicateIp, &["a", "b"]) };
        assert!(Key::of(&at("192.0.2.1")).is(&at("192.0.2.1")));
        assert!(!Key::of(&at("192.0.2.1")).is(&at("192.0.2.2")));
        let port = |port: &str| issue(Code::OverloadedPort, &["a"]).at(Some(&port.into()));
        assert!(!Key::of(&port("1")).is(&port("2")));
    }

    #[test]
    fn a_finding_can_be_looked_up_by_what_it_has_in_common_with_itself() {
        for (before, after) in [
            (issue(Code::DuplicateName, &["a", "b", "c"]), issue(Code::DuplicateName, &["b", "c"])),
            (issue(Code::SubnetNoGateway, &["s"]), issue(Code::GatewayOutside, &["s"])),
            (issue(Code::Fragmented, &[]), issue(Code::Fragmented, &[])),
        ] {
            let (before, after) = (Key::of(&before), Key::of(&after));
            assert!(before.handles().iter().any(|handle| after.handles().contains(handle)));
        }
    }

    #[test]
    fn a_check_that_did_not_look_has_not_found_nothing() {
        let mut document = Document::new("Office");
        assert!(!Code::DisconnectedDevice.is_settled(&document, &[]));
        assert!(!Code::IpOutsideSubnet.is_settled(&document, &[]));
        assert!(Code::DuplicateIp.is_settled(&document, &[]));
        assert!(Code::OverlappingSubnet.is_settled(&document, &[]));
        assert!(!Code::OverlappingSubnet.is_settled(&document, &[issue(Code::MoreFindings, &[])]));
        document.subnets.insert(nexmap_model::Subnet::new("10.0.0.0/33"));
        assert!(!Code::IpOutsideSubnet.is_settled(&document, &[issue(Code::InvalidSubnet, &["s"])]));
        assert!(Code::IpOutsideSubnet.is_settled(&document, &[]));
    }

    #[test]
    fn a_deleted_device_is_gone_and_a_deleted_link_is_one_way_to_put_it_right() {
        let document = Document::new("Office");
        assert!(Key::of(&issue(Code::DisconnectedDevice, &["d"])).is_gone(&document));
        assert!(!Key::of(&issue(Code::MissingEndpoint, &["l"])).is_gone(&document));
        assert!(!Key::of(&issue(Code::Fragmented, &[])).is_gone(&document));
    }

    #[test]
    fn every_code_can_be_found_by_its_text() {
        for code in Code::ALL {
            assert_eq!(Code::from_text(code.as_str()), Some(*code));
            assert!(!code.several().is_empty());
        }
        assert_eq!(Code::from_text("from-a-later-version"), None);
    }
}
