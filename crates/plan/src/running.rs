//! Copying services, with what runs on them and what they need of each other.
//!
//! A copy is new: it has ids of its own, and leaves its address behind, as a copied device
//! does. What it needs outside the copy it goes on needing, where that is in the design.
//! Copies of gear bring no services: a second machine of a kind is not a second DNS.

use std::collections::{HashMap, HashSet};

use nexmap_model::*;

use crate::text::next_free_name;

/// Services that were copied. It keeps no hold on the design it came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceClip {
    services: Vec<Service>,
    /// Those that were chosen, and not only came along.
    chosen: HashSet<Id>,
    /// The pictures of their own that they have.
    pictures: HashMap<Id, Picture>,
}

impl ServiceClip {
    /// Takes the chosen services and everything that runs on them.
    pub fn copy(doc: &Document, chosen: &HashSet<Id>) -> Self {
        let running = Running::new(doc);
        let mut taken: HashSet<&Id> = HashSet::new();
        let mut next: Vec<&Id> = doc.services.ids().filter(|id| chosen.contains(*id)).collect();
        while let Some(id) = next.pop() {
            if taken.insert(id) {
                next.extend(running.on_service(id).iter().map(|s| &s.id));
            }
        }
        // In their order, so that the copies stand as the originals do.
        let services: Vec<Service> = doc.services.iter().filter(|s| taken.contains(&s.id)).cloned().collect();
        let pictures = match services.iter().any(|s| s.picture_id.is_some()) {
            true => doc.pictures_of_services(),
            false => HashMap::new(),
        };
        let used = |id: &Id| services.iter().any(|s| s.picture_id.as_ref() == Some(id));
        Self {
            pictures: pictures.into_iter().filter(|(id, _)| used(id)).collect(),
            chosen: services.iter().map(|s| &s.id).filter(|id| chosen.contains(*id)).cloned().collect(),
            services,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.services.is_empty()
    }

    /// Adds a copy. The chosen ones go on `to`, or stay where the originals are. Returns the
    /// ids of those, in order. It may come from another design, where what they ran on or
    /// needed is not there: that is left out, and a need goes on saying what it is for.
    pub fn paste(&self, doc: &mut Document, to: Option<&Target>) -> Vec<Id> {
        let new_ids: HashMap<&Id, Id> = self.services.iter().map(|s| (&s.id, Id::new())).collect();
        let kinds: HashMap<&Id, &String> =
            self.services.iter().filter_map(|s| Some((&s.id, s.kind.as_ref()?))).collect();
        let to = to.filter(|t| doc.has(t));
        // One that cannot be shown stays behind, and so do they all where there is no room.
        let room = doc.room_for(self.pictures.values()).is_ok();
        let own = |id: &Id| room && self.pictures.contains_key(id);
        self.pictures.values().filter(|_| room).for_each(|picture| doc.add_picture(picture));
        let mut taken: HashSet<String> = doc.services.iter().map(|s| s.name.trim().to_lowercase()).collect();
        let mut out = Vec::new();
        let mut copies = Vec::with_capacity(self.services.len());
        for original in &self.services {
            let chosen = self.chosen.contains(&original.id);
            let mut copy = original.clone();
            copy.id = new_ids.get(&original.id).cloned().unwrap_or_default();
            copy.name = next_free_name(&original.name, &mut taken);
            // These belong to the one it was, as do those that tell it from others.
            (copy.address, copy.public_name, copy.device_id) = (None, None, None);
            (copy.project, copy.container) = (None, None);
            let through = copy.through_id.take().map(|id| new_ids.get(&id).cloned().unwrap_or(id));
            copy.picture_id = original.picture_id.clone().filter(own);
            copy.suggested.retain(|field| field != "address");
            let follow = |targets: &mut Vec<Target>| {
                targets.retain_mut(|t| {
                    if let Some(id) = t.service_id().and_then(|id| new_ids.get(id)) {
                        t.id = Some(id.clone());
                        return true;
                    }
                    // One that no version here knows goes along.
                    doc.has(t) || matches!(t.kind, TargetKind::Other(_))
                });
            };
            // A chosen one that ran on another chosen one still does.
            let inside =
                copy.runs_on.iter().any(|t| t.service_id().is_some_and(|id| new_ids.contains_key(id)));
            match to {
                Some(to) if chosen && !inside => copy.runs_on = vec![to.clone()],
                _ => follow(&mut copy.runs_on),
            }
            // Another copy of the proxy, or the one that is in the design.
            let is_there = |id: &Id| doc.services.contains(id.as_str()) || new_ids.values().any(|n| n == id);
            copy.through_id = through.filter(is_there);
            let has_pool = |id: &Id| doc.devices.iter().any(|d| d.pools.iter().any(|p| p.id == *id));
            copy.pool_id = copy.pool_id.filter(has_pool);
            follow(&mut copy.data_on);
            follow(&mut copy.backup_to);
            copy.needs.retain_mut(|need| {
                need.id = Id::new();
                let was = need.any_of.first().and_then(Target::service_id).and_then(|id| kinds.get(id));
                follow(&mut need.any_of);
                need.role = need.role.take().or_else(|| was.map(|k| (*k).clone()));
                !need.any_of.is_empty() || need.role.is_some() || need.notes.is_some() || need.named.is_some()
            });
            copy.ports.iter_mut().for_each(|port| port.id = Id::new());
            copy.keepers.retain(|id| doc.people.contains(id.as_str()));
            copy.subnet_id = copy.subnet_id.filter(|id| doc.subnets.contains(id.as_str()));
            if chosen {
                out.push(copy.id.clone());
            }
            copies.push(copy);
        }
        doc.services.extend(copies);
        out
    }
}

/// Copies and pastes services where they are, in one go.
pub fn duplicate(doc: &mut Document, chosen: &HashSet<Id>) -> Vec<Id> {
    ServiceClip::copy(doc, chosen).paste(doc, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{diff, testing::*};

    fn add(doc: &mut Document, name: &str, on: Target, needs: &[Target]) -> Id {
        let made = Service {
            runs_on: vec![on],
            needs: needs.iter().cloned().map(|t| Need::new([t])).collect(),
            address: Some("192.0.2.5".into()),
            kind: Some(name.to_lowercase()),
            project: Some("films".into()),
            container: Some(name.to_lowercase()),
            ..Service::new(name)
        };
        let id = made.id.clone();
        doc.services.insert(made);
        id
    }

    fn sample() -> (Document, Id, Id, Id, Id) {
        let mut doc = design("server:host server:spare storage:nas", "");
        let device =
            |doc: &Document, name: &str| doc.devices.iter().find(|d| d.name == name).unwrap().id.clone();
        let (host, nas) = (device(&doc, "host"), device(&doc, "nas"));
        let docker = add(&mut doc, "Docker", Target::device(host.clone()), &[]);
        let store = add(&mut doc, "Store", Target::service(docker.clone()), &[]);
        let films = add(
            &mut doc,
            "Films",
            Target::service(docker.clone()),
            &[Target::service(store.clone()), Target::device(nas)],
        );
        (doc, docker, store, films, host)
    }

    #[test]
    fn a_copy_brings_what_runs_on_it_and_hangs_together() {
        let (mut doc, docker, _, films, host) = sample();
        doc.services.update(films.as_str(), |s| {
            s.workaround = Some("Watch the television".into());
            (s.steps, s.not_needed) = (vec!["Ask at the desk".into()], vec!["mail-server".into()]);
        });
        let made = duplicate(&mut doc, &HashSet::from([docker.clone(), films]));
        assert_eq!((doc.services.len(), made.len()), (6, 2));
        let by = |name: &str| doc.services.iter().find(|s| s.name == name).unwrap();
        let (docker2, store2, films2) = (by("Docker 2"), by("Store 2"), by("Films 2"));
        assert_eq!(docker2.runs_on, [Target::device(host)]);
        assert_eq!(films2.runs_on, [Target::service(docker2.id.clone())]);
        assert_eq!(films2.needs[0].any_of, [Target::service(store2.id.clone())]);
        // The network storage is the same one.
        assert_eq!(films2.needs[1].any_of[0].kind, TargetKind::Device);
        assert_eq!(films2.address, None);
        let of = |s: &Service| (s.workaround.clone(), s.steps.clone(), s.not_needed.clone());
        assert_eq!(of(films2), of(by("Films")));
        assert_eq!(films2.steps.len(), 1);
        assert_eq!((&films2.project, &films2.container), (&None, &None), "a copy is another container");
        assert_ne!(films2.needs[0].id, by("Films").needs[0].id);
        assert!(Running::new(&doc).loose().is_empty());
    }

    #[test]
    fn pasted_in_another_design_it_says_what_is_missing() {
        let (doc, _, _, films, _) = sample();
        let clip = ServiceClip::copy(&doc, &HashSet::from([films]));
        let mut other = design("server:other", "");
        let on = Target::device(other.devices.at(0).unwrap().id.clone());
        let made = clip.paste(&mut other, Some(&on));
        let films = other.services.get(made[0].as_str()).unwrap();
        assert_eq!((films.name.as_str(), &films.runs_on), ("Films", &vec![on]));
        // Of the network storage, nothing is known here at all.
        assert!(films.needs.iter().all(|n| n.any_of.is_empty()));
        assert!(clip.paste(&mut other, Some(&Target::device("gone".into()))).len() == 1);
    }

    #[test]
    fn a_copy_has_the_same_picture_and_brings_it_along() {
        let (mut doc, _, store, _, _) = sample();
        let picture = Picture {
            id: "sha256-aa".into(),
            href: "data:image/png;base64,AAAA".into(),
            width: 4,
            height: 4,
        };
        let picture_of = |doc: &Document, service: &Id| {
            doc.picture(doc.services.get(service.as_str()).unwrap().picture_id.as_ref().unwrap())
        };
        assert!(doc.set_picture(&store, Some(&picture)));
        let made = duplicate(&mut doc, &HashSet::from([store.clone()]));
        assert_eq!((doc.assets.len(), picture_of(&doc, &made[0])), (1, Some(picture.clone())));
        // The original goes, and the copy still has it.
        let clip = ServiceClip::copy(&doc, &HashSet::from([store.clone()]));
        doc.remove_services(&HashSet::from([store]));
        assert_eq!(picture_of(&doc, &made[0]), Some(picture.clone()));
        let mut other = design("server:other", "");
        let made = clip.paste(&mut other, None);
        assert_eq!(picture_of(&other, &made[0]), Some(picture));
    }

    #[test]
    fn what_changed_in_the_services_is_in_the_change_log() {
        let (before, docker, store, films, _) = sample();
        let mut after = before.clone();
        after.remove_services(&HashSet::from([store]));
        after.services.update(films.as_str(), |s| s.ports.push(ServicePort::new(8096, Protocol::Tcp)));
        after
            .devices
            .update(before.devices.at(0).unwrap().id.clone().as_str(), |d| d.name = "renamed".into());
        after.people.insert(Person::new("Sam", PersonKind::Person));
        let host = after.devices.at(0).unwrap().id.clone();
        let spare = after.devices.at(1).unwrap().id.clone();
        after.plugs.insert(Plug::new(host, Some(spare)));
        let log = diff::compare(&before, &after);
        let told: Vec<String> = log
            .entries
            .iter()
            .map(|e| {
                let fields: Vec<&str> = e.fields.iter().map(|f| f.field.as_str()).collect();
                format!("{} {} {}", e.change.label(), e.name, fields.join(","))
            })
            .collect();
        let expected =
            ["Changed renamed name,plugs", "Removed Store ", "Changed Films needs,ports", "Added Sam "];
        assert_eq!(told, expected);
        // Docker runs on the same device under another name, which is no change to it.
        assert!(log.entries.iter().all(|e| e.id != docker));
    }
}
