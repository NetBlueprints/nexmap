use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_model::{Arrow, CanvasObject, DeviceType, Lifecycle, LinkMode, ObjectContent};

use super::*;
use crate::{
    colour::WHITE,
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
    let y =
        |d: &Document| Placed::new(d.devices.get("a").unwrap(), Floor::Flat, &plain(), 4.).name.unwrap().y;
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

/// The addresses of a pair of devices that are linked, one of them raised.
fn addressed() -> Document {
    let mut d = pair();
    d.devices.update("a", |a| a.management_ip = Some("192.0.2.1/24".into()));
    let long = "2001:db8:ffff:ffff:ffff:ffff:ffff:fff0";
    d.devices.update("b", |b| (b.management_ip, b.label_height) = (Some(long.into()), Some(60.)));
    d.links.update("l", |l| {
        (l.source_interface, l.target_interface) = (Some("Gi0/1".into()), Some("Gi0/2".into()));
        (l.bandwidth, l.vlan) = (Some("10G".into()), Some("10,20".into()));
    });
    d
}

#[test]
fn addresses_are_drawn_only_when_asked_and_never_without_names() {
    let d = addressed();
    let svg = |labels, addresses, projection: &Projection| {
        drawn(&d, &DiagramOptions { labels, addresses, projection: projection.clone(), ..plain() })
    };
    for projection in [Projection::Flat, Projection::Iso, Projection::Blueprint] {
        let with = svg(true, true, &projection);
        assert!(group(&with, "a").contains(">192.0.2.1/24<") && group(&with, "b").contains(">2001:db8:"));
        assert!(with.contains(">Gi0/1<"));
        for without in [svg(true, false, &projection), svg(false, true, &projection)] {
            assert!(!without.contains("192.0.2") && !without.contains("2001:db8"), "{projection:?}");
        }
    }
    assert!(!DiagramOptions::default().addresses);
}

#[test]
fn an_address_stands_under_the_name_and_nothing_runs_through_it() {
    let mut d = addressed();
    // The link goes straight down, through where the words are.
    d.devices.update("b", |b| (b.x, b.y, b.label_height) = (0., 320., None));
    for projection in [Projection::Flat, Projection::Iso, Projection::Blueprint] {
        let options = DiagramOptions { addresses: true, projection: projection.clone(), ..plain() };
        let scene = compose(&d, &options, &Found::default(), false);
        let floor = if projection == Projection::Iso { Floor::Iso } else { Floor::Flat };
        let own = Placed::new(d.devices.get("a").unwrap(), floor, &options, 3.);
        let (bare, words) = {
            let plain = DiagramOptions { addresses: false, ..options.clone() };
            (Placed::new(d.devices.get("a").unwrap(), floor, &plain, 3.).name.unwrap(), own.name.unwrap())
        };
        assert!(words.y == bare.y && words.height > bare.height + 10. && words.y >= own.bounds.y);
        let mut texts = Vec::new();
        words_in(&scene.drawing.items, &mut texts);
        let lines = points_of_link(&scene.drawing.items);
        assert!(lines.len() > 100);
        let at = |word: &str| texts.iter().find(|(t, _)| t == word).unwrap_or_else(|| panic!("{word}")).1;
        assert!(at("192.0.2.1/24").y >= at("a").y + NAME_SIZE);
        for word in ["Gi0/1", "10G"] {
            assert!(!at(word).intersects(&words), "{word} {projection:?}");
        }
        let inside =
            Rect { x: words.x + 1., y: words.y + 1., width: words.width - 2., height: words.height - 2. };
        assert!(lines.iter().all(|p| !inside.contains(*p)), "{projection:?}");
    }
}

/// The words with their places.
fn words_in(items: &[Item], texts: &mut Vec<(String, Rect)>) {
    for item in items {
        match item {
            Item::Text(t) => texts.push((t.text.clone(), item.bounds().unwrap())),
            Item::Group(g) => words_in(&g.items, texts),
            _ => {}
        }
    }
}

/// Points along the lines of the link.
fn points_of_link(items: &[Item]) -> Vec<Point> {
    let link = items.iter().find_map(|item| match item {
        Item::Group(g) if g.id.as_deref() == Some("l") => Some(&g.items),
        _ => None,
    });
    let mut all = Vec::new();
    for item in link.unwrap() {
        let Item::Path { segs, .. } = item else { continue };
        let ends = segs.iter().filter_map(|s| match s {
            Seg::Move(p) | Seg::Line(p) | Seg::Cubic(_, _, p) => Some(*p),
            Seg::Close => None,
        });
        for w in ends.collect::<Vec<_>>().windows(2) {
            let along = |t: f64| w[0].x + (w[1].x - w[0].x) * t;
            let down = |t: f64| w[0].y + (w[1].y - w[0].y) * t;
            all.extend((0..=100).map(|i| f64::from(i) / 100.).map(|t| Point { x: along(t), y: down(t) }));
        }
    }
    all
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
    d.devices.update("core-01", |x| x.status = Some(Lifecycle::Active));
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
    let lowest =
        scene(&d, &options, &Found::default()).spots.iter().map(|s| s.1.y + s.1.height).fold(0., f64::max);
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

/// A drawing of one's own kept the words that nobody sees, in the picture, the page and the package.
#[test]
fn without_names_a_picture_on_the_drawing_is_only_what_is_seen() {
    let own = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><title>Qxfirm</title><rect width="40" height="20" fill="red"/><text display="none">Qxsecret</text></svg>"#;
    let href = format!("data:image/svg+xml;base64,{}", STANDARD.encode(own));
    let mut d = Document::new("Office");
    let layer = d.layers.at(0).unwrap().id.clone();
    let area = Rect { x: 0., y: 0., width: 400., height: 200. };
    d.objects.insert(CanvasObject::image(area, href.clone(), layer).unwrap());
    let made = |labels: bool| {
        let options = DiagramOptions { labels, ..Default::default() };
        [
            String::from_utf8(svg(&d, &options).bytes).unwrap(),
            String::from_utf8(crate::viewer::html(&d, &options).bytes).unwrap(),
        ]
    };
    assert!(made(true).iter().all(|text| text.contains(&href)));
    for text in made(false) {
        assert!(!text.contains("data:image/svg") && text.contains("data:image/png;base64,"));
    }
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

/// Like a compute rack over a storage rack: strong colours at a low strength.
fn zoned() -> Document {
    let mut d = pair();
    let colours = [
        ("blue", "rgba(37, 99, 235, 0.08)", "#2563eb"),
        ("pink", "rgba(236, 72, 153, 0.1)", "#db2777"),
        ("yellow", "rgba(250, 204, 21, 0.2)", "#facc15"),
        ("navy", "#1e3a8a", "#1e3a8a"),
        ("cream", "#fef9c3", "#fde68a"),
    ];
    for (i, (id, fill, stroke)) in colours.into_iter().enumerate() {
        let area = Rect { x: 0., y: 120. + 130. * i as f64, width: 420., height: 110. };
        let zone = CanvasObject::shape(area, ShapeKind::Rect, d.layers.at(0).unwrap().id.clone());
        let content = ObjectContent::Shape {
            shape: ShapeKind::Rect,
            label: Some(format!("{id} rack")),
            fill: Some(fill.into()),
            stroke: Some(stroke.into()),
        };
        d.objects.insert(CanvasObject { id: id.into(), content, ..zone });
    }
    d
}

#[test]
fn the_name_of_a_zone_can_be_read_on_what_is_behind_it() {
    let d = zoned();
    for projection in [Projection::Flat, Projection::Iso, Projection::Blueprint] {
        for ground in [Some(WHITE), Some([10; 3]), None] {
            let drawing = draw(&d, &DiagramOptions { projection: projection.clone(), ground, ..plain() });
            let mut names = Vec::new();
            drawing.each_text(&mut |t| {
                if t.text.ends_with("RACK") {
                    names.push(t.clone());
                }
            });
            assert_eq!(names.len(), 5);
            for name in names {
                let what = format!("{} in {projection:?} on {ground:?}", name.text);
                let Some((halo, _)) = name.halo else { continue };
                assert!(colour::contrast(name.colour, halo) >= 4.5, "{what}: {:?} on {halo:?}", name.colour);
                // In 3D the name stands on the paper, whatever the zone is filled with.
                if projection == Projection::Iso
                    && let Some(paper) = ground
                {
                    assert_eq!(halo, paper, "{what}");
                }
            }
        }
    }
}
