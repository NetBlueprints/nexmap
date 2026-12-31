//! Planning redundant twins for single points of failure.
//!
//! Finding them is `nexmap_engine::health::single_points`, re-exported here so the
//! list and its cure come from one place.

use std::collections::HashSet;

pub use nexmap_engine::health::{SinglePoint, single_points};
use nexmap_engine::topology::display_name;
use nexmap_model::{Device, Document, Id, Link, Rect};

use crate::{naming::name_for, text::names_in_use};

/// A twin to add beside one device, joined to the same neighbours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwinPlan {
    pub device: Id,
    pub neighbours: Vec<Id>,
}

/// Plans a redundant twin. `None` when the device is gone or has no neighbours: a
/// twin there would be an island, not a backup.
pub fn plan_twin(doc: &Document, device: &Id) -> Option<TwinPlan> {
    doc.devices.get(device.as_str())?;
    let mut seen = HashSet::new();
    let neighbours: Vec<Id> = doc
        .links
        .iter()
        .filter_map(|l| l.far_end(device))
        .filter(|id| *id != device && doc.devices.contains(id.as_str()) && seen.insert(*id))
        .cloned()
        .collect();
    (!neighbours.is_empty()).then(|| TwinPlan { device: device.clone(), neighbours })
}

/// Twins for every weak point, worst first.
pub fn plan_hardening(doc: &Document) -> Vec<TwinPlan> {
    single_points(doc).iter().filter_map(|weak| plan_twin(doc, &weak.device)).collect()
}

/// Adds the planned twins and returns their ids.
///
/// A twin keeps the type, hardware, role and place of the original, and its links
/// keep their VLANs and speed. It gets the next free name, by a naming rule when one
/// covers it, and no address or ports, because those belong to one device.
pub fn add_twins(doc: &mut Document, twins: &[TwinPlan]) -> Vec<Id> {
    let mut taken = names_in_use(doc);
    let mut boxes: Vec<Rect> = doc.devices.iter().map(Device::bounds).collect();
    let mut added = Vec::new();
    for plan in twins {
        let Some(original) = doc.devices.get(plan.device.as_str()).cloned() else { continue };
        // Gear that is only in a rack has a twin that is not on the drawing either.
        let place = match original.is_parked() {
            true => original.bounds(),
            false => free_place_beside(&original.bounds(), &boxes),
        };
        let mut twin = Device::new(original.device_type.clone(), place.x, place.y, original.layer_id.clone());
        twin.width = original.width;
        twin.height = original.height;
        twin.name = name_for(
            doc,
            &original.device_type,
            original.role.as_deref(),
            display_name(&original),
            &mut taken,
        );
        twin.vendor = original.vendor.clone();
        twin.model = original.model.clone();
        twin.look = original.look.clone();
        twin.role = original.role.clone();
        twin.location = original.location.clone();
        twin.location_id = original.location_id.clone();
        twin.icon_scale = original.icon_scale;
        twin.label_height = original.label_height;
        let id = twin.id.clone();
        boxes.push(place);

        for neighbour in &plan.neighbours {
            let Some(like) = doc.links.iter().find(|l| l.far_end(&plan.device) == Some(neighbour)).cloned()
            else {
                continue;
            };
            let mut link = Link::new(id.clone(), neighbour.clone(), like.layer_id);
            link.link_type = like.link_type;
            link.bandwidth = like.bandwidth;
            link.mode = like.mode;
            link.vlan = like.vlan;
            link.native_vlan = like.native_vlan;
            link.arrow = like.arrow;
            link.routing = like.routing;
            doc.links.insert(link);
        }
        doc.devices.insert(twin);
        added.push(id);
    }
    added
}

