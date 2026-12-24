//! The device types that have an icon and a model.

use crate::Icon;

macro_rules! devices {
    ($($name:ident = $slug:literal, $label:literal;)*) => {
        /// A kind of device. The slugs match the document format, so an app can
        /// convert with [`Device::from_slug`] without this crate knowing the model.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Device { $($name),* }

        impl Device {
            /// Every device type, in document order.
            pub const ALL: &'static [Device] = &[$(Device::$name),*];

            /// The word used in files.
            pub fn slug(self) -> &'static str {
                match self { $(Device::$name => $slug),* }
            }

            /// A short name for people.
            pub fn label(self) -> &'static str {
                match self { $(Device::$name => $label),* }
            }

            /// Finds a device type by its file word.
            pub fn from_slug(slug: &str) -> Option<Device> {
                match slug { $($slug => Some(Device::$name),)* _ => None }
            }

            /// The icon for this type.
            pub fn icon(self) -> Icon {
                match self { $(Device::$name => Icon::$name),* }
            }
        }
    };
}

devices! {
    Router = "router", "Router";
    Switch = "switch", "Switch";
    Firewall = "firewall", "Firewall";
    AccessPoint = "access-point", "Access point";
    WirelessController = "wireless-controller", "Wireless controller";
    Server = "server", "Server";
    Storage = "storage", "Storage";
    LoadBalancer = "load-balancer", "Load balancer";
    EndUser = "end-user", "Desktop";
    Printer = "printer", "Printer";
    Iot = "iot", "IoT device";
    Isp = "isp", "Internet provider";
    Cloud = "cloud", "Cloud";
    Vm = "vm", "Virtual machine";
    Container = "container", "Container";
    Rack = "rack", "Rack";
    PatchPanel = "patch-panel", "Patch panel";
    Ups = "ups", "UPS";
    Camera = "camera", "Camera";
    Laptop = "laptop", "Laptop";
    IpPhone = "ip-phone", "IP phone";
    Mobile = "mobile", "Mobile";
    Modem = "modem", "Modem";
    Nas = "nas", "NAS";
    Vpc = "vpc", "VPC";
    CloudSubnet = "cloud-subnet", "Cloud subnet";
    InternetGateway = "internet-gateway", "Internet gateway";
    NatGateway = "nat-gateway", "NAT gateway";
    RouteTable = "route-table", "Route table";
    SecurityGroup = "security-group", "Security group";
    VpnGateway = "vpn-gateway", "VPN gateway";
    Kubernetes = "k8s", "Kubernetes";
    ManagedDb = "managed-db", "Managed database";
    ObjectStorage = "object-storage", "Object storage";
    Generic = "generic", "Device";
}
