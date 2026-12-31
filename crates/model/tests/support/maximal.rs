//! A made-up design that uses every field, every word and every kind of object there
//! is. It is what the format guard measures, and what each release's sample files
//! hold (see docs/FORMAT.md).
//!
//! Every object is written out in full, with no `..` and no `new`, so a field added
//! to the model does not compile here until it has a value. Give it one that is not
//! `None`, or the guard cannot see it.

use nexmap_model::*;
use serde_json::{Value, json};

/// The smallest picture there is.
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const WHEN: &str = "2026-12-24T09:30:00Z";

fn text(words: &str) -> Option<String> {
    Some(words.to_owned())
}

fn id(words: impl Into<String>) -> Id {
    Id::from(words.into())
}

/// Fields no version knows, as a later version or another tool would leave.
fn unknown(of: &str) -> Other {
    let value = json!({ "of": of, "deep": [1, 2.5, null, true, { "word": "kept" }] });
    Other::from_iter([("fromElsewhere".to_owned(), value)])
}

/// The `n`th of a list, going round.
fn turn<T: Clone>(all: &[T], n: usize) -> Option<T> {
    all.get(n % all.len()).cloned()
}

fn span(words: &str, marks: &[Mark]) -> Span {
    Span { text: words.to_owned(), marks: marks.to_vec() }
}

fn port(device: &str, n: usize) -> Interface {
    Interface {
        id: id(format!("{device}-port-{n}")),
        name: format!("ge-0/0/{n}"),
        kind: text("copper"),
        speed: text("10G"),
        vlan: Some(10),
        side: turn(Face::ALL, n),
        through_to: Some(id(format!("{device}-port-{}", 1 - n))),
        ip: Some(format!("192.0.2.{}/24", n + 1)),
        notes: text("Patched through"),
        module: text("10gbase-sr"),
        part_id: Some(id(format!("{device}-part-ports"))),
        tagged_vlans: vec![20, 30],
        other: unknown("port"),
    }
}

fn target(kind: &TargetKind) -> Target {
    let to = match kind {
        TargetKind::Device => text("device-router"),
        TargetKind::Service => text("service-host"),
        _ => None,
    };
    Target { kind: kind.clone(), id: to.map(id), other: unknown("target") }
}

fn targets() -> Vec<Target> {
    TargetKind::ALL.iter().map(target).collect()
}

fn need(owner: &str) -> Need {
    Need {
        id: id(format!("{owner}-need")),
        any_of: targets(),
        at_least: Some(2),
        optional: Some(true),
        role: text("database"),
        notes: text("Only for the search"),
        named: text("search DB"),
        suggested: Some(true),
        other: unknown("need"),
    }
}

fn service(name: &str, runs_on: Vec<Target>, status: Lifecycle) -> Service {
    Service {
        id: id(format!("service-{name}")),
        name: format!("The {name}"),
        kind: text("virtual-machine"),
        group: text("machines-virtual"),
        picture_id: Some("sha256-service".into()),
        runs_on,
        runs_on_named: text("the old server"),
        device_id: Some(id("device-server")),
        needs: vec![need(name)],
        ports: Protocol::ALL
            .iter()
            .map(|protocol| ServicePort {
                id: id(format!("{name}-{protocol}")),
                port: Some(8000),
                to: Some(8010),
                inside: Some(80),
                protocol: Some(protocol.clone()),
                name: text("Pages"),
                suggested: Some(true),
                other: unknown("service port"),
            })
            .collect(),
        address: text("https://host.example.net"),
        public_name: text("host.example.com"),
        reach: turn(Reach::ALL, name.len()),
        through_id: Some(id("service-host")),
        pool_id: Some(id("device-server-pool")),
        size: text("2 TB"),
        network: text("Behind the proxy"),
        subnet_id: Some(id("subnet-192.0.2.0/24")),
        keepers: vec![id("person-team")],
        data: text("/srv/data"),
        data_on: targets(),
        backup: text("Every night, kept for a month"),
        backup_to: targets(),
        start: text("Start the store first, then this."),
        start_order: turn(StartOrder::ALL, name.len()),
        priority: text("P1"),
        notes: text("Moved here in spring"),
        version: text("4.2"),
        image: text("registry.example.net/host:4.2"),
        project: text("host"),
        container: text("host-1"),
        status: Some(status),
        suggested: vec!["address".to_owned(), "a-later-field".to_owned()],
        order: Some(2.),
        other: unknown("service"),
    }
}

