//! Lists for a spreadsheet.

use nexmap_engine::{LengthUnit, fit::Module};
use nexmap_model::{Document, Face, Id, PortRef, guard_cell};
use nexmap_rack::{
    buying::{Buying, Line, Sort, There, buying},
    schedules::{self, Scope as RackScope},
    trace::compare_with_diagram,
};

use crate::{
    Export,
    diagram::Scope,
    names::{self, filled},
    rules,
};

/// A cell that a spreadsheet shows as text, so that opening the file cannot run anything.
pub fn cell(text: &str) -> String {
    let text: String = text.chars().filter(|c| *c != '\0').collect();
    let mut out = guard_cell(&text);
    if out.contains([',', '"', '\n', '\r', ';', '\t']) {
        out = format!("\"{}\"", out.replace('"', "\"\""));
    }
    out
}

fn table<'a>(titles: &[&str], rows: impl IntoIterator<Item = Vec<&'a str>>) -> String {
    let line = |cells: &[&str]| cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",");
    let mut lines = vec![line(titles)];
    lines.extend(rows.into_iter().map(|r| line(&r)));
    lines.join("\r\n") + "\r\n"
}

fn file(document: &Document, suffix: &str, text: String) -> Export {
    Export {
        file_name: names::file_name(&format!("{} {suffix}", document.project.name), "csv"),
        media_type: "text/csv",
        // The mark tells Excel that the text is UTF-8.
        bytes: format!("\u{feff}{text}").into_bytes(),
        notes: Vec::new(),
    }
}

/// A list made elsewhere, as a file.
pub(crate) fn list(document: &Document, suffix: &str, titles: &[&str], rows: &[Vec<String>]) -> Export {
    file(document, suffix, table(titles, rows.iter().map(|r| r.iter().map(String::as_str).collect())))
}

fn own(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default()
}

fn covers(scope: &Scope, id: &Id) -> bool {
    match scope {
        Scope::Whole => true,
        Scope::Only(ids) => ids.contains(id),
    }
}

/// Columns that not everybody who gets a list should have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    People,
    Purchase,
    Notes,
}

impl Group {
    pub const ALL: [Self; 3] = [Self::People, Self::Purchase, Self::Notes];

    pub fn of(title: &str) -> Option<Self> {
        Some(match title {
            "owner" | "looked_after_by" => Self::People,
            "serial" | "asset_tag" | "warranty_expiry" | "circuit_id" | "price_usd" => Self::Purchase,
            "notes" | "port_note" => Self::Notes,
            _ => return None,
        })
    }
}

/// The list without the columns of these groups.
pub fn without(list: Export, groups: &[Group]) -> Export {
    let text = String::from_utf8_lossy(&list.bytes);
    // Every quote is closed in what we write, so a comma or an end of line outside of them ends a cell.
    let mut rows: Vec<Vec<&str>> = vec![Vec::new()];
    let (mut from, mut quoted) = (0, false);
    for (at, letter) in text.char_indices() {
        match letter {
            '"' => quoted = !quoted,
            ',' | '\n' if !quoted => {
                let cell = text[from..at].trim_end_matches('\r');
                rows.last_mut().expect("never empty").push(cell);
                from = at + 1;
                if letter == '\n' {
                    rows.push(Vec::new());
                }
            }
            _ => {}
        }
    }
    let title = |cell: &&str| Group::of(cell.trim_start_matches('\u{feff}'));
    let keep: Vec<bool> =
        rows[0].iter().map(|cell| title(cell).is_none_or(|own| !groups.contains(&own))).collect();
    let line = |row: &Vec<&str>| {
        let kept = row.iter().zip(&keep).filter(|(_, keep)| **keep);
        kept.map(|(cell, _)| *cell).collect::<Vec<_>>().join(",")
    };
    // The last line ends too, so there is an empty row after it.
    let bytes = rows.iter().map(line).collect::<Vec<_>>().join("\r\n").into_bytes();
    Export { bytes, ..list }
}

