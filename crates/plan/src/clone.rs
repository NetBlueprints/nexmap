//! Duplicate and paste.
//!
//! A copy gets its own ids, names and ports, and none of what belongs to one box:
//! its addresses, serial number, asset tag, lock and rack slot stay behind.

use std::collections::{HashMap, HashSet};

use nexmap_model::*;

use crate::text::{names_in_use, next_free_name};

/// Copied devices, notes and zones, with the links between the copied devices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clipboard {
    pub devices: Vec<Device>,
    pub objects: Vec<CanvasObject>,
    pub links: Vec<Link>,
}

/// What a paste added.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pasted {
    /// The new devices, notes and zones, to select.
    pub ids: Vec<Id>,
    /// How many copied devices had an address that stayed with the original.
    pub addresses_left: usize,
}

impl Clipboard {
    /// Takes a copy of everything selected. Links come along when both ends do.
    pub fn copy(doc: &Document, selection: &HashSet<Id>) -> Self {
        Self {
            devices: doc.devices.iter().filter(|d| selection.contains(&d.id)).cloned().collect(),
            objects: doc.objects.iter().filter(|o| selection.contains(&o.id)).cloned().collect(),
            links: doc
                .links
                .iter()
                .filter(|l| selection.contains(&l.source_id) && selection.contains(&l.target_id))
                .cloned()
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.devices.is_empty() && self.objects.is_empty()
    }

    /// The area the copied things cover, for pasting at the pointer.
    pub fn bounds(&self) -> Option<Rect> {
        let boxes = self.devices.iter().map(Device::bounds);
        boxes.chain(self.objects.iter().map(CanvasObject::bounds)).reduce(|a, b| a.union(&b))
    }

    /// Adds a copy, moved by `offset`. It may come from another design: layers and
    /// places that are not in this one fall back to the first layer and no place.
    pub fn paste(&self, doc: &mut Document, offset: Point) -> Pasted {
        let Some(first_layer) = doc.layers.at(0).map(|l| l.id.clone()) else { return Pasted::default() };
        let layer = |doc: &Document, id: &Id| {
            if doc.layers.contains(id.as_str()) { id.clone() } else { first_layer.clone() }
        };
        let mut taken = names_in_use(doc);
        let mut new_ids: HashMap<Id, Id> = HashMap::new();
        let mut groups: HashMap<Id, Id> = HashMap::new();
        let mut pasted = Pasted::default();

        for original in &self.devices {
            let mut copy = original.clone();
            copy.id = Id::new();
            new_ids.insert(original.id.clone(), copy.id.clone());
            copy.name = next_free_name(&original.name, &mut taken);
            copy.x += offset.x;
            copy.y += offset.y;
            copy.layer_id = layer(doc, &original.layer_id);
            copy.group_id = new_group(&mut groups, original.group_id.as_ref());
            copy.location_id = copy.location_id.filter(|id| doc.locations.contains(id.as_str()));
            for port in &mut copy.interfaces {
                let id = Id::new();
                new_ids.insert(port.id.clone(), id.clone());
                port.id = id;
            }
            let addressed = |ip: &Option<String>| ip.as_deref().is_some_and(|ip| !ip.trim().is_empty());
            if addressed(&copy.management_ip) || copy.interfaces.iter().any(|p| addressed(&p.ip)) {
                pasted.addresses_left += 1;
            }
            for port in &mut copy.interfaces {
                port.ip = None;
                port.through_to = port.through_to.as_ref().and_then(|id| new_ids.get(id.as_str()).cloned());
            }
            copy.management_ip = None;
            copy.hostname = None;
            copy.rack_id = None;
            copy.ru = None;
            copy.side = None;
            copy.bay = None;
            copy.serial = None;
            copy.asset_tag = None;
            copy.locked = None;
            pasted.ids.push(copy.id.clone());
            doc.devices.insert(copy);
        }

        for original in &self.objects {
            let mut copy = original.clone();
            copy.id = Id::new();
            copy.x += offset.x;
            copy.y += offset.y;
            copy.layer_id = layer(doc, &original.layer_id);
            copy.group_id = new_group(&mut groups, original.group_id.as_ref());
            copy.locked = None;
            if let ObjectContent::Text { anchor, rack_scope, .. } = &mut copy.content {
                *anchor = anchor.take().and_then(|a| match a {
                    Anchor::Point { x, y } => Some(Anchor::Point { x: x + offset.x, y: y + offset.y }),
                    Anchor::Device { id } => match new_ids.get(&id) {
                        Some(copied) => Some(Anchor::Device { id: copied.clone() }),
                        None => doc.devices.contains(id.as_str()).then_some(Anchor::Device { id }),
                    },
                });
                *rack_scope = rack_scope.take().filter(|id| doc.racks.contains(id.as_str()));
            }
            pasted.ids.push(copy.id.clone());
            doc.objects.insert(copy);
        }

        for original in &self.links {
            let (Some(source), Some(target)) =
                (new_ids.get(&original.source_id), new_ids.get(&original.target_id))
            else {
                continue;
            };
            let port = |id: &Option<Id>| id.as_ref().and_then(|id| new_ids.get(id)).cloned();
            let mut copy = original.clone();
            copy.id = Id::new();
            copy.source_id = source.clone();
            copy.target_id = target.clone();
            copy.source_iface_id = port(&original.source_iface_id);
            copy.target_iface_id = port(&original.target_iface_id);
            copy.layer_id = layer(doc, &original.layer_id);
            for bend in copy.waypoints.iter_mut().flatten() {
                bend.x += offset.x;
                bend.y += offset.y;
            }
            nexmap_engine::fit::loosen(doc, &mut copy);
            doc.links.insert(copy);
        }
        pasted
    }
}

/// Copies and pastes the selection in one go.
pub fn duplicate(doc: &mut Document, selection: &HashSet<Id>, offset: Point) -> Pasted {
    Clipboard::copy(doc, selection).paste(doc, offset)
}

fn new_group(groups: &mut HashMap<Id, Id>, old: Option<&Id>) -> Option<Id> {
    old.map(|id| groups.entry(id.clone()).or_default().clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    const OFFSET: Point = Point { x: 40., y: 30. };

    fn branch() -> Document {
        let mut doc = Document::new("Branch");
        add_with(&mut doc, DeviceType::Switch, "SW-1", |d| {
            d.management_ip = Some("192.0.2.2/24".into());
            d.serial = Some("S1".into());
            d.asset_tag = Some("A1".into());
            d.vendor = Some("Acme".into());
            d.locked = Some(true);
            d.rack_id = Some("rack".into());
            d.ru = Some(4);
            d.ru_span = Some(2);
            d.group_id = Some("g".into());
            d.interfaces = vec![
                port("p1", |p| {
                    p.ip = Some("192.0.2.3".into());
                    p.vlan = Some(10);
                    p.through_to = Some("p2".into());
                }),
                port("p2", |p| p.through_to = Some("p1".into())),
            ];
        });
        add_with(&mut doc, DeviceType::EndUser, "PC", |d| d.group_id = Some("g".into()));
        add(&mut doc, DeviceType::Router, "R");
        join_with(&mut doc, "SW-1", "PC", |l| {
            l.source_iface_id = Some("p1".into());
            l.waypoints = Some(vec![Point { x: 1., y: 2. }]);
        });
        join(&mut doc, "R", "SW-1");
        doc
    }

    #[test]
    fn links_between_the_copies_are_kept_and_others_are_not() {
        let mut doc = branch();
        let pasted = duplicate(&mut doc, &ids("SW-1 PC"), OFFSET);
        assert_eq!((doc.devices.len(), doc.links.len()), (5, 3));
        let link = doc.links.at(2).unwrap();
        let switch = doc.devices.get(pasted.ids[0].as_str()).unwrap();
        assert_eq!((&link.source_id, &link.target_id), (&pasted.ids[0], &pasted.ids[1]));
        assert_eq!(link.source_iface_id.as_ref(), Some(&switch.interfaces[0].id));
        assert_eq!(link.waypoints, Some(vec![Point { x: 41., y: 32. }]));
    }

    #[test]
    fn a_copy_does_not_repeat_a_link_between_ports_that_do_not_fit() {
        let mut doc = branch();
        doc.devices.update("SW-1", |d| d.interfaces[0].name = "Gi1/0/1".into());
        doc.devices.update("PC", |d| d.interfaces = vec![port("psu", |p| p.name = "PSU-A".into())]);
        let link = doc.links.at(0).unwrap().id.clone();
        doc.links.update(link.as_str(), |l| l.target_iface_id = Some("psu".into()));
        let before = doc.links.at(0).unwrap().clone();
        duplicate(&mut doc, &ids("SW-1 PC"), OFFSET);
        assert!(nexmap_engine::fit::check_link(&doc, doc.links.at(2).unwrap()).is_ok());
        assert_eq!(doc.links.at(0), Some(&before), "the one that is there stays as it was");
    }

    #[test]
    fn a_copy_has_its_own_identity() {
        let mut doc = branch();
        let pasted = duplicate(&mut doc, &ids("SW-1 PC"), OFFSET);
        assert_eq!(pasted.addresses_left, 1);
        let copy = doc.devices.get(pasted.ids[0].as_str()).unwrap();
        assert_eq!((copy.name.as_str(), copy.x, copy.y), ("SW-2", 40., 30.));
        assert_eq!((copy.vendor.as_deref(), copy.ru_span), (Some("Acme"), Some(2)));
        assert_eq!((&copy.management_ip, &copy.serial, &copy.asset_tag), (&None, &None, &None));
        assert_eq!((&copy.locked, &copy.rack_id, &copy.ru), (&None, &None, &None));
        let [a, b] = copy.interfaces.as_slice() else { panic!("two ports") };
        assert_eq!((&a.through_to, &b.through_to), (&Some(b.id.clone()), &Some(a.id.clone())));
        assert_eq!((&a.ip, a.vlan), (&None, Some(10)));
        let other = doc.devices.get(pasted.ids[1].as_str()).unwrap();
        assert_eq!(copy.group_id, other.group_id, "still one group");
        assert_ne!(copy.group_id, Some("g".into()), "but not the original's");
    }

    #[test]
    fn notes_follow_the_copied_device_and_keep_pointing_at_others() {
        let mut doc = branch();
        let on = layer(&doc);
        for (name, at) in [("n1", "PC"), ("n2", "R")] {
            let mut note = CanvasObject::text(0., 0., "Hi", on.clone());
            note.id = name.into();
            if let ObjectContent::Text { anchor, .. } = &mut note.content {
                *anchor = Some(Anchor::Device { id: at.into() });
            }
            doc.objects.insert(note);
        }
        let pasted = duplicate(&mut doc, &ids("PC n1 n2"), OFFSET);
        let anchor = |i: usize| match &doc.objects.get(pasted.ids[i].as_str()).unwrap().content {
            ObjectContent::Text { anchor: Some(Anchor::Device { id }), .. } => id.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!((anchor(1), anchor(2)), (pasted.ids[0].clone(), "R".into()));
    }

    #[test]
    fn an_object_from_a_newer_version_is_copied_as_it_is() {
        let mut doc = branch();
        let text = r#"{"id":"u","kind":"hologram","x":0,"y":0,"width":9,"height":9,"layerId":"l","beam":7}"#;
        doc.objects.insert(serde_json::from_str(text).unwrap());
        let pasted = duplicate(&mut doc, &ids("u"), OFFSET);
        let copy = serde_json::to_value(doc.objects.get(pasted.ids[0].as_str()).unwrap()).unwrap();
        assert_eq!((&copy["kind"], &copy["beam"]), (&"hologram".into(), &7.into()));
    }

    #[test]
    fn pasting_into_another_design_leaves_nothing_dangling() {
        let mut from = branch();
        from.devices.update("PC", |d| d.location_id = Some("site".into()));
        let clip = Clipboard::copy(&from, &ids("PC"));
        let mut to = Document::new("Other");
        clip.paste(&mut to, OFFSET);
        let pc = to.devices.at(0).unwrap();
        assert_eq!((&pc.layer_id, &pc.location_id), (&layer(&to), &None));
        assert_eq!(pc.name, "PC");
    }
}