fn may_reach(of: &str) -> Option<Vec<MayReach>> {
    let one = |kind: &ReachKind| MayReach {
        id: id(format!("{of}-may-{kind}")),
        kind: kind.clone(),
        to_id: match kind {
            ReachKind::Vlan => Some(id("vlan-20")),
            ReachKind::Subnet => Some(id("subnet-192.0.2.0/24")),
            _ => None,
        },
        only: text("Printing"),
        other: unknown("may reach"),
    };
    Some(ReachKind::ALL.iter().map(one).collect())
}

fn part(device: &str, n: usize, kind: &PartKind) -> DevicePart {
    DevicePart {
        id: id(format!("{device}-part-{kind}")),
        kind: kind.clone(),
        name: text("PSU 1"),
        side: turn(Face::ALL, n),
        x: Some(12.5),
        y: Some(2.5),
        rows: Some(2),
        pattern: text("Gi1/0/{n}"),
        watts: Some(750.),
        feed: turn(PowerFeed::ALL, n),
        empty: Some(n == 1),
        hot_swap: Some(true),
        other: unknown("part"),
    }
}

/// The `n`th device, of type `n`.
fn device(n: usize, device_type: DeviceType) -> Device {
    let name = format!("device-{device_type}");
    Device {
        id: id(name.clone()),
        kind: DeviceKind::Device,
        look: text("dome"),
        device_type,
        name: format!("Kestrel {n}"),
        x: 120. * (n % 7) as f64 + 0.5,
        y: 90. * (n / 7) as f64,
        width: DEVICE_WIDTH,
        height: DEVICE_HEIGHT,
        layer_id: id("layer-main"),
        vendor: text("Example Networks"),
        model: text("EX-1000"),
        role: text(["core", "access", "firewall"][n % 3]),
        location: text("Comms room"),
        location_id: Some(id("place-room")),
        management_ip: Some(format!("192.0.2.{}", n + 10)),
        notes: text("Čeština, 東京 and an emoji 🛰"),
        description_html: text("<p>Uplink <b>A</b></p>"),
        icon_scale: Some(1.25),
        label_height: Some(12.),
        fill: text("#22d3ee"),
        rack_id: Some(id("rack-1")),
        ru: Some(n as i32 + 1),
        ru_span: Some(1),
        mount: turn(Mount::ALL, n),
        side: turn(Face::ALL, n),
        bay: turn(Bay::ALL, n),
        watts: Some(150.5),
        weight_kg: Some(4.5),
        depth_mm: Some(320.),
        rack_accessory: turn(RackAccessory::ALL, n),
        topology_role: turn(TopologyRole::ALL, n),
        price_usd: Some(1299.99),
        airflow: turn(Airflow::ALL, n),
        power_feed: turn(PowerFeed::ALL, n),
        rated_amps: Some(16.),
        rated_volts: Some(230.),
        rated_phases: Some(1),
        rated_watts: Some(3680.),
        battery_wh: Some(432.),
        status: turn(Lifecycle::ALL, n),
        serial: Some(format!("SN-{n:04}")),
        asset_tag: Some(format!("TAG-{n:04}")),
        owner: text("Network team"),
        warranty_expiry: text("2029-06-30"),
        locked: Some(n.is_multiple_of(2)),
        z: Some(n as f64),
        group_id: Some(id("group-1")),
        parts: PartKind::ALL.iter().enumerate().map(|(n, kind)| part(&name, n, kind)).collect(),
        redundancy: turn(Redundancy::ALL, n),
        hostname: text("kestrel.example.net"),
        system: text("KestrelOS 4.2"),
        hardware: HardwareKind::ALL
            .iter()
            .map(|kind| Hardware {
                id: id(format!("{name}-{kind}")),
                kind: kind.clone(),
                name: "K-9000".to_owned(),
                count: Some(2),
                size: text("48 GB"),
                notes: text("Two slots are free"),
                other: unknown("hardware"),
            })
            .collect(),
        pools: vec![Pool {
            id: id(format!("{name}-pool")),
            name: "Volume 1".to_owned(),
            layout: text("RAID 5"),
            size: text("33 TB"),
            notes: text("One disk may fail"),
            other: unknown("pool"),
        }],
        wifi: vec![Wifi {
            id: id(format!("{name}-wifi")),
            name: "Harbour guests".to_owned(),
            vlan: Some(20),
            guests: Some(true),
            notes: text("Changes every month"),
            other: unknown("wifi"),
        }],
        interfaces: vec![port(&name, 0), port(&name, 1)],
        other: unknown("device"),
    }
}