/// Every device. The columns are the ones the CSV import reads.
pub fn inventory(document: &Document, scope: &Scope) -> Export {
    let titles = [
        "name",
        "type",
        "vendor",
        "model",
        "role",
        "location",
        "management_ip",
        "status",
        "serial",
        "asset_tag",
        "owner",
        "warranty_expiry",
        "notes",
        "look",
        // Last, so that whoever counts the columns of this list finds the others where they were.
        "place",
    ];
    let located = nexmap_plan::places::Located::of(document);
    let rows = document.devices.iter().filter(|d| covers(scope, &d.id)).map(|d| {
        vec![
            d.name.as_str(),
            d.device_type.label(),
            own(&d.vendor),
            own(&d.model),
            own(&d.role),
            own(&d.location),
            own(&d.management_ip),
            d.status.as_ref().map_or("", |s| s.as_str()),
            own(&d.serial),
            own(&d.asset_tag),
            own(&d.owner),
            own(&d.warranty_expiry),
            own(&d.notes),
            // The usual look goes without saying. One from a newer version is kept as it is.
            d.known_look().map_or(d.look_word().unwrap_or_default(), |look| look.label),
            located.put(&d.id).unwrap_or_default(),
        ]
    });
    file(document, "inventory", table(&titles, rows))
}

/// Every link, by the names of its devices.
pub fn links(document: &Document, scope: &Scope) -> Export {
    let titles = [
        "name",
        "source",
        "source_interface",
        "target",
        "target_interface",
        "type",
        "bandwidth",
        "vlan",
        "native_vlan",
        "mode",
        "lacp",
        "circuit_id",
    ];
    let links =
        || document.links.iter().filter(|l| covers(scope, &l.source_id) && covers(scope, &l.target_id));
    let rows = links().map(|l| {
        let end = |id: &Id, iface: Option<&Id>, typed: &'_ Option<String>| {
            let device = document.devices.get(id.as_str());
            let port = iface.and_then(|i| device?.interface(i.as_str())).map(|i| i.name.clone());
            let port = filled(port.as_deref()).map(str::to_owned).or(typed.clone()).unwrap_or_default();
            (device.map_or("", |d| d.name.as_str()), port)
        };
        let (a, a_port) = end(&l.source_id, l.source_iface_id.as_ref(), &l.source_interface);
        let (b, b_port) = end(&l.target_id, l.target_iface_id.as_ref(), &l.target_interface);
        let mode = l.mode.as_ref().map_or("", |m| m.as_str());
        [own(&l.name), a, &a_port, b, &b_port, own(&l.link_type), own(&l.bandwidth), own(&l.vlan)]
            .into_iter()
            .chain([own(&l.native_vlan), mode, own(&l.lacp), own(&l.circuit_id)])
            .map(str::to_owned)
            .collect::<Vec<String>>()
    });
    let mut rows: Vec<Vec<String>> = rows.collect();
    // A column more, but only where a cable says something else than its link.
    let cables = other_cables(document);
    let mut titles = titles.to_vec();
    if links().any(|l| cables.contains_key(&l.id)) {
        titles.push("cable_in_the_racks");
        rows.iter_mut()
            .zip(links())
            .for_each(|(row, l)| row.push(cables.get(&l.id).cloned().unwrap_or_default()));
    }
    file(document, "links", table(&titles, borrow(&rows)))
}

