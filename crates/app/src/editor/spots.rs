//! Which field a finding is about, so that opening it leads right there.

use nexmap_engine::{
    Code, Issue,
    ip::{is_valid_address, parse_host},
};
use nexmap_model::{Device, Document, Id};

use super::fields::Field;

/// Something in the inspector to point out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Field(Field),
    /// A port, opened.
    Port(Id),
    /// The two ends of a link.
    Ends,
    /// The place in the tree, not the words beside it.
    Place,
}

/// The spot of a finding on one of the things it is about, when there is one.
pub fn spot(document: &Document, issue: &Issue, id: &Id) -> Option<Spot> {
    let field = |f| Some(Spot::Field(f));
    if document.links.contains(id.as_str()) {
        return match issue.code {
            Code::TrunkWithoutVlans | Code::AccessWithSeveralVlans => field(Field::Vlans),
            Code::MissingEndpoint | Code::MissingPort | Code::PortMisfit | Code::PortBetween => {
                Some(Spot::Ends)
            }
            _ => None,
        };
    }
    let device = document.devices.get(id.as_str())?;
    match issue.code {
        Code::UnnamedDevice | Code::DuplicateName => field(Field::Name),
        Code::RackCollision | Code::RackOverflow => field(Field::RackUnit),
        Code::LocationMissing => Some(Spot::Place),
        Code::DuplicateIp => {
            let wanted = issue.address.as_deref()?;
            let same = |ip: &str| match parse_host(ip) {
                Some(ip) => ip.to_string() == wanted,
                None => ip.trim().split('/').next() == Some(wanted),
            };
            address(device, same)
        }
        Code::InvalidIp | Code::InvalidCidr => address(device, |ip| !is_valid_address(ip)),
        // The message is the only thing that says which address it was.
        Code::IpOutsideSubnet => address(device, |ip| {
            parse_host(ip).is_some_and(|ip| issue.message.starts_with(&format!("{ip} on ")))
        }),
        Code::CouplingSelf | Code::CouplingMissing | Code::CouplingCrossDevice | Code::CouplingOneSided => {
            let unsound = device
                .interfaces
                .iter()
                .find(|p| p.through_to.is_some() && nexmap_rack::trace::wired_through(device, p).is_none());
            unsound.map(|p| Spot::Port(p.id.clone()))
        }
        Code::OverloadedPort => {
            let uses = |port: &Id| {
                let ends = document
                    .links
                    .iter()
                    .flat_map(|l| [(&l.source_id, &l.source_iface_id), (&l.target_id, &l.target_iface_id)]);
                ends.filter(|(d, p)| **d == *id && p.as_ref() == Some(port)).count()
            };
            device.interfaces.iter().find(|p| uses(&p.id) > 1).map(|p| Spot::Port(p.id.clone()))
        }
        _ => None,
    }
}

fn address(device: &Device, wrong: impl Fn(&str) -> bool) -> Option<Spot> {
    let filled =
        |ip: &Option<String>| ip.as_deref().is_some_and(|ip| !ip.trim().is_empty() && wrong(ip.trim()));
    if filled(&device.management_ip) {
        return Some(Spot::Field(Field::Address));
    }
    let port = device.interfaces.iter().find(|p| filled(&p.ip))?;
    Some(Spot::Field(Field::PortAddress(port.id.clone())))
}

#[cfg(test)]
mod tests {
    use nexmap_engine::validate;
    use nexmap_model::{DeviceType, Interface};

    use super::*;

    #[test]
    fn a_finding_leads_to_the_field_it_is_about() {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        let mut add = |name: &str, own: Option<&str>, port: Option<&str>| {
            let mut device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            (device.id, device.name) = (name.into(), name.into());
            device.management_ip = own.map(Into::into);
            let first = Interface { id: format!("{name}-1").into(), ..Interface::new("1") };
            let second =
                Interface { id: format!("{name}-2").into(), ip: port.map(Into::into), ..Interface::new("2") };
            device.interfaces = vec![first, second];
            document.devices.insert(device);
        };
        add("a", Some("192.0.2.1"), None);
        add("b", Some("192.0.2.2"), Some("192.0.2.1/24"));
        add("c", None, Some("nonsense"));
        add("d", None, None);
        document.devices.update("d", |d| d.interfaces[1].through_to = Some("gone".into()));
        let issues = validate(&document);
        let at = |code, id: &str| {
            let issue = issues.iter().find(|i| i.code == code).unwrap();
            spot(&document, issue, &id.into())
        };
        assert_eq!(at(Code::DuplicateIp, "a"), Some(Spot::Field(Field::Address)));
        assert_eq!(at(Code::DuplicateIp, "b"), Some(Spot::Field(Field::PortAddress("b-2".into()))));
        assert_eq!(at(Code::InvalidIp, "c"), Some(Spot::Field(Field::PortAddress("c-2".into()))));
        assert_eq!(at(Code::CouplingMissing, "d"), Some(Spot::Port("d-2".into())));
        assert_eq!(at(Code::DisconnectedDevice, "a"), None);
    }
}
