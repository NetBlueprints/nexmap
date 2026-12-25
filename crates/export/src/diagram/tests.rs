use nexmap_model::{Arrow, CanvasObject, DeviceType, Lifecycle, LinkMode};

use super::*;
use crate::{
    svg::write,
    testing::{device, link, office},
};

fn drawn(d: &Document, options: &DiagramOptions) -> String {
    write(&draw(d, options), Fonts::Named)
}

fn plain() -> DiagramOptions {
    DiagramOptions { date: "2026-03-14".into(), ..Default::default() }
}

fn pair() -> Document {
    let mut d = Document::new("Pair");
    d.devices.insert(device(&d, "a", DeviceType::Router, 0., 0.));
    d.devices.insert(device(&d, "b", DeviceType::Switch, 400., 0.));
    d.links.insert(link(&d, "l", "a", "b"));
    d
}

/// The group of one object: its shapes as text.
fn group<'a>(svg: &'a str, id: &str) -> &'a str {
    let from = svg.find(&format!("data-id=\"{id}\"")).unwrap_or_else(|| panic!("{id} is not drawn"));
    svg[from..].split("</g>").next().unwrap()
}

#[test]
fn a_link_points_at_its_target_unless_told_otherwise() {
    for projection in [Projection::Flat, Projection::Iso] {
        for (arrow, heads) in
            [(None, 1), (Some(Arrow::End), 1), (Some(Arrow::Both), 2), (Some(Arrow::None), 0)]
        {
            let mut d = pair();
            d.links.update("l", |l| l.arrow = arrow.clone());
            let svg = drawn(&d, &DiagramOptions { projection: projection.clone(), ..plain() });
            assert_eq!(group(&svg, "l").matches("Z\"").count(), heads, "{arrow:?}");
        }
    }
}

#[test]
fn a_link_keeps_its_own_colour_width_and_dash() {
    let mut d = pair();
    d.links.update("l", |l| {
        (l.color, l.width, l.inferred) = (Some("#ff0088".into()), Some(5.), Some(true));
    });
    let svg = drawn(&d, &plain());
    let own = group(&svg, "l");
    assert!(own.contains("stroke=\"#ff0088\" stroke-width=\"5\" stroke-dasharray"), "{own}");
}

#[test]
fn risks_are_marked_only_when_asked_and_in_words() {
    let d = office();
    assert!(!drawn(&d, &plain()).contains("Single point"));
    let svg = drawn(&d, &DiagramOptions { risks: true, ..plain() });
    assert!(svg.contains(">Single point<") && svg.contains(">Link with no backup<"));
    assert!(group(&svg, "l12").contains("#b45309"));
}

#[test]
fn a_raised_name_stands_above_its_device() {
    let mut d = pair();
    let y = |d: &Document| Placed::new(d.devices.get("a").unwrap(), Floor::Flat, true, 4.).name.unwrap().y;
    let below = y(&d);
    d.devices.update("a", |a| a.label_height = Some(12.));
    assert_eq!(y(&d), below);
    d.devices.update("a", |a| a.label_height = Some(60.));
    assert!(y(&d) < d.devices.get("a").unwrap().y - 40.);
}

#[test]
fn labels_can_be_left_out() {
    let mut d = pair();
    d.links.update("l", |l| {
        (l.source_interface, l.bandwidth) = (Some("Gi0/1".into()), Some("10G".into()));
        (l.vlan, l.mode) = (Some("10,20".into()), Some(LinkMode::Trunk));
    });
    let with = drawn(&d, &plain());
    for word in [">a<", ">b<", ">Gi0/1<", ">10G<", ">VLAN 10, 20<"] {
        assert!(with.contains(word), "{word}");
    }
    let without = drawn(&d, &DiagramOptions { labels: false, ..plain() });
    assert!(!without.contains("<text"));
}

#[test]
fn only_what_is_in_view_is_drawn() {
    let mut d = office();
    let some = Scope::Only(["fw-01".into(), "core-01".into()].into());
    let svg = drawn(&d, &DiagramOptions { scope: some, ..plain() });
    assert!(svg.contains("data-id=\"fw-01\"") && !svg.contains("data-id=\"fw-02\""));
    assert!(svg.contains("data-id=\"l4\"") && !svg.contains("data-id=\"l3\""));
    // Gear that waits in the rack view, and what is on a hidden layer.
    let whole = drawn(&d, &plain());
    assert!(!whole.contains("data-id=\"pp-a\"") && whole.contains("data-id=\"z1\""));
    let layer = d.layers.at(0).unwrap().id.clone();
    d.layers.update(layer.as_str(), |l| l.visible = false);
    assert!(drawn(&d, &plain()).contains("Nothing to draw yet"));
}