/// Where the cable of a link runs, for each link that says something else: "sw-1 Gi1/0/5 to ap-1 eth0".
fn other_cables(document: &Document) -> std::collections::HashMap<Id, String> {
    if document.links.is_empty() || document.rack_cables.is_empty() {
        return Default::default();
    }
    let found = compare_with_diagram(document);
    let end = |at: &PortRef| {
        let device = document.devices.get(at.device_id.as_str());
        let port = device.and_then(|d| d.interface(at.iface_id.as_str()));
        let name = device.map_or("", |d| d.name.as_str());
        format!("{name} {}", port.map_or("", |p| p.name.as_str())).trim().to_owned()
    };
    let moved = found.moved.iter().chain(&found.elsewhere);
    let moved = moved.map(|(id, run)| (id.clone(), format!("{} to {}", end(&run.a), end(&run.b))));
    let second = found.left_over.iter().map(|(id, _)| (id.clone(), "another link has its port".to_owned()));
    moved.chain(second).collect()
}

/// Every port, by the name of its device, with its connector and the module in it.
pub fn ports(document: &Document, scope: &Scope) -> Export {
    let titles =
        ["device", "port", "connector", "module", "speed", "vlan", "ip_address", "side", "part", "notes"];
    let mut rows = Vec::new();
    for device in document.devices.iter().filter(|d| covers(scope, &d.id)) {
        let parts: std::collections::HashMap<&str, &str> =
            device.parts.iter().map(|p| (p.id.as_str(), nexmap_rack::parts::title(p))).collect();
        rows.extend(device.interfaces.iter().map(|port| {
            let module = own(&port.module);
            vec![
                device.name.clone(),
                port.name.clone(),
                own(&port.kind).to_owned(),
                Module::find(module).map_or(module, |m| m.name).to_owned(),
                own(&port.speed).to_owned(),
                port.vlan.map(|v| v.to_string()).unwrap_or_default(),
                own(&port.ip).to_owned(),
                if port.side == Some(Face::Rear) { "rear" } else { "front" }.to_owned(),
                port.part_id
                    .as_ref()
                    .and_then(|id| parts.get(id.as_str()))
                    .copied()
                    .unwrap_or_default()
                    .into(),
                own(&port.notes).to_owned(),
            ]
        }));
    }
    file(document, "ports", table(&titles, borrow(&rows)))
}

fn borrow(rows: &[Vec<String>]) -> impl Iterator<Item = Vec<&str>> {
    rows.iter().map(|r| r.iter().map(String::as_str).collect())
}

/// Every declared rule, with a row for each thing that breaks it. Always the whole
/// design.
pub fn rules(document: &Document) -> Export {
    let report = rules::report(document);
    let rows = report.iter().flat_map(|e| {
        let status = e.status.label();
        let row = move |object, reason| vec![e.label.as_str(), e.kind.as_str(), status, object, reason];
        let mut rows: Vec<_> = e.offenders.iter().map(|o| row(o.name.as_str(), o.reason.as_str())).collect();
        if rows.is_empty() {
            rows.push(row("", e.detail.as_str()));
        }
        rows
    });
    file(document, "rules", table(&["rule", "kind", "status", "object", "reason"], rows))
}

/// "cables", or "CR1-A cables" for one rack.
pub fn suffix(document: &Document, scope: RackScope, what: &str) -> String {
    let rack = match scope {
        RackScope::Rack(id) => document.racks.get(id).map(|r| r.name.clone()),
        RackScope::Area(id) => Some(nexmap_rack::areas::name(document, id.map(Id::from).as_ref())),
        RackScope::All => None,
    };
    rack.map_or(what.to_owned(), |r| format!("{} {what}", names::line(&r, 60)))
}

