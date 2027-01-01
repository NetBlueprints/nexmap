//! What each label says: one label for each end of a cable, for each device, or for
//! each port of a patch panel. It is only ever what the design holds; a cable
//! without a label has no heading rather than an invented number.

use std::collections::{HashMap, HashSet};

use nexmap_art::Rgb;
use nexmap_engine::{
    LengthUnit,
    fit::cable::{Facts, Family},
    topology::display_name,
};
use nexmap_model::{Device, DeviceType, Document, Id, Mount, PortRef, RackCable};
use nexmap_rack::{Side, areas::area_of, racks_in_order, schedules::device_path, trace::wired_through};

use super::LabelScope;
use crate::{colour, names};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Cables,
    Devices,
    /// The front ports of patch panels.
    Ports,
}

/// What to print. Each kind of label uses the ones that mean something for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
    pub cable_label: bool,
    pub near: bool,
    pub far: bool,
    /// The note of the ports, which often says what hangs there.
    pub note: bool,
    pub colour: bool,
    pub length: bool,
    /// What kind of cable it is, and the module it plugs into.
    pub kind: bool,
    /// What lengths are in.
    pub unit: LengthUnit,
    pub model: bool,
    pub asset_tag: bool,
    pub panel: bool,
    pub goes_to: bool,
    /// Labels for panel ports with nothing in them.
    pub unused: bool,
    pub rack_unit: bool,
    /// The full path as a QR code of plain text, not a web link.
    pub qr: bool,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            cable_label: true,
            near: true,
            far: true,
            note: true,
            colour: true,
            length: true,
            kind: true,
            unit: LengthUnit::default(),
            model: true,
            asset_tag: true,
            panel: true,
            goes_to: true,
            unused: true,
            rack_unit: true,
            qr: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelLine {
    /// Kept in front whatever happens: "To ".
    pub lead: String,
    /// Cut short when there is no room.
    pub text: String,
    /// Kept behind whatever happens: the port, which nobody can guess.
    pub tail: String,
    /// Larger and heavier.
    pub head: bool,
}

impl LabelLine {
    fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    fn port(lead: &str, name: String, port: String) -> Self {
        let tail = if port.is_empty() { String::new() } else { format!("  {port}") };
        Self { lead: lead.into(), text: name, tail, head: false }
    }

    pub(crate) fn whole(&self) -> String {
        format!("{}{}{}", self.lead, self.text, self.tail)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label {
    /// The most important first: a small label drops lines from the end.
    pub lines: Vec<LabelLine>,
    pub colour: Option<Rgb>,
    pub qr: Option<String>,
}

const LONGEST: usize = 200;

fn clean(text: &str) -> String {
    names::line(text, LONGEST)
}

/// Devices in the order someone meets them: racks from left to right, each from
/// the top down, then the rest.
struct Index<'a> {
    document: &'a Document,
    ordered: Vec<&'a Device>,
    rank: HashMap<&'a Id, usize>,
    ports: HashMap<&'a Id, HashMap<&'a Id, usize>>,
}

impl<'a> Index<'a> {
    fn new(document: &'a Document) -> Self {
        let racks: HashMap<&Id, usize> =
            racks_in_order(document).into_iter().enumerate().map(|(i, r)| (&r.id, i)).collect();
        let rack = |d: &Device| d.rack_id.as_ref().and_then(|r| racks.get(r)).copied().unwrap_or(racks.len());
        let mut ordered: Vec<&Device> = document.devices.iter().collect();
        ordered.sort_by_key(|d| (rack(d), std::cmp::Reverse(d.ru.unwrap_or(0))));
        let rank = ordered.iter().enumerate().map(|(i, d)| (&d.id, i)).collect();
        let ports = document
            .devices
            .iter()
            .map(|d| (&d.id, d.interfaces.iter().enumerate().map(|(i, p)| (&p.id, i)).collect()))
            .collect();
        Self { document, ordered, rank, ports }
    }

    fn device(&self, end: &PortRef) -> Option<&'a Device> {
        self.document.devices.get(end.device_id.as_str())
    }

    fn port(&self, end: &PortRef) -> (usize, String) {
        let at = self.ports.get(&end.device_id).and_then(|p| p.get(&end.iface_id)).copied();
        let name =
            at.and_then(|i| self.device(end)?.interfaces.get(i)).map_or(String::new(), |p| clean(&p.name));
        (at.unwrap_or(usize::MAX), name)
    }

    fn rack(&self, d: &Device) -> String {
        let rack = d.rack_id.as_ref().and_then(|r| self.document.racks.get(r.as_str()));
        rack.map_or(String::new(), |r| clean(&r.name))
    }