#[test]
fn a_model_is_stored_once_however_many_devices_use_it() {
    let mut d = Document::new("Many");
    for i in 0..40 {
        d.devices.insert(device(&d, &format!("s{i}"), DeviceType::Switch, f64::from(i) * 90., 0.));
    }
    let svg = drawn(&d, &plain());
    assert_eq!(
        (svg.matches("id=\"nx-switch\"").count(), svg.matches("href=\"#nx-switch\"").count()),
        (1, 40)
    );
}

#[test]
fn a_device_is_exported_in_the_look_it_has() {
    let mut d = pair();
    let usual = drawn(&d, &plain());
    let id = d.devices.at(0).unwrap().id.clone();
    d.devices.update(id.as_str(), |x| x.look = Some("virtual".into()));
    let kind = d.devices.get(id.as_str()).unwrap().device_type.clone();
    let svg = drawn(&d, &plain());
    assert_ne!(svg, usual);
    assert!(svg.contains(&format!("nx-{kind}-virtual")), "the shared picture is the look's own");
    d.devices.update(id.as_str(), |x| x.look = Some("holographic".into()));
    assert_eq!(drawn(&d, &plain()), usual, "an unknown look is drawn as usual");
}

#[test]
fn colour_comes_with_a_legend_in_words() {
    let mut d = office();
    d.devices.update("app-01", |x| x.status = Some(Lifecycle::Decommissioned));
    let svg = drawn(&d, &DiagramOptions { colour_by: Some(ColourBy::Status), ..plain() });
    for word in [">STATUS<", ">Active<", ">Planned<", ">Maintenance<", ">Decommissioned<"] {
        assert!(svg.contains(word), "{word}");
    }
}

#[test]
fn a_blueprint_is_on_its_paper_with_a_title_block() {
    let d = office();
    let options = DiagramOptions { projection: Projection::Blueprint, ground: None, ..plain() };
    let drawing = draw(&d, &options);
    assert_eq!(drawing.ground, Some(SHEET));
    let svg = write(&drawing, Fonts::Named);
    for word in [">Harbour Street<", ">2026-03-14<", ">NETWORK DIAGRAM<"] {
        assert!(svg.contains(word), "{word}");
    }
    // The block stands below everything else.
    let block = drawing.view.y + drawing.view.height - 14. - 82.;
    let lowest = scene(&d, &options).spots.iter().map(|s| s.1.y + s.1.height).fold(0., f64::max);
    assert!(lowest < block);
}

#[test]
fn a_note_points_at_its_device_until_the_device_is_gone() {
    let mut d = office();
    let dots = |d: &Document| group(&drawn(d, &plain()), "n1").matches("<ellipse").count();
    assert_eq!(dots(&d), 1);
    d.remove_devices(&HashSet::from(["wh-sw".into()]));
    assert_eq!(dots(&d), 0);
}

#[test]
fn a_transparent_picture_has_no_ground_and_a_dark_one_has_light_ink() {
    let d = pair();
    assert!(!drawn(&d, &DiagramOptions { ground: None, ..plain() }).contains("<rect"));
    let dark = drawn(&d, &DiagramOptions { ground: Some([10; 3]), ..plain() });
    assert!(group(&dark, "a").contains("fill=\"#f4f4f4\""));
}

#[test]
fn everything_is_inside_the_picture_wherever_it_is_placed() {
    let mut d = pair();
    d.devices.update("b", |x| (x.x, x.y) = (-9e6, 9e6));
    let zone = Rect { x: 1e6, y: 0., width: 1e6, height: 10. };
    d.objects.insert(CanvasObject::shape(zone, ShapeKind::Ellipse, "x".into()));
    for projection in [Projection::Flat, Projection::Iso, Projection::Blueprint] {
        let drawing = draw(&d, &DiagramOptions { projection, ..plain() });
        let v = drawing.view;
        for b in drawing.items.iter().filter_map(Item::bounds) {
            assert!(b.x >= v.x - 2. && b.y >= v.y - 2.);
            assert!(b.x + b.width <= v.x + v.width + 2. && b.y + b.height <= v.y + v.height + 2.);
        }
    }
}
