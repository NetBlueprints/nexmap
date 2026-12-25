use nexmap_art::*;
use std::collections::HashSet;

/// Every device type in the document format. Kept by hand so that this crate
/// needs no other; `nexmap-model` is the source.
const SLUGS: [&str; 91] = [
    "router",
    "switch",
    "firewall",
    "access-point",
    "wireless-controller",
    "server",
    "storage",
    "load-balancer",
    "end-user",
    "printer",
    "iot",
    "isp",
    "cloud",
    "vm",
    "container",
    "rack",
    "patch-panel",
    "ups",
    "camera",
    "laptop",
    "ip-phone",
    "mobile",
    "modem",
    "nas",
    "vpc",
    "cloud-subnet",
    "internet-gateway",
    "nat-gateway",
    "route-table",
    "security-group",
    "vpn-gateway",
    "k8s",
    "managed-db",
    "object-storage",
    "sdwan-edge",
    "cellular-router",
    "media-converter",
    "poe-injector",
    "network-tap",
    "kvm-switch",
    "time-server",
    "phone-system",
    "satellite-terminal",
    "microwave-link",
    "base-station",
    "dslam",
    "olt",
    "ont",
    "optical-mux",
    "ids",
    "nac",
    "waf",
    "proxy",
    "pos",
    "digital-sign",
    "tv",
    "conference-unit",
    "projector",
    "set-top-box",
    "media-player",
    "speaker",
    "video-recorder",
    "plc",
    "machine",
    "iot-gateway",
    "sensor",
    "meter",
    "ev-charger",
    "door-controller",
    "intercom",
    "smart-speaker",
    "thermostat",
    "doorbell",
    "light",
    "game-console",
    "wearable",
    "appliance",
    "web-app",
    "api-gateway",
    "serverless",
    "queue",
    "message-broker",
    "cache",
    "cdn",
    "dns",
    "identity",
    "secret-store",
    "monitoring",
    "mail-server",
    "repository",
    "generic",
];

#[test]
fn every_document_type_has_an_icon_and_a_model() {
    assert_eq!(Device::ALL.len(), SLUGS.len());
    for slug in SLUGS {
        let device = Device::from_slug(slug).unwrap_or_else(|| panic!("no art for {slug}"));
        assert_eq!(device.slug(), slug);
        assert_eq!(device.icon().slug(), slug);
        assert_eq!(Look::from(device).device(), device);
        assert_eq!(Look::of(device).next(), Some(device.into()));
    }
    assert_eq!(Device::from_slug("toaster"), None);
}

#[test]
fn every_look_is_drawn_and_is_found_by_its_word() {
    let mut drawings = HashSet::new();
    let mut words = HashSet::new();
    for look in Look::all() {
        assert_eq!(Look::named(look.device(), Some(look.slug())), look);
        assert!(words.insert((look.device(), look.slug())), "{look:?} is listed twice");
        for detail in Detail::ALL {
            assert!(!model(look, detail).polys.is_empty());
            assert!(!model(look, detail).leds.is_empty(), "{look:?} has no light at {detail:?}");
        }
        // A cabinet in the street is the same whoever keeps it.
        let fresh = drawings.insert(model_svg(model(look, Detail::Medium), Theme::Light, 48.));
        assert!(fresh || look.slug() == "cabinet", "{look:?} is drawn like another");
    }
    assert_eq!(words.len(), Look::all().count());
    let names: HashSet<&str> = Look::all().map(Look::name).collect();
    assert_eq!(names.len(), Look::all().count());
}

#[test]
fn a_look_this_version_does_not_know_is_drawn_as_usual() {
    for word in [None, Some(""), Some("holographic"), Some("Dome")] {
        assert_eq!(Look::named(Device::Camera, word), Look::from(Device::Camera));
    }
    assert_ne!(Look::named(Device::Camera, Some("dome")), Look::from(Device::Camera));
    assert_eq!(Look::named(Device::Switch, Some("dome")), Look::from(Device::Switch));
}

#[test]
fn icon_data_parses_and_stays_on_the_grid() {
    let margin = ICON_STROKE / 2.;
    let mut slugs = HashSet::new();
    for &icon in Icon::ALL {
        let name = icon.slug();
        assert!(slugs.insert(name), "{name} is used twice");
        assert_eq!(Icon::from_slug(name), Some(icon));
        let glyph = icon.glyph();
        assert!(!glyph.line.is_empty() || !glyph.node.is_empty(), "{name} is blank");
        for path in glyph.line.iter().chain(&glyph.tint) {
            let (lo, hi) = path.bounds().unwrap_or_else(|| panic!("{name} has an empty path"));
            for v in [lo[0], lo[1], hi[0], hi[1]] {
                assert!(v >= margin && v <= ICON_SIZE - margin, "{name} leaves the grid at {v}");
            }
        }
        for dot in &glyph.node {
            for v in dot.center {
                assert!(v - dot.r >= 0. && v + dot.r <= ICON_SIZE, "{name}'s node leaves the grid");
            }
        }
        assert!(svg(icon).starts_with("<svg") && !svg(icon).contains("NaN"));
    }
}

