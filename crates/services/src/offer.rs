//! Filling in a new service from the catalogue, and what in a design could meet its needs.
//! Everything is marked as a suggestion until somebody says that it is right.

use nexmap_model::{Document, Id, Need as Wanted, Service, ServicePort, Target};

use crate::{Kind, find};

/// A service of a kind, with its usual ports and needs as suggestions. The needs say what
/// they are for, and nothing fills them yet: see [`candidates`].
pub fn new_service(kind: &Kind, runs_on: Option<Target>) -> Service {
    let port = |p: &crate::Port| ServicePort {
        to: (p.last != p.first).then_some(p.last),
        name: Some(p.what.to_owned()),
        suggested: Some(true),
        ..ServicePort::new(p.first, p.protocol.clone())
    };
    let need = |n: &crate::Need| Wanted {
        role: n.any_of.first().map(|slug| (*slug).to_owned()),
        optional: n.optional.then_some(true),
        suggested: Some(true),
        ..Wanted::new([])
    };
    Service {
        kind: Some(kind.slug.to_owned()),
        runs_on: runs_on.into_iter().collect(),
        ports: kind.ports.iter().map(port).collect(),
        needs: kind.needs.iter().map(need).collect(),
        ..Service::new(kind.name)
    }
}

/// Whether a kind is what is asked for, or one of its kind.
pub fn fills(kind: &str, asked: &str) -> bool {
    kind == asked || find(kind).is_some_and(|k| k.is.contains(&asked))
}

/// The services of a design that could meet a need of a service, those on the same machine
/// first. `need` counts from the first of the kind's needs.
pub fn candidates(document: &Document, service: &Id, need: &crate::Need) -> Vec<Id> {
    let running = nexmap_model::Running::new(document);
    let home = running.machine(service).map(|d| &d.id);
    let meets = |kind: Option<&str>| kind.is_some_and(|k| need.any_of.iter().any(|asked| fills(k, asked)));
    let mut found: Vec<(bool, &Service)> = document
        .services
        .iter()
        .filter(|s| s.id != *service && meets(s.kind.as_deref()))
        .map(|s| (home.is_none() || running.machine(&s.id).map(|d| &d.id) != home, s))
        .collect();
    found.sort_by_key(|(elsewhere, _)| *elsewhere);
    found.into_iter().map(|(_, s)| s.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType};

    use super::*;

    #[test]
    fn what_is_filled_in_says_that_nobody_has_checked_it() {
        let kind = find("jellyfin").unwrap();
        let made = new_service(kind, None);
        assert_eq!(made.name, "Jellyfin");
        assert!(!made.ports.is_empty() && made.ports.iter().all(|p| p.suggested == Some(true)));
        for kind in crate::all() {
            let made = new_service(kind, None);
            assert!(made.needs.iter().all(|n| n.suggested == Some(true) && n.role.is_some()));
        }
    }

    #[test]
    fn a_need_is_offered_what_is_there_and_nearest_first() {
        let mut doc = Document::new("Office");
        let layer = doc.layers.at(0).unwrap().id.clone();
        let hosts = [0, 1].map(|_| Device::new(DeviceType::Server, 0., 0., layer.clone()));
        let on = hosts.each_ref().map(|h| Target::device(h.id.clone()));
        doc.devices.extend(hosts);
        let mut add = |slug: &str, place: usize| {
            let made = new_service(find(slug).unwrap(), Some(on[place].clone()));
            let id = made.id.clone();
            doc.services.insert(made);
            id
        };
        let far = add("mariadb", 1);
        let near = add("postgresql", 0);
        let _ = add("jellyfin", 0);
        let cloud = add("nextcloud", 0);
        let need = crate::Need { any_of: vec!["database"], optional: false };
        assert_eq!(candidates(&doc, &cloud, &need), [near, far.clone()]);
        let need = crate::Need { any_of: vec!["mysql", "mariadb"], optional: false };
        assert_eq!(candidates(&doc, &cloud, &need), [far]);
        assert!(candidates(&doc, &"gone".into(), &need).len() == 1);
    }
}