/// Every patch cable: rack, unit and port at both ends, colour, label and length.
pub fn cable_schedule(document: &Document, scope: RackScope, unit: LengthUnit) -> Export {
    let length = format!("length_{}", unit.short());
    let titles = [
        "color",
        "label",
        "from",
        "from_rack",
        "from_u",
        "to",
        "to_rack",
        "to_u",
        "cross_rack",
        "vlan",
        &length,
        "length_estimated",
        "route",
        "from_path",
        "to_path",
        "from_room",
        "to_room",
        "kind",
        "modules",
        "feed",
        "port_note",
        "notes",
        // Nobody has said it: it goes by the ports.
        "kind_guessed",
    ];
    let rows = schedules::cable_rows(document, scope, unit);
    let rows = rows.iter().map(|r| {
        vec![
            r.colour.as_str(),
            &r.label,
            &r.from,
            &r.from_rack,
            &r.from_units,
            &r.to,
            &r.to_rack,
            &r.to_units,
            &r.cross_rack,
            &r.vlan,
            &r.length,
            if r.is_estimated { "yes" } else { "" },
            &r.route,
            &r.from_path,
            &r.to_path,
            &r.from_area,
            &r.to_area,
            &r.kind,
            &r.modules,
            &r.feed,
            &r.port_note,
            &r.note,
            if r.kind_said || r.kind.is_empty() { "" } else { "yes" },
        ]
    });
    file(document, &suffix(document, scope, "cables"), table(&titles, rows))
}

/// Every room with what it holds. Empty without rooms.
pub fn areas(document: &Document) -> Export {
    let number = |n: f64| if n > 0. { format!("{}", (n * 10.).round() / 10.) } else { String::new() };
    let rows: Vec<Vec<String>> = nexmap_rack::areas::area_rows(document)
        .into_iter()
        .map(|r| {
            let racks = r.racks.iter().filter_map(|id| Some(document.racks.get(id.as_str())?.name.as_str()));
            vec![
                r.name,
                r.within,
                racks.collect::<Vec<_>>().join("; "),
                r.on_wall.to_string(),
                r.used.to_string(),
                r.height.to_string(),
                number(r.watts),
                number(r.weight_kg),
                r.runs.to_string(),
                r.unmeasured.to_string(),
                r.note,
            ]
        })
        .collect();
    let titles = [
        "room",
        "in",
        "racks",
        "on_a_wall",
        "units_used",
        "units",
        "watts",
        "weight_kg",
        "cables_to_other_rooms",
        "of_those_without_length",
        "note",
    ];
    file(document, "rooms", table(&titles, borrow(&rows)))
}

/// Which outlet every power cord goes to.
pub fn power_cords(document: &Document, scope: RackScope) -> Export {
    let rows = schedules::power_cord_rows(document, scope);
    let rows =
        rows.iter().map(|r| vec![r.rack.as_str(), &r.device, &r.units, &r.feed, &r.strip, &r.outlet, r.cord]);
    // A list that is ordered by has to say itself what is not in it.
    let left = schedules::strip_cords_words(schedules::strips_without_cord(document, scope));
    let rows = rows.chain(left.iter().map(|words| vec!["", words, "", "", "", "", ""]));
    let text = table(&["rack", "device", "u", "feed", "strip", "outlet", "cord"], rows);
    let mut made = file(document, &suffix(document, scope, "power cords"), text);
    made.notes.extend(left);
    made
}

/// The load on every power strip and UPS, now and if the other feed fails.
pub fn power_sources(document: &Document, scope: RackScope) -> Export {
    let rows = schedules::power_source_rows(document, scope);
    let rows = rows
        .iter()
        .map(|r| vec![r.rack.as_str(), &r.source, &r.feed, &r.rating, &r.load, &r.failover, &r.status]);
    let text =
        table(&["rack", "source", "feed", "rating", "load", "load_if_other_feed_fails", "status"], rows);
    file(document, &suffix(document, scope, "power strips"), text)
}

/// The titles of a parts list that every one has. The others are only there where something is in them.
const PARTS: [&str; 6] = ["quantity", "vendor", "model", "type", "watts", "weight_kg"];

/// A parts list for whoever wants to know what is in the design: one row for each make and model with
/// a total, for each kind of module and cable, and for what somebody added.
pub fn bill_of_materials(document: &Document, scope: RackScope, unit: LengthUnit) -> Export {
    parts_list(document, scope, &buying(document, scope, &There::Nothing, unit), unit, false)
}