fn link(n: usize, from: &Device, to: &Device) -> Link {
    Link {
        id: id(format!("link-{n}")),
        kind: LinkKind::Link,
        name: text("Uplink"),
        source_id: from.id.clone(),
        target_id: to.id.clone(),
        source_iface_id: Some(from.interfaces[0].id.clone()),
        target_iface_id: Some(to.interfaces[1].id.clone()),
        source_interface: text("ge-0/0/0"),
        target_interface: text("ge-0/0/1"),
        link_type: text("fiber"),
        bandwidth: text("10G"),
        mode: turn(LinkMode::ALL, n),
        inferred: Some(true),
        layer_id: id("layer-main"),
        waypoints: Some(vec![Point { x: 10.5, y: 20. }, Point { x: 30., y: 40.25 }]),
        arrow: turn(Arrow::ALL, n),
        style: turn(LineStyle::ALL, n),
        color: text("#64748b"),
        width: Some(2.5),
        routing: turn(Routing::ALL, n),
        split_vlans: Some(true),
        label_at: Some(0.25),
        vlan: text("10,20-22"),
        native_vlan: text("10"),
        lacp: text("active"),
        circuit_id: text("CIRCUIT-0042"),
        poe: Some(true),
        speed_down: text("1G"),
        speed_up: text("500M"),
        as_is: Some(true),
        other: unknown("link"),
    }
}

fn object(name: &str, content: ObjectContent) -> CanvasObject {
    CanvasObject {
        id: id(format!("object-{name}")),
        x: -40.,
        y: 600.5,
        width: 220.,
        height: 120.,
        layer_id: id("layer-notes"),
        z: Some(3.),
        locked: Some(false),
        group_id: Some(id("group-1")),
        content,
        other: unknown("object"),
    }
}

fn note(n: usize, anchor: Anchor) -> ObjectContent {
    let words = vec![
        span("Bold", &[Mark::Bold]),
        span(" and italic", &[Mark::Italic, Mark::Bold]),
        span(" and code", &[Mark::Code]),
        span(" and plain", &[]),
    ];
    let align = |n| turn(Align::ALL, n);
    ObjectContent::Text {
        blocks: vec![
            Block::Heading { spans: words.clone(), align: align(0) },
            Block::Subheading { spans: words.clone(), align: align(1) },
            Block::Paragraph { spans: words.clone(), align: align(2) },
            Block::Bullets { items: vec![words.clone(), vec![span("Two", &[])]], align: align(0) },
            Block::Numbers { items: vec![words, vec![span("Two", &[])]], align: align(1) },
            Block::Code { text: "show interfaces\n  description".to_owned() },
        ],
        font_size: Some(14.),
        color: text("#0f172a"),
        anchor: Some(anchor),
        leader: Some(Leader {
            color: "#2563eb".to_owned(),
            dash: turn(Dash::ALL, n).unwrap_or(Dash::Solid),
            width: 1.5,
        }),
        rack_scope: Some(id("rack-1")),
        role: text(["title-block", "legend"][n % 2]),
    }
}