/// The nearest clear spot in the same row, looking right first, and then in the rows
/// below, so that many copies make a block.
fn free_place_beside(original: &Rect, boxes: &[Rect]) -> Rect {
    const GAP: f64 = 72.;
    const ACROSS: i32 = 10;
    let step = original.width + GAP;
    let at = |n: i32, row: i32| Rect {
        x: original.x + step * f64::from(n),
        y: original.y + (original.height + GAP) * f64::from(row),
        ..*original
    };
    let clear = |place: &Rect| {
        let around = Rect { x: place.x - 8., width: place.width + 16., ..*place };
        !boxes.iter().any(|b| b.intersects(&around))
    };
    let row = |row: i32| (1..=ACROSS).flat_map(move |n| [at(n, row), at(-n, row)]);
    (0..60).flat_map(row).find(clear).unwrap_or_else(|| at(1, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        blast::{Target, stress_test},
        testing::*,
    };

    fn weak(doc: &Document) -> Vec<(String, usize)> {
        single_points(doc).into_iter().map(|w| (w.device.to_string(), w.isolates)).collect()
    }

    #[test]
    fn the_list_agrees_with_failing_each_device_in_turn() {
        let mut random = Random(7);
        let types =
            ["switch", "switch", "server", "router", "firewall", "camera", "isp", "cloud", "managed-db"];
        for case in 0..200 {
            let mut doc = Document::new("Random");
            let n = 2 + random.below(14);
            for i in 0..n {
                // Some designs draw no way out.
                let alike = ["switch", "switch", "cloud-subnet"];
                let kind = if case % 3 == 0 { *random.pick(&alike) } else { *random.pick(&types) };
                add(&mut doc, kind.into(), &format!("d{i:02}"));
            }
            for l in 0..random.below(n * 2) {
                let (a, b) = (random.below(n), random.below(n));
                join_with(&mut doc, &format!("d{a:02}"), &format!("d{b:02}"), |k| {
                    k.id = format!("l{l}").into();
                });
            }
            let mut slow: Vec<_> = doc
                .devices
                .iter()
                .filter(|d| !nexmap_engine::health::is_outside(&d.device_type))
                .map(|d| &d.id)
                .map(|id| (id.to_string(), stress_test(&doc, [id], &Target::AnyExit).isolated.len()))
                .filter(|(_, n)| *n > 0)
                .collect();
            slow.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            assert_eq!(weak(&doc), slow, "case {case}");
        }
    }

    #[test]
    fn twins_remove_the_weak_points_they_are_planned_for() {
        let mut doc = design("isp:ISP firewall:FW switch:CORE-1 server:S", "ISP-FW FW-CORE-1");
        // The helper splits on the first dash, so this link is made by hand.
        doc.links.retain(|_| false);
        join(&mut doc, "ISP", "FW");
        join(&mut doc, "FW", "CORE-1");
        join_with(&mut doc, "CORE-1", "S", |l| {
            l.vlan = Some("20".into());
            l.source_iface_id = Some("p1".into());
        });
        doc.devices.update("CORE-1", |d| d.management_ip = Some("10.0.0.2".into()));
        let plan = plan_hardening(&doc);
        assert_eq!(plan.iter().map(|t| t.device.as_str()).collect::<Vec<_>>(), ["FW", "CORE-1"]);
        let added = add_twins(&mut doc, &plan);
        assert!(weak(&doc).is_empty(), "{:?}", weak(&doc));

        let twin = doc.devices.get(added[1].as_str()).unwrap();
        assert_eq!(twin.name, "CORE-2");
        assert_eq!(twin.management_ip, None);
        let link = doc.links.iter().find(|l| l.touches(&added[1]) && l.touches(&"S".into())).unwrap();
        assert_eq!((link.vlan.as_deref(), &link.source_iface_id), (Some("20"), &None));
        let boxes: Vec<Rect> =
            doc.devices.iter().filter(|d| added.contains(&d.id)).map(Device::bounds).collect();
        assert!(!boxes[0].intersects(&boxes[1]));
    }

    #[test]
    fn the_twin_of_gear_that_is_only_in_a_rack_stays_off_the_drawing() {
        let mut doc = design("firewall:FW switch:SW server:S", "FW-SW SW-S");
        doc.devices.update("SW", |d| (d.x, d.y) = (-9999., -9999.));
        let plan = plan_twin(&doc, &"SW".into()).unwrap();
        let added = add_twins(&mut doc, &[plan]);
        assert!(doc.devices.get(added[0].as_str()).unwrap().is_parked());
    }

    #[test]
    fn the_provider_is_neither_weak_nor_twinned() {
        let doc = design("isp:ISP switch:SW server:S", "ISP-SW SW-S");
        let plan = plan_hardening(&doc);
        assert_eq!(plan.iter().map(|t| t.device.as_str()).collect::<Vec<_>>(), ["SW"]);
        assert_eq!(plan_twin(&design("switch:A", "A-A"), &"A".into()), None);
    }
}