#[test]
fn icons_are_all_different() {
    let drawings: HashSet<String> = Icon::ALL.iter().map(|i| svg_parts(*i)).collect();
    assert_eq!(drawings.len(), Icon::ALL.len());
}

#[test]
fn models_are_finite_and_inside_the_view() {
    for device in Look::all() {
        for detail in Detail::ALL {
            let m = model(device, detail);
            for poly in &m.polys {
                assert!(poly.points.len() >= 3, "{device:?} {detail:?} has a sliver");
                assert!(poly.points.iter().flatten().all(|v| v.is_finite() && (0. ..=VIEW).contains(v)));
                assert!(poly.shade.abs() <= 1. && poly.opacity > 0. && poly.opacity <= 1.);
            }
            assert!(m.foot.iter().flatten().all(|v| v.is_finite()));
        }
    }
}

#[test]
fn polygon_budgets_hold() {
    for (detail, limit) in [(Detail::Low, 40), (Detail::Medium, 80), (Detail::High, 240)] {
        for device in Look::all() {
            let count = model(device, detail).polys.len();
            assert!(count <= limit, "{device:?} {detail:?} has {count} polygons, over {limit}");
        }
    }
}

#[test]
fn lights_point_at_their_own_polygon() {
    for device in Look::all() {
        for detail in Detail::ALL {
            let m = model(device, detail);
            for led in &m.leds {
                assert_eq!(m.polys[led.poly].material, Material::Led);
                assert!(led.radius > 0.);
            }
            let drawn = m.polys.iter().filter(|p| p.material == Material::Led).count();
            assert_eq!(drawn, m.leds.len());
        }
    }
}

#[test]
fn detail_levels_share_one_frame() {
    // Swapping levels while zooming must not make a device jump.
    let extent = |m: &Model| {
        let all = || m.polys.iter().flat_map(|p| &p.points);
        let fold = |i: usize| all().fold((VIEW, 0.0_f32), |(a, b), p| (a.min(p[i]), b.max(p[i])));
        (fold(0), fold(1))
    };
    for device in Look::all() {
        let ((l, r), (t, b)) = extent(model(device, Detail::High));
        for detail in [Detail::Low, Detail::Medium] {
            let ((l2, r2), (t2, b2)) = extent(model(device, detail));
            for (a, b) in [(l, l2), (r, r2), (t, t2), (b, b2)] {
                assert!((a - b).abs() < 9., "{device:?} {detail:?} moves by {}", (a - b).abs());
            }
        }
    }
}

#[test]
fn the_mark_draws_on_in_order() {
    let full = mark_trace(1.);
    assert_eq!(full, mark().trace.flatten(1).concat());
    assert_eq!(mark_trace(0.).len(), 1);
    let mut last = 0;
    for step in 0..=20 {
        let points = mark_trace(step as f32 / 20.);
        assert!(points.len() >= last);
        last = points.len();
    }
    assert_eq!(mark_trace(f32::INFINITY), full);
    let nodes = mark().nodes;
    assert!(nodes[0].at < nodes[1].at && nodes[1].accent);
}

#[test]
fn scenes_stay_inside_their_frame() {
    for scene in Scene::ALL {
        let shapes = scene.shapes();
        assert!(shapes.iter().any(|s| s.role == Role::Node), "{scene:?} has no bright node");
        for shape in shapes {
            let (lo, hi) = shape.path.bounds().expect("a scene shape is empty");
            assert!(lo[0] >= 0. && lo[1] >= 0. && hi[0] <= SCENE_SIZE[0] && hi[1] <= SCENE_SIZE[1]);
        }
    }
}

#[test]
fn path_reader_handles_compact_data_and_refuses_nonsense() {
    let path = Path::parse("M1 2h3v-1.5.5a2 2 0 012 2z").expect("valid");
    assert_eq!(path.cmds.len(), 6);
    assert_eq!(Path::parse(&path.to_svg()), Some(path));
    for bad in ["L1 1", "M1", "M1 1X2", "M1 1a2 2 0 5 0 1 1", "Mx", "5 5", "M0 0z 1 1"] {
        assert_eq!(Path::parse(bad), None, "{bad}");
    }
}

#[test]
fn arcs_become_curves_that_keep_the_circle() {
    let circle = Path::circle([10., 10.], 5.).without_arcs();
    assert!(!circle.cmds.iter().any(|c| matches!(c, Cmd::Arc { .. })));
    for p in circle.flatten(8).concat() {
        assert!(((p[0] - 10.).hypot(p[1] - 10.) - 5.).abs() < 0.01);
    }
}

#[test]
fn svg_output_names_materials_and_uses_theme_colours() {
    let m = model(Device::Firewall, Detail::Medium);
    let (light, dark) = (model_svg(m, Theme::Light, 48.), model_svg(m, Theme::Dark, 48.));
    assert!(light.contains("m-body-top") && light.contains("#2563eb"));
    assert_ne!(light, dark);
}