    fn rack_unit(&self, d: &Device) -> Option<LabelLine> {
        let rack = self.rack(d);
        (!rack.is_empty()).then(|| LabelLine::port("", rack, units(d)))
    }

    /// "HQ/28/RK001/SW01/Gi1/0/13", without places when the design has none.
    fn path(&self, d: &Device, port: &str) -> String {
        let path = device_path(self.document, d).unwrap_or_else(|| {
            let rack = self.rack(d);
            if rack.is_empty() { d.name.clone() } else { format!("{rack}/{}", d.name) }
        });
        let path = if port.is_empty() { path } else { format!("{path}/{port}") };
        names::line(&path, 300)
    }

    fn scoped(&self, scope: &LabelScope) -> Vec<&'a Device> {
        let racked =
            |d: &Device| d.rack_id.as_ref().is_some_and(|r| self.document.racks.contains(r.as_str()));
        let covers = |d: &&&Device| match scope {
            // A cloud or a laptop has nothing to stick a label on.
            LabelScope::All => racked(d),
            LabelScope::Rack(id) => d.rack_id.as_ref() == Some(id),
            LabelScope::Area(place) => {
                let rack = d.rack_id.as_ref().and_then(|r| self.document.racks.get(r.as_str()));
                rack.is_some_and(|r| area_of(self.document, r).map(|l| &l.id) == place.as_ref())
            }
            LabelScope::Devices(ids) => ids.contains(&d.id),
        };
        self.ordered.iter().filter(covers).copied().collect()
    }
}

fn units(d: &Device) -> String {
    let Some(ru) = d.ru else { return String::new() };
    if d.mount == Some(Mount::Rail) {
        return "0U".into();
    }
    match i64::from(d.ru_span.unwrap_or(1)) {
        span if span > 1 => format!("U{ru}-U{}", i64::from(ru) + span - 1),
        _ => format!("U{ru}"),
    }
}

/// What to print, in the order it is met at the racks. With `near_only`, a cable
/// that leaves the scope gets a label only at the end inside it.
pub fn labels(
    document: &Document,
    kind: Kind,
    scope: &LabelScope,
    fields: Fields,
    near_only: bool,
) -> Vec<Label> {
    let index = Index::new(document);
    let mut out = match kind {
        Kind::Cables => cables(&index, scope, fields, near_only),
        Kind::Devices => devices(&index, scope, fields),
        Kind::Ports => ports(&index, scope, fields),
    };
    // With every field off a label would be a blank sticker.
    out.retain(|l| l.qr.is_some() || !l.lines.is_empty());
    // Whatever comes first is the heading.
    out.iter_mut().filter_map(|l| l.lines.first_mut()).for_each(|l| l.head = true);
    out
}