/// The whole design. The same every time, down to the ids.
pub fn maximal(name: &str) -> Document {
    let mut doc = Document::new(name);
    doc.project = ProjectMeta {
        id: id(format!("project-{}", name.to_lowercase().replace(' ', "-"))),
        name: name.to_owned(),
        created_at: WHEN.to_owned(),
        updated_at: WHEN.to_owned(),
        description: "Everything a design can hold".to_owned(),
        units: "px".to_owned(),
        logo: Some(Logo {
            light: Some(id("sha256-logo-light")),
            dark: Some(id("sha256-logo-dark")),
            organisation: text("Kestrel Harbour Works"),
            other: unknown("logo"),
        }),
        label_scheme: text("{panel}-{port}"),
        other: unknown("project"),
    };
    let layer = |name: &str, order| Layer {
        id: id(format!("layer-{name}")),
        name: name.to_owned(),
        visible: order < 1.,
        locked: order > 0.,
        order,
        other: unknown("layer"),
    };
    doc.layers = [layer("main", 0.), layer("notes", 1.)].into_iter().collect();

    let mut devices: Vec<Device> =
        DeviceType::ALL.iter().enumerate().map(|(n, kind)| device(n, kind.clone())).collect();
    let mut later = device(devices.len(), DeviceType::from("a-later-type"));
    later.status = Some(Lifecycle::from("a-later-status"));
    devices.push(later);
    doc.links = devices
        .windows(2)
        .enumerate()
        .filter_map(|(n, pair)| Some(link(n, pair.first()?, pair.get(1)?)))
        .collect();
    doc.devices = devices.into_iter().collect();

    let mut objects = vec![
        object("note", note(0, Anchor::Device { id: id("device-router") })),
        object("legend", note(1, Anchor::Point { x: 12.5, y: 40. })),
        object("sketch", note(2, Anchor::Point { x: 0., y: 0. })),
        object("picture", ObjectContent::Image { href: PIXEL.to_owned(), opacity: Some(0.5) }),
        object("later", ObjectContent::Unknown { kind: "a-later-kind".to_owned() }),
    ];
    objects.extend(ShapeKind::ALL.iter().map(|shape| {
        let content = ObjectContent::Shape {
            shape: shape.clone(),
            label: text("Secure zone"),
            fill: text("rgba(37, 99, 235, 0.1)"),
            stroke: text("#2563eb"),
        };
        object(shape.as_str(), content)
    }));
    doc.objects = objects.into_iter().collect();

    doc.vlans = [(10, "Users"), (20, "Voice")]
        .map(|(number, name)| Vlan {
            id: id(format!("vlan-{number}")),
            vlan_id: number,
            name: name.to_owned(),
            color: text("#a78bfa"),
            zone: text("trusted"),
            notes: text("Every floor"),
            may_reach: may_reach(name),
            other: unknown("vlan"),
        })
        .into_iter()
        .collect();
    doc.subnets = ["192.0.2.0/24", "2001:db8:10::/64"]
        .map(|cidr| Subnet {
            id: id(format!("subnet-{cidr}")),
            cidr: cidr.to_owned(),
            name: text("Office"),
            gateway: text("192.0.2.1"),
            vlan_id: Some(10),
            zone: text("trusted"),
            notes: text("Leased by DHCP"),
            may_reach: may_reach(cidr),
            other: unknown("subnet"),
        })
        .into_iter()
        .collect();
    doc.racks = PostType::ALL
        .iter()
        .enumerate()
        .map(|(n, post)| Rack {
            id: id(format!("rack-{}", n + 1)),
            name: format!("Rack {}", n + 1),
            ru_height: 42,
            site: text("Harbour office"),
            location_id: Some(id("place-row")),
            notes: text("Key at reception"),
            post_type: Some(post.clone()),
            width_in: Some(19.),
            preset_id: text("server-42u"),
            max_watts: Some(5000.),
            max_weight_kg: Some(900.),
            depth_mm: Some(1070.),
            floor_mm: Some(1250.5),
            order: Some(n as f64),
            hide_faceplate_text: Some(true),
            other: unknown("rack"),
        })
        .collect();
    let end = |device: &str, n| PortRef { device_id: id(device), iface_id: id(format!("{device}-port-{n}")) };
    let cable = |n: usize, kind: &CableKind| RackCable {
        id: id(format!("cable-{n}")),
        a_end: end("device-router", 0),
        b_end: end("device-switch", 1),
        color: "#22d3ee".to_owned(),
        label: text("A-001"),
        length_ft: Some(6.5),
        estimated_ft: Some(6.5),
        given_ft: Some(6.5),
        kind: Some(kind.clone()),
        notes: text("Behind the ceiling"),
        status: Some(Lifecycle::Active),
        as_is: Some(true),
        other: unknown("cable"),
    };
    doc.rack_cables = CableKind::ALL.iter().enumerate().map(|(n, kind)| cable(n + 1, kind)).collect();
    doc.port_layouts = [PortLayout {
        id: id("layout-1"),
        name: "Two supplies".to_owned(),
        device_type: DeviceType::Server,
        ru_span: Some(1),
        redundancy: Some(Redundancy::OneSpare),
        parts: vec![part("layout", 0, &PartKind::Supply)],
        interfaces: vec![port("layout", 0)],
        other: unknown("layout"),
    }]
    .into_iter()
    .collect();
    doc.join_choices = [("cage-jack".to_owned(), "copper-10g".to_owned())].into();

    let mut above = None;
    let mut places = Vec::new();
    for kind in LocationKind::ALL {
        let place = id(format!("place-{kind}"));
        places.push(Location {
            id: place.clone(),
            name: format!("Harbour {kind}"),
            kind: kind.clone(),
            // The first has nothing above it.
            parent_id: above.replace(place),
            code: text("HBR"),
            notes: text("Badge needed"),
            color: text("#0d9488"),
            other: unknown("location"),
        });
    }
    doc.locations = places.into_iter().collect();
    doc.views = Projection::ALL
        .iter()
        .map(|projection| View {
            id: id(format!("view-{projection}")),
            name: format!("The {projection} one"),
            hidden_layers: vec![id("layer-notes")],
            camera: Some(Camera { tx: -120.5, ty: 40., scale: 0.75 }),
            projection: Some(projection.clone()),
            other: unknown("view"),
        })
        .collect();

    let mut below = vec![target(&TargetKind::Device), target(&TargetKind::Internet)];
    for (n, status) in Lifecycle::ALL.iter().enumerate() {
        let name = if n == 0 { "host".to_owned() } else { format!("layer-{n}") };
        doc.services.insert(service(&name, std::mem::take(&mut below), status.clone()));
        below.push(Target {
            kind: TargetKind::Service,
            id: Some(id(format!("service-{name}"))),
            other: unknown("target"),
        });
    }
    doc.people = PersonKind::ALL
        .iter()
        .map(|kind| Person {
            id: id(format!("person-{kind}")),
            name: format!("The {kind}"),
            kind: kind.clone(),
            size: Some(12),
            role: text("Keeps the lights on"),
            contact: text("Extension 100"),
            devices: vec![id("device-laptop")],
            teams: vec![id("person-team")],
            needs: vec![need(kind.as_str())],
            location_id: Some(id("place-room")),
            notes: text("Not on Fridays"),
            order: Some(1.),
            other: unknown("person"),
        })
        .collect();
    doc.plugs = [Plug {
        id: id("plug-1"),
        device_id: id("device-router"),
        into_id: Some(id("device-ups")),
        outlet_id: Some(id("device-ups-port-0")),
        supply_id: Some(id("device-router-part-supply")),
        name: text("Circuit 3"),
        other: unknown("plug"),
    }]
    .into_iter()
    .collect();

    doc.purchases = [Purchase {
        id: id("purchase-1"),
        kind: text("Cable"),
        vendor: text("Acme"),
        model: text("Patch cable, Cat 6A"),
        length_ft: Some(3.25),
        color: text("Blue"),
        have: Some(12.),
        spare: Some(2.5),
        note: text("Shelf 4"),
        own: Some(true),
        quantity: Some(40.),
        name: text("Cage nuts, M6"),
        other: unknown("purchase"),
    }]
    .into_iter()
    .collect();
    doc.floor_plans = [FloorPlan {
        id: id("floor-plan-1"),
        location_id: Some(id("place-floor")),
        width: 1600.,
        height: 900.5,
        metres_per_unit: Some(0.0125),
        north: Some(15.5),
        picture: Some(PlanPicture {
            picture_id: id("sha256-floor"),
            x: -12.5,
            y: 8.,
            scale: 1.25,
            turn: Some(0.5),
            strength: Some(0.35),
            unsure: Some(true),
            other: unknown("plan-picture"),
        }),
        order: Some(1.),
        other: unknown("floor-plan"),
    }]
    .into_iter()
    .collect();
    doc.room_outlines = [RoomOutline {
        id: id("outline-1"),
        floor_plan_id: id("floor-plan-1"),
        location_id: Some(id("place-room")),
        corners: [(100., 100.), (420.5, 100.), (420.5, 360.), (100., 360.)]
            .map(|(x, y)| Point { x, y })
            .into(),
        other: unknown("outline"),
    }]
    .into_iter()
    .collect();
    let spots = [("device", "device-camera"), ("rack", "rack-1"), ("a-later-thing", "outlet-1")];
    doc.spots = spots
        .into_iter()
        .enumerate()
        .map(|(n, (kind, of))| Spot {
            id: id(format!("spot-{}", n + 1)),
            floor_plan_id: id("floor-plan-1"),
            what: SpotThing { kind: SpotKind::from(kind), id: id(of), other: unknown("spot-thing") },
            x: 140.5 + 60. * n as f64,
            y: 200.25,
            turn: Some(90.),
            other: unknown("spot"),
        })
        .collect();

    doc.invariants = vec!["no-spof".to_owned(), "a-later-rule".to_owned()];
    doc.custom_rules = RuleKind::ALL
        .iter()
        .map(|kind| CustomRule {
            id: id(format!("rule-{kind}")),
            kind: kind.clone(),
            from_role: "access".to_owned(),
            to_role: "core".to_owned(),
            min: 2.,
            subnet: text("192.0.2.0/24"),
            pattern: text("sw-*"),
            other: unknown("rule"),
        })
        .collect();
    doc.enforced_rules = Some(vec!["no-spof".to_owned(), "rule-count".to_owned()]);
    let kept = |of: &str| -> Vec<Value> { vec![Value::Object(unknown(of))] };
    doc.interfaces = kept("interfaces");
    let picture = |name: &str| json!({"id": name, "kind": "picture", "width": 1, "height": 1, "href": PIXEL});
    let mut assets = kept("assets");
    assets.extend([
        picture("sha256-logo-light"),
        picture("sha256-logo-dark"),
        picture("sha256-service"),
        picture("sha256-floor"),
    ]);
    doc.assets = assets.into();
    doc.custom_fields = kept("customFields");
    doc.other = unknown("document");
    doc
}