/// The same for ordering, with what is there already, what is in stock and what is left to order.
pub fn what_to_order(document: &Document, scope: RackScope, there: &There, unit: LengthUnit) -> Export {
    // Stock is kept for all racks together, so one of them has nothing left to order by itself.
    parts_list(document, scope, &buying(document, scope, there, unit), unit, scope == RackScope::All)
}

fn parts_list(
    document: &Document,
    scope: RackScope,
    list: &Buying,
    unit: LengthUnit,
    to_order: bool,
) -> Export {
    let number = |n: f64| if n > 0. { format!("{}", (n * 100.).round() / 100.) } else { String::new() };
    let length = format!("length_{}", unit.short());
    let mut titles: Vec<&str> = PARTS.to_vec();
    titles.extend(["price_usd", &length, "colour", "unit", "there", "in_stock", "spare", "to_order", "note"]);
    let in_unit = |line: &Line, amount: f64| {
        let amount = if line.is_by_length() { unit.of_feet(amount) } else { amount };
        ((amount * 100.).round() / 100.).to_string()
    };
    let row = |line: &Line| {
        let what = &line.key;
        // Without a model, what it is called is all there is to order by.
        let is_named = what.sort != Sort::Gear || line.has_model;
        let typed =
            |amount: Option<f64>| amount.filter(|_| to_order).map(|n| in_unit(line, n)).unwrap_or_default();
        let note = [line.remark(), line.note.clone()];
        vec![
            in_unit(line, line.needed),
            what.vendor.clone(),
            if is_named { what.model.clone() } else { String::new() },
            if is_named { what.kind.clone() } else { what.model.clone() },
            number(line.watts),
            number(line.weight_kg),
            line.price_usd.map(number).unwrap_or_default(),
            what.length_ft().map(|feet| unit.number(feet)).unwrap_or_default(),
            what.colour.to_lowercase(),
            if line.is_by_length() { unit.short().to_owned() } else { String::new() },
            list.there.as_ref().map(|_| in_unit(line, line.there)).unwrap_or_default(),
            typed(line.have),
            typed(line.spare),
            typed(Some(line.to_order())),
            note.into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", "),
        ]
    };
    // Whoever gets the parts of a design has no use for a line that is on it no longer.
    let mut rows: Vec<Vec<String>> = list.lines.iter().filter(|l| to_order || !l.is_gone).map(row).collect();
    let is_only_gear = list.lines.iter().all(|l| l.key.sort == Sort::Gear);
    let has_racks = list.lines.iter().any(|l| l.key.sort == Sort::Rack && !l.is_gone);
    let total = match (list.priced, list.quantity) {
        (p, q) if (p == q || p == 0) && is_only_gear => "Total".to_owned(),
        (p, q) if (p == q || p == 0) && has_racks => "Total without racks, modules and cables".to_owned(),
        (p, q) if p == q || p == 0 => "Total without modules and cables".to_owned(),
        // A sum of some prices must not pass for the cost of everything.
        (p, q) => format!("Total ({p} of {q} units have a price)"),
    };
    // Whoever orders by the file sees no window beside it.
    let elsewhere = schedules::elsewhere_words(scope, list.elsewhere);
    let only = (scope != RackScope::All).then(|| {
        format!(
            "{} only. What is left to order is in the list of all racks.",
            suffix(document, scope, "").trim()
        )
    });
    let colours = list.about_colours().map(str::to_owned);
    for words in only.iter().chain(&elsewhere).chain(&list.left_out).chain(&colours) {
        let mut said = vec![String::new(), words.clone()];
        said.resize(titles.len(), String::new());
        rows.push(said);
    }
    let mut sum = vec![
        list.quantity.to_string(),
        total,
        String::new(),
        String::new(),
        number(list.watts),
        number(list.weight_kg),
        number(list.price_usd),
    ];
    sum.resize(titles.len(), String::new());
    rows.push(sum);
    // An empty column only asks for what nobody has said.
    let empty: Vec<bool> = (0..titles.len())
        .map(|i| i >= PARTS.len() && titles[i] != length && rows.iter().all(|row| row[i].is_empty()))
        .collect();
    let kept = |cells: Vec<String>| cells.into_iter().zip(&empty).filter(|(_, e)| !**e).map(|(cell, _)| cell);
    let mut rows: Vec<Vec<String>> = rows.into_iter().map(|row| kept(row).collect()).collect();
    let mut titles: Vec<&str> =
        titles.into_iter().zip(&empty).filter(|(_, e)| !**e).map(|(t, _)| t).collect();
    // What the list is for comes first.
    if let Some(at) = titles.iter().position(|t| *t == "to_order") {
        titles[..=at].rotate_right(1);
        rows.iter_mut().for_each(|row| row[..=at].rotate_right(1));
    }
    let name = suffix(document, scope, "bill of materials");
    let mut made = file(document, &name, table(&titles, borrow(&rows)));
    made.notes = list.there.iter().filter(|_| to_order).chain(&list.left_out).cloned().collect();
    made
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::office;

    fn text(export: Export) -> String {
        String::from_utf8(export.bytes).unwrap()
    }

    #[test]
    fn a_cell_that_would_run_is_made_inert() {
        for bad in ["=1+1", "+1", "-1", "@SUM(A1)", "\t=1", "\r=1", "＝1", "=cmd|' /C calc'!A0"] {
            assert!(cell(bad).trim_start_matches('"').starts_with('\''), "{bad:?}");
        }
        assert_eq!(cell("\0=1"), "'=1");
        assert_eq!(cell("x;=1+1;"), "\"x;'=1+1;\"");
        assert_eq!(cell("a,\"b\"\nc"), "\"a,\"\"b\"\"\nc\"");
        assert_eq!((cell("sw-01"), cell("10.0.0.1/24")), ("sw-01".into(), "10.0.0.1/24".into()));
    }

    #[test]
    fn a_list_can_go_without_some_of_its_columns() {
        let mut d = office();
        d.devices.update("fw-01", |x| {
            (x.owner, x.serial) = (Some("Ada, at the desk".into()), Some("SN-1".into()));
            x.notes = Some("two \"lines\",\nof it".into());
        });
        let made = || inventory(&d, &Scope::Whole);
        assert_eq!(without(made(), &[]).bytes, made().bytes);
        let fewer = text(without(made(), &[Group::People, Group::Notes]));
        assert!(fewer.contains("SN-1") && !fewer.contains("Ada") && !fewer.contains("lines"));
        assert_eq!(fewer.lines().count(), 1 + d.devices.len());
        assert!(fewer.lines().next().unwrap().ends_with("serial,asset_tag,warranty_expiry,look,place"));
        assert_eq!(fewer.lines().nth(1).unwrap().split(',').count(), 13);
    }

    #[test]
    fn the_inventory_keeps_addresses_as_entered_and_follows_the_selection() {
        let mut d = office();
        d.devices.update("fw-01", |x| x.management_ip = Some("10.20.99.2/24".into()));
        let all = text(inventory(&d, &Scope::Whole));
        assert_eq!(all.lines().count(), 1 + d.devices.len());
        assert!(all.contains("fw-01,Firewall,Juniper,SRX345,firewall,Harbour Street,10.20.99.2/24,,"));
        d.devices.update("core-01", |x| x.look = Some("chassis".into()));
        let looks = text(inventory(&d, &Scope::Whole));
        assert!(looks.lines().any(|l| l.starts_with("core-01,") && l.ends_with(",Chassis,HQ")), "{looks}");
        let some = Scope::Only(["fw-01".into(), "core-01".into()].into());
        assert_eq!(text(inventory(&d, &some)).lines().count(), 3);
        let links = text(links(&d, &some));
        assert_eq!(
            links.lines().nth(1),
            Some(",fw-01,ge-0/0/1,core-01,Twe1/0/1,,10G,\"10,20,30,40,99\",99,trunk,,")
        );
    }

    #[test]
    fn rack_lists_name_the_rack_they_cover() {
        let d = office();
        let one = cable_schedule(&d, RackScope::Rack("ra"), LengthUnit::Metres);
        assert_eq!(one.file_name, "Harbour Street CR1-A cables.csv");
        assert!(text(one).contains("CR1-B"));
        let mut one = d.clone();
        one.rack_cables.retain(|c| c.length_ft == Some(3.));
        let length = |unit| {
            let text = text(cable_schedule(&one, RackScope::All, unit));
            let mut rows = text.trim_start_matches('\u{feff}').lines();
            let at = rows.next()?.split(',').position(|h| h == format!("length_{}", unit.short()))?;
            Some(rows.next()?.split(',').nth(at)?.to_owned())
        };
        assert_eq!(
            (length(LengthUnit::Feet), length(LengthUnit::Metres)),
            (Some("3".into()), Some("0.91".into()))
        );
        assert_eq!(
            text(cable_schedule(&d, RackScope::All, LengthUnit::Metres)).lines().count(),
            1 + d.rack_cables.len()
        );
        assert!(text(power_cords(&d, RackScope::All)).contains("pdu-a-a"));
        assert!(text(power_sources(&d, RackScope::All)).contains("16 A × 230 V"));
        let bom = text(bill_of_materials(&d, RackScope::All, LengthUnit::Metres));
        assert!(bom.lines().last().unwrap().contains("units have a price"), "{bom}");
        assert!(bom.contains(",price_usd,"));
        let ids: Vec<_> = d.devices.ids().cloned().collect();
        let mut free = d.clone();
        for id in ids {
            free.devices.update(id.as_str(), |d| d.price_usd = None);
        }
        let bom = text(bill_of_materials(&free, RackScope::All, LengthUnit::Metres));
        assert!(!bom.contains("price"), "a column nothing fills: {bom}");
        let cells = |line: &str| line.split(',').count();
        assert!(bom.lines().last().unwrap().contains("Total") && bom.lines().next().map(cells) == Some(9));
        assert!(bom.lines().next().unwrap().ends_with("weight_kg,length_m,colour,note"), "{bom}");
    }

    /// The person who buys reads the type where there is no model, and sees which cords nobody drew.
    #[test]
    fn a_parts_list_can_be_ordered_from() {
        let mut d = Document::new("Shop");
        d.racks.insert(nexmap_model::Rack { id: "r1".into(), ..nexmap_model::Rack::new("Rack 1", 24) });
        for (i, key) in ["cable-mgr", "blank", "sw-48", "pdu-1u"].iter().enumerate() {
            let gear = nexmap_rack::catalogue::gear(key).unwrap();
            nexmap_rack::placement::mount_new(&mut d, gear, "r1", &gear.slot(1 + i as i32, 1)).unwrap();
        }
        let bom = text(bill_of_materials(&d, RackScope::Rack("r1"), LengthUnit::Metres));
        for want in ["1,,,Cable manager (1U),", "1,,,Blanking panel (1U),", "1,,,48-port switch,"] {
            assert!(bom.contains(want), "{want}: {bom}");
        }
        assert!(!bom.contains("Node"), "{bom}");
        d.devices.insert(nexmap_model::Device {
            rack_id: Some("r1".into()),
            ru: Some(9),
            ..nexmap_model::Device::new(nexmap_model::DeviceType::Server, 0., 0., "l".into())
        });
        let bom = text(bill_of_materials(&d, RackScope::All, LengthUnit::Metres));
        assert!(bom.contains(",Cable,") && bom.contains(",black,") && bom.contains("not drawn yet"), "{bom}");
    }

    /// Who orders sees what is there, what is in stock and what is left. Whoever only gets the parts of
    /// the design sees none of that, and still what somebody added.
    #[test]
    fn a_list_to_order_from_has_what_is_left_to_order() {
        use nexmap_rack::buying::{Typed, add_line, write};
        let unit = LengthUnit::Metres;
        let then = office();
        let mut d = then.clone();
        d.devices.insert(nexmap_model::Device {
            model: Some("X9".into()),
            ..nexmap_model::Device::new(nexmap_model::DeviceType::Switch, 0., 0., "l".into())
        });
        add_line(&mut d, "Cage nuts, M6");
        let own = buying(&d, RackScope::All, &There::Nothing, unit).lines.last().unwrap().clone();
        write(&mut d, &own, Typed::Needed, "40", unit);
        let own = buying(&d, RackScope::All, &There::Nothing, unit).lines.last().unwrap().clone();
        write(&mut d, &own, Typed::Have, "15", unit);
        let as_found = There::Version { id: "v".into(), name: "As found".into(), design: then.into() };
        let made = what_to_order(&d, RackScope::All, &as_found, unit);
        assert!(
            made.notes[0].contains("count as there already, as in the version “As found”"),
            "{:?}",
            made.notes
        );
        let text_of = text(made);
        let mut lines = text_of.trim_start_matches('\u{feff}').lines();
        let titles: Vec<&str> = lines.next().unwrap().split(',').collect();
        let cell_of = |start: &str, title: &str| {
            let line =
                text_of.lines().find(|l| l.contains(start)).unwrap_or_else(|| panic!("{start}: {text_of}"));
            let at = titles.iter().position(|t| *t == title).unwrap_or_else(|| panic!("{title}: {titles:?}"));
            line.replace("\"Cage nuts, M6\"", "Cage nuts").split(',').nth(at).unwrap().to_owned()
        };
        assert_eq!((cell_of(",X9,", "there"), cell_of(",X9,", "to_order")), ("0".into(), "1".into()));
        assert_eq!(
            (cell_of("Cage nuts", "in_stock"), cell_of("Cage nuts", "to_order")),
            ("15".into(), "25".into())
        );
        let plain = text(bill_of_materials(&d, RackScope::All, unit));
        assert!(
            plain.contains("Cage nuts") && !plain.contains("to_order") && !plain.contains("in_stock"),
            "{plain}"
        );
    }

    #[test]
    fn a_broken_rule_has_a_row_for_each_offender() {
        let rows = text(rules(&office()));
        assert!(rows.contains("No single point of failure,built-in,Broken,wh-sw,"), "{rows}");
        assert!(rows.contains("Every subnet has a gateway,built-in,Met,,"));
    }

    #[test]
    fn modules_and_cables_are_counted_and_said() {
        let mut d = office();
        let end = d.rack_cables.iter().next().map(|c| c.a_end.clone()).unwrap();
        let copper = "SFP+ copper module, 10G (10GBASE-T)";
        assert!(nexmap_engine::fit::Module::find(copper).is_some());
        d.devices.update(end.device_id.as_str(), |x| {
            for port in x.interfaces.iter_mut().filter(|p| p.id == end.iface_id) {
                port.module = Some(copper.into());
            }
        });
        let bom = text(bill_of_materials(&d, RackScope::All, LengthUnit::Metres));
        assert!(
            bom.lines().any(|l| l.starts_with("1,,\"SFP+ copper module") && l.contains("Module")),
            "{bom}"
        );
        assert!(bom.lines().any(|l| l.contains(",Cable,")), "{bom}");
        let list = text(cable_schedule(&d, RackScope::All, LengthUnit::Metres));
        assert!(list.lines().next().unwrap().ends_with("kind,modules,feed,port_note,notes,kind_guessed"));
        assert!(list.contains("SFP+ copper module"), "{list}");
    }
}