fn cables(index: &Index, scope: &LabelScope, f: Fields, near_only: bool) -> Vec<Label> {
    let inside: HashSet<&Id> = index.scoped(scope).into_iter().map(|d| &d.id).collect();
    let mut runs: Vec<(&RackCable, &PortRef, &PortRef)> = Vec::new();
    for c in index.document.rack_cables.iter() {
        if index.device(&c.a_end).is_none() || index.device(&c.b_end).is_none() {
            continue;
        }
        let (a, b) = (inside.contains(&c.a_end.device_id), inside.contains(&c.b_end.device_id));
        if *scope != LabelScope::All && !a && !b {
            continue;
        }
        // The end at the rack someone stands at comes first.
        runs.push(if b && !a { (c, &c.b_end, &c.a_end) } else { (c, &c.a_end, &c.b_end) });
    }
    runs.sort_by_key(|(_, near, _)| (index.rank.get(&near.device_id).copied(), index.port(near).0));
    // A sticker goes on a cable that somebody has in their hand. Where all have the colours that NexMap
    // gives them, nobody has said how those look.
    let is_coloured =
        index.document.rack_cables.iter().any(|c| !nexmap_rack::joining::has_usual_colour(index.document, c));
    let mut out = Vec::new();
    for (c, near, far) in runs {
        let hue = colour::or(Some(&c.color), [0x6b, 0x72, 0x80]);
        let mut facts = Vec::new();
        if f.colour && is_coloured {
            facts.push(colour::name(hue).to_owned());
        }
        // The same of its kind: where nobody chose one, it is the usual one for its ports, and only
        // that of a power cord or of a breakout cable is certain by those.
        let is_certain =
            |k: &Facts| c.kind.is_some() || matches!(k.family(), Family::Power | Family::Breakout);
        let known = nexmap_rack::joining::facts(index.document, c).filter(|k| f.kind && is_certain(k));
        facts.extend(known.filter(|k| k.kind.is_some()).map(|k| k.words()));
        if let Some(feet) = c.length_ft.filter(|l| f.length && l.is_finite()) {
            let length = f.unit.text(feet);
            let is_estimated = c.is_estimated() == Some(true);
            facts.push(if is_estimated { format!("about {length}, estimated") } else { length });
        }
        let port = |at: &PortRef| index.device(at).and_then(|d| d.interface(at.iface_id.as_str()));
        let note = clean(&nexmap_rack::schedules::port_notes([port(near), port(far)]));
        let mut end = |from: &PortRef, to: &PortRef| {
            let (Some(d), Some(e)) = (index.device(from), index.device(to)) else { return };
            let ((_, d_port), (_, e_port)) = (index.port(from), index.port(to));
            let mut lines = Vec::new();
            let label = clean(c.label.as_deref().unwrap_or_default());
            if f.cable_label && !label.is_empty() {
                lines.push(LabelLine::new(label));
            }
            if f.near {
                lines.push(LabelLine::port("", clean(display_name(d)), d_port.clone()));
            }
            if f.far {
                lines.push(LabelLine::port("To ", clean(display_name(e)), e_port));
            }
            if f.note && !note.is_empty() {
                lines.push(LabelLine::new(note.clone()));
            }
            if !facts.is_empty() {
                lines.push(LabelLine::new(facts.join("  ")));
            }
            let module = d.interface(from.iface_id.as_str()).and_then(|p| p.module.as_deref());
            if let Some(module) = module.filter(|m| f.kind && !m.trim().is_empty()) {
                let name = nexmap_engine::fit::Module::find(module).map_or(module, |m| m.name);
                lines.push(LabelLine::new(clean(name)));
            }
            if f.rack_unit && f.near {
                lines.extend(index.rack_unit(d));
            }
            let other_rack = if e.rack_id == d.rack_id { String::new() } else { index.rack(e) };
            if f.rack_unit && f.far && (!other_rack.is_empty() || e.ru.is_some()) {
                let units = units(e);
                let tail = if other_rack.is_empty() { units } else { format!("  {units}") };
                lines.push(LabelLine { lead: "To ".into(), text: other_rack, tail, head: false });
            }
            out.push(Label {
                lines,
                colour: (f.colour && is_coloured).then_some(hue),
                qr: f.qr.then(|| index.path(d, &d_port)),
            });
        };
        end(near, far);
        if !near_only || inside.contains(&far.device_id) {
            end(far, near);
        }
    }
    out
}

fn devices(index: &Index, scope: &LabelScope, f: Fields) -> Vec<Label> {
    let label = |d: &Device| {
        let mut lines = vec![LabelLine::new(clean(display_name(d)))];
        if f.rack_unit {
            lines.extend(index.rack_unit(d));
        }
        let make = [&d.vendor, &d.model].map(|t| t.as_deref().unwrap_or_default()).join(" ");
        let make = clean(&make);
        if f.model && !make.is_empty() {
            lines.push(LabelLine::new(make));
        }
        let tag = clean(d.asset_tag.as_deref().unwrap_or_default());
        if f.asset_tag && !tag.is_empty() {
            lines.push(LabelLine { lead: "Asset ".into(), ..LabelLine::new(tag) });
        }
        Label { lines, colour: None, qr: f.qr.then(|| index.path(d, "")) }
    };
    index.scoped(scope).into_iter().map(label).collect()
}

