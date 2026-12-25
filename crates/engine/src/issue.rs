//! What validation and health report.

use nexmap_model::Id;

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
    ($($(#[$meta:meta])* $name:ident = $text:literal, $severity:ident;)*) => {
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
        }
    };
}

codes! {
    DuplicateIp = "duplicate-ip", Error;
    InvalidIp = "invalid-ip", Error;
    /// An address whose `/prefix` or address part is wrong.
    InvalidCidr = "invalid-cidr", Error;
    IpOutsideSubnet = "ip-outside-subnet", Warning;

    InvalidSubnet = "invalid-subnet-cidr", Error;
    OverlappingSubnet = "overlapping-subnet", Warning;
    SubnetNoGateway = "subnet-no-gateway", Warning;
    GatewayInvalid = "subnet-gateway-invalid", Error;
    GatewayOutside = "subnet-gateway-outside", Warning;
    GatewayUnusable = "subnet-gateway-unusable", Warning;
    Ipv6Subnet = "ipv6-subnet-unsupported", Info;

    DuplicateVlan = "duplicate-vlan", Error;
    VlanRange = "invalid-vlan-range", Error;
    TrunkWithoutVlans = "trunk-missing-vlan", Warning;
    AccessWithSeveralVlans = "access-multi-vlan", Warning;

    MissingEndpoint = "missing-endpoint", Error;
    UnnamedDevice = "device-no-name", Warning;
    DuplicateName = "duplicate-name", Warning;
    DisconnectedDevice = "orphaned-device", Info;
    CabledNotDrawn = "cabled-no-logical-link", Info;
    PassiveAssets = "passive-assets", Info;
    MissingPort = "dangling-interface", Warning;
    OverloadedPort = "oversubscribed-interface", Warning;
    PortMisfit = "port-misfit", Warning;
    /// Two ports that are joined and take a module or a converter in between.
    PortBetween = "port-between", Info;

    RackCollision = "rack-ru-collision", Error;
    RackOverflow = "rack-ru-overflow", Warning;
    RackTooDeep = "rack-depth-overflow", Warning;
    RackDepthClash = "rack-depth-clash", Warning;
    PanelOverCapacity = "patch-panel-over-capacity", Warning;
    CouplingSelf = "port-coupling-self", Error;
    CouplingMissing = "port-coupling-missing", Error;
    CouplingCrossDevice = "port-coupling-cross-device", Error;
    CouplingOneSided = "port-coupling-asymmetric", Error;

    LocationLoop = "location-cycle", Error;
    LocationOrphan = "location-orphan-ref", Warning;
    LocationDuplicate = "location-duplicate-sibling-code", Warning;
    LocationNesting = "location-odd-nesting", Info;
    LocationMissing = "location-missing-ref", Warning;

    /// Overlaps were too many to list one by one.
    MoreFindings = "more-findings", Info;

    SinglePointOfFailure = "spof", Warning;
    Fragmented = "fragmented-topology", Info;
    ConflictingParallelLinks = "conflicting-parallel-links", Warning;
    ScanDerived = "scan-derived-topology", Info;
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
}

impl Issue {
    pub(crate) fn new<'a>(
        code: Code,
        message: impl Into<String>,
        objects: impl IntoIterator<Item = &'a Id>,
    ) -> Self {
        Self { code, message: message.into(), objects: objects.into_iter().cloned().collect(), address: None }
    }

    pub fn severity(&self) -> Severity {
        self.code.severity()
    }
}