fn ports(index: &Index, scope: &LabelScope, f: Fields) -> Vec<Label> {
    let mut far_of: HashMap<(&Id, &Id), &PortRef> = HashMap::new();
    for c in index.document.rack_cables.iter() {
        far_of.insert((&c.a_end.device_id, &c.a_end.iface_id), &c.b_end);
        far_of.insert((&c.b_end.device_id, &c.b_end.iface_id), &c.a_end);
    }
    let mut out = Vec::new();
    for d in index.scoped(scope).into_iter().filter(|d| d.device_type == DeviceType::PatchPanel) {
        // Its rear side is the same circuit, so only the jack gets a label.
        for p in d.interfaces.iter().filter(|p| nexmap_rack::parts::own_side(d, p) == Side::Front) {
            // A panel port is named for where its fixed run goes: the cable at the
            // rear. One drawn without a rear only has the cable in the jack.
            let rear = wired_through(d, p).and_then(|r| far_of.get(&(&d.id, &r.id)));
            let far = rear.or_else(|| far_of.get(&(&d.id, &p.id))).copied();
            let to = far.and_then(|end| Some((index.device(end)?, index.port(end).1)));
            if to.is_none() && !f.unused {
                continue;
            }
            let name = clean(&p.name);
            let mut lines = vec![LabelLine::new(name.clone())];
            if let Some((e, port)) = to.filter(|_| f.goes_to) {
                lines.push(LabelLine::port("To ", clean(display_name(e)), port));
            }
            if f.panel {
                lines.push(LabelLine::new(clean(display_name(d))));
            }
            if f.rack_unit {
                lines.extend(index.rack_unit(d));
            }
            out.push(Label { lines, colour: None, qr: f.qr.then(|| index.path(d, &name)) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Face, Location, LocationKind, Rack};

    use super::*;
    use crate::testing::{device, port};

    fn design() -> Document {
        let mut d = Document::new("t");
        d.racks.extend([
            Rack { id: "rb".into(), order: Some(1.), ..Rack::new("Rack B", 42) },
            Rack {
                id: "ra".into(),
                order: Some(0.),
                location_id: Some("room".into()),
                ..Rack::new("Rack A", 42)
            },
        ]);
        d.locations.extend([
            Location { id: "site".into(), ..Location::new("HQ", LocationKind::Site) },
            Location {
                id: "room".into(),
                parent_id: Some("site".into()),
                ..Location::new("28", LocationKind::Room)
            },
        ]);
        let mut add = |id: &str, name: &str, kind, rack: Option<(&str, i32)>, edit: &dyn Fn(&mut Device)| {
            let mut x = Device { name: name.into(), ..device(&d, id, kind, 0., 0.) };
            if let Some((rack, ru)) = rack {
                (x.rack_id, x.ru) = (Some(rack.into()), Some(ru));
            }
            edit(&mut x);
            d.devices.insert(x);
        };
        add("b1", "B-SW", DeviceType::Switch, Some(("rb", 5)), &|x| x.interfaces = vec![port("p1", "Gi0/1")]);
        add("a1", "SW01", DeviceType::Switch, Some(("ra", 10)), &|x| {
            x.ru_span = Some(2);
            (x.vendor, x.model, x.asset_tag) =
                (Some("Cisco".into()), Some("C9300".into()), Some("NX-7".into()));
            x.interfaces = vec![port("p1", "Gi1/0/1"), port("p2", "Gi1/0/2")];
        });
        add("pp", "PP01", DeviceType::PatchPanel, Some(("ra", 20)), &|x| {
            let mut front = port("f1", "01");
            front.through_to = Some("r1".into());
            let mut rear = port("r1", "01");
            (rear.through_to, rear.side) = (Some("f1".into()), Some(Face::Rear));
            x.interfaces = vec![front, rear, port("f2", "02")];
        });
        add("ap", "AP-1", DeviceType::AccessPoint, None, &|x| x.interfaces = vec![port("e", "eth0")]);
        let end = |d: &str, p: &str| PortRef { device_id: d.into(), iface_id: p.into() };
        let cable =
            |id: &str, a, b, colour: &str| RackCable { id: id.into(), ..RackCable::new(a, b, colour) };
        d.rack_cables.extend([
            RackCable {
                label: Some("X-1".into()),
                length_ft: Some(10.),
                kind: Some(nexmap_model::CableKind::Cat6),
                ..cable("c1", end("b1", "p1"), end("a1", "p2"), "#2563eb")
            },
            cable("c2", end("pp", "f1"), end("a1", "p1"), "#ffffff"),
            cable("c3", end("ap", "e"), end("pp", "r1"), "#16a34a"),
        ]);
        d
    }

    fn text(l: &Label) -> Vec<String> {
        l.lines.iter().map(LabelLine::whole).collect()
    }

    fn all(kind: Kind) -> Vec<Label> {
        labels(&design(), kind, &LabelScope::All, Fields::default(), false)
    }

    #[test]
    fn a_cable_has_a_label_at_each_end() {
        let all = all(Kind::Cables);
        assert_eq!(all.len(), 6);
        let own: Vec<Vec<String>> = all.iter().map(text).filter(|t| t[0] == "X-1").collect();
        assert_eq!(
            own[0],
            [
                "X-1",
                "B-SW  Gi0/1",
                "To SW01  Gi1/0/2",
                "Blue  Cat 6  3.05 m",
                "Rack B  U5",
                "To Rack A  U10-U11"
            ]
        );
        assert_eq!(
            own[1],
            [
                "X-1",
                "SW01  Gi1/0/2",
                "To B-SW  Gi0/1",
                "Blue  Cat 6  3.05 m",
                "Rack A  U10-U11",
                "To Rack B  U5"
            ]
        );
    }

    /// Nobody said that the cables are blue, or how long they are, and a label goes on the real one.
    #[test]
    fn a_label_says_what_is_a_guess() {
        let mut d = design();
        let facts = |d: &Document| {
            let all = labels(d, Kind::Cables, &LabelScope::All, Fields::default(), false);
            let own = all.iter().map(text).find(|t| t[0] == "X-1").unwrap();
            own[3].clone()
        };
        let stripes = |d: &Document| {
            let all = labels(d, Kind::Cables, &LabelScope::All, Fields::default(), false);
            all.iter().filter(|l| l.colour.is_some()).count()
        };
        assert_eq!(facts(&d), "Blue  Cat 6  3.05 m", "others have a colour of their own, so this is meant");
        assert_eq!(stripes(&d), 6);
        for id in ["c1", "c2", "c3"] {
            d.rack_cables.update(id, |c| (c.estimated_ft, c.color) = (c.length_ft, "#2563eb".into()));
        }
        assert_eq!(facts(&d), "Cat 6  about 3.05 m, estimated");
        assert_eq!(stripes(&d), 0, "no stripe of a colour that nobody has said");
        d.rack_cables.update("c1", |c| c.kind = None);
        assert_eq!(facts(&d), "about 3.05 m, estimated", "nobody has said the kind either");
    }

    #[test]
    fn a_rack_starts_from_its_own_end_and_can_leave_the_far_one_out() {
        let d = design();
        let near = labels(&d, Kind::Cables, &LabelScope::Rack("ra".into()), Fields::default(), true);
        let own: Vec<_> = near.iter().map(text).filter(|t| t[0] == "X-1").collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0][1], "SW01  Gi1/0/2");
        let ap = LabelScope::Devices(["ap".into()].into());
        assert_eq!(labels(&d, Kind::Cables, &ap, Fields::default(), false).len(), 2);
    }

    #[test]
    fn a_cable_without_a_label_leads_with_its_end_and_a_broken_one_is_skipped() {
        assert!(all(Kind::Cables).iter().any(|l| l.lines[0].whole() == "PP01  01" && l.lines[0].head));
        let mut d = design();
        d.rack_cables.update("c1", |c| c.b_end.device_id = "nope".into());
        assert_eq!(labels(&d, Kind::Cables, &LabelScope::All, Fields::default(), false).len(), 4);
    }

    #[test]
    fn devices_come_rack_by_rack_from_the_top() {
        let all = all(Kind::Devices);
        assert_eq!(
            all.iter().map(|l| l.lines[0].text.as_str()).collect::<Vec<_>>(),
            ["PP01", "SW01", "B-SW"]
        );
        assert_eq!(text(&all[1]), ["SW01", "Rack A  U10-U11", "Cisco C9300", "Asset NX-7"]);
    }

    #[test]
    fn a_panel_port_names_where_the_run_behind_it_goes() {
        let ports = all(Kind::Ports);
        assert_eq!(
            ports.iter().map(text).collect::<Vec<_>>(),
            [vec!["01", "To AP-1  eth0", "PP01", "Rack A  U20"], vec!["02", "PP01", "Rack A  U20"],]
        );
        let used = Fields { unused: false, ..Fields::default() };
        assert_eq!(labels(&design(), Kind::Ports, &LabelScope::All, used, false).len(), 1);
    }

    #[test]
    fn the_code_holds_the_full_path() {
        let f = Fields { qr: true, ..Fields::default() };
        let all = labels(&design(), Kind::Cables, &LabelScope::All, f, false);
        assert!(all.iter().any(|l| l.qr.as_deref() == Some("HQ/28/Rack A/SW01/Gi1/0/1")));
    }

    #[test]
    fn labels_of_one_area_are_those_of_its_racks() {
        let mut d = Document::new("t");
        nexmap_rack::templates::template("site-company").unwrap().add_to(&mut d);
        let place = d.locations.iter().find(|l| l.name == "Reception").map(|l| l.id.clone());
        let names = |scope: LabelScope| labels(&d, Kind::Devices, &scope, Fields::default(), false).len();
        assert_eq!((names(LabelScope::All), names(LabelScope::Area(place.clone()))), (13, 4));
        assert_eq!(names(LabelScope::Area(None)), 0);
        // The two cables to the server room are labelled at this end only, if asked.
        let ends =
            |near| labels(&d, Kind::Cables, &LabelScope::Area(place.clone()), Fields::default(), near).len();
        assert_eq!((ends(false), ends(true)), (20, 18));
    }
}
