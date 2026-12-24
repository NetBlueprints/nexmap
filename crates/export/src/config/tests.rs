use std::io::Cursor;

use nexmap_model::*;

use super::*;
use crate::testing::{device, link, port};

fn with(port: Interface, edit: impl FnOnce(&mut Interface)) -> Interface {
    let mut port = port;
    edit(&mut port);
    port
}

fn ip(text: &str) -> impl FnOnce(&mut Interface) {
    let text = text.to_owned();
    move |p| p.ip = Some(text)
}

/// One small site, with ports named the way each platform names them.
fn site(switch: [&str; 5], router: [&str; 4]) -> Document {
    let mut d = Document::new("HQ network");
    let mut add = |id: &str, kind, name: &str, address: Option<&str>, interfaces: Vec<Interface>| {
        let new = device(&d, id, kind, 0., 0.);
        d.devices.insert(Device {
            name: name.into(),
            management_ip: address.map(Into::into),
            interfaces,
            ..new
        });
    };
    let [p1, p2, p3, p4, p5] = switch;
    add(
        "sw",
        DeviceType::Switch,
        "access-sw-1",
        Some("10.0.99.2"),
        vec![
            port("s1", p1),
            with(port("s2", p2), |p| p.vlan = Some(10)),
            port("s3", p3),
            port("s4", p4),
            port("s5", p5),
        ],
    );
    add("core", DeviceType::Switch, "core-sw", None, vec![port("c1", "Gi1/0/1")]);
    let [r1, r2, r3, r4] = router;
    let sub = with(port("r3", r3), |p| (p.ip, p.vlan) = (Some("10.0.10.1".into()), Some(10)));
    add(
        "rt",
        DeviceType::Router,
        "edge router",
        None,
        vec![
            with(port("r1", r1), ip("192.0.2.2/30")),
            port("r2", r2),
            sub,
            with(port("r4", r4), ip("2001:db8::1/64")),
        ],
    );
    add(
        "srv",
        DeviceType::Server,
        "app01",
        Some("10.0.10.20"),
        vec![port("e0", "eth0"), port("e1", "idrac")],
    );
    let tagged = with(port("d1", "eno1.99"), |p| (p.ip, p.vlan) = (Some("10.0.99.21".into()), Some(99)));
    add("db", DeviceType::Server, "db01", Some("10.0.10.21"), vec![port("d0", "eno1"), tagged]);
    add("pc", DeviceType::EndUser, "Front desk", None, vec![]);
    add("isp", DeviceType::Isp, "ISP", None, vec![]);

    let mut join =
        |id: &str, a: &str, ap: &str, b: &str, bp: &str, mode: Option<LinkMode>, vlan: &str, native: &str| {
            let some = |t: &str| (!t.is_empty()).then(|| t.to_owned());
            let l = Link {
                source_iface_id: some(ap).map(Into::into),
                target_iface_id: some(bp).map(Into::into),
                mode,
                vlan: some(vlan),
                native_vlan: some(native),
                ..link(&d, id, a, b)
            };
            d.links.insert(l);
        };
    join("l1", "sw", "s1", "core", "c1", Some(LinkMode::Trunk), "10,20-21", "99");
    join("l2", "srv", "e0", "sw", "s2", None, "", "");
    join("l3", "sw", "s3", "pc", "", Some(LinkMode::Access), "Voice", "");
    join("l4", "sw", "s4", "pc", "", None, "", "");
    join("l5", "rt", "r1", "isp", "", None, "", "");
    join("l6", "rt", "r2", "core", "", Some(LinkMode::Trunk), "10", "");
    d.vlans.extend([Vlan::new(10, "Staff"), Vlan::new(20, "Voice"), Vlan::new(99, "Mgmt net")]);
    let subnet = |cidr: &str, gateway: &str, vlan| Subnet {
        gateway: Some(gateway.into()),
        vlan_id: Some(vlan),
        ..Subnet::new(cidr)
    };
    d.subnets.extend([subnet("10.0.10.0/24", "10.0.10.1", 10), subnet("10.0.99.0/24", "10.0.99.1", 99)]);
    d
}

type Names = ([&'static str; 5], [&'static str; 4]);

const NAMES: [(Syntax, Names); 5] = [
    (
        Syntax::CiscoIos,
        (
            ["Gi1/0/1", "Gi1/0/2", "Gi1/0/3", "Gi1/0/4", "Gi1/0/5"],
            ["Gi0/0/0", "Gi0/0/1", "Gi0/0/1.10", "Loopback0"],
        ),
    ),
    (
        Syntax::AristaEos,
        (
            ["Ethernet1", "Ethernet2", "Et3", "Et4", "Et5"],
            ["Ethernet1", "Ethernet2", "Ethernet2.10", "Loopback0"],
        ),
    ),
    (
        Syntax::Junos,
        (
            ["ge-0/0/0", "ge-0/0/1", "ge-0/0/2", "ge-0/0/3", "ge-0/0/4"],
            ["ge-0/0/0", "ge-0/0/1", "ge-0/0/1.10", "lo0"],
        ),
    ),
    (
        Syntax::ArubaCx,
        (["1/1/1", "1/1/2", "1/1/3", "1/1/4", "1/1/5"], ["1/1/1", "1/1/2", "1/1/2.10", "loopback 0"]),
    ),
    (
        Syntax::RouterOs,
        (
            ["ether1", "ether2", "ether3", "ether4", "ether5"],
            ["ether1", "sfp-sfpplus1", "sfp-sfpplus1.10", "lo"],
        ),
    ),
];

fn cisco() -> Document {
    let (switch, router) = NAMES[0].1;
    site(switch, router)
}

fn build(d: &Document, id: &str, syntax: Option<Syntax>) -> DeviceConfig {
    device_config(d, d.devices.get(id).unwrap(), syntax)
}

#[test]
fn each_syntax_matches_the_web_app_line_for_line() {
    let golden: [(&str, &str); 5] = [
        (include_str!("fixtures/cisco-ios-switch.txt"), include_str!("fixtures/cisco-ios-router.txt")),
        (include_str!("fixtures/arista-eos-switch.txt"), include_str!("fixtures/arista-eos-router.txt")),
        (include_str!("fixtures/junos-switch.txt"), include_str!("fixtures/junos-router.txt")),
        (include_str!("fixtures/aruba-cx-switch.txt"), include_str!("fixtures/aruba-cx-router.txt")),
        (include_str!("fixtures/routeros-switch.txt"), include_str!("fixtures/routeros-router.txt")),
    ];
    for ((syntax, (switch, router)), (want_switch, want_router)) in NAMES.into_iter().zip(golden) {
        let d = site(switch, router);
        assert_eq!(build(&d, "sw", Some(syntax)).text, want_switch, "{syntax:?} switch");
        assert_eq!(build(&d, "rt", Some(syntax)).text, want_router, "{syntax:?} router");
    }
    assert_eq!(build(&cisco(), "srv", None).text, include_str!("fixtures/netplan-with-bmc.txt"));
    assert_eq!(build(&cisco(), "db", None).text, include_str!("fixtures/netplan-server.txt"));
}

/// Lines a device would act on.
fn live(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with(['!', '#']))
}

/// Matches a line against words, where `<h>` is a host name or VLAN name, `<n>`
/// numbers and lists, `<a>` addresses, `<p>` port names and `<t>` harmless text to
/// the end or to a closing quote.
fn matches(line: &str, pattern: &str) -> bool {
    let Some((before, rest)) = pattern.split_once('<') else { return line == pattern };
    let Some(line) = line.strip_prefix(before) else { return false };
    let Some((class, after)) = rest.split_once('>') else { return false };
    let accepts = |c: char| match class {
        "h" => c.is_ascii_alphanumeric() || c == '-' || c == '_',
        "n" => c.is_ascii_digit() || c == ',' || c == '-',
        "a" => c.is_ascii_hexdigit() || ".:/ ".contains(c),
        "p" => c.is_ascii_alphanumeric() || "/.:_-, ".contains(c),
        _ => c.is_ascii_alphanumeric() || " ._:/()+,-".contains(c),
    };
    let end = line.find(|c| !accepts(c)).unwrap_or(line.len());
    let from = usize::from(class != "t");
    (from..=end).rev().any(|i| line.is_char_boundary(i) && matches(&line[i..], after))
}

/// Every command any generator can write. A new one has to be added here on purpose.
fn allowed(syntax: Syntax) -> &'static [&'static str] {
    match syntax {
        Syntax::CiscoIos | Syntax::AristaEos | Syntax::ArubaCx => &[
            "hostname <h>",
            "vlan <n>",
            "   name <h>",
            "   exit",
            "interface <p>",
            "   description <t>",
            "   no switchport",
            "   routing",
            "   no routing",
            "   no shutdown",
            "   switchport mode access",
            "   switchport mode trunk",
            "   switchport access vlan <n>",
            "   switchport trunk native vlan <n>",
            "   switchport trunk allowed vlan <n>",
            "   switchport trunk allowed vlan add <n>",
            "   vlan access <n>",
            "   vlan trunk native <n>",
            "   vlan trunk allowed <n>",
            "   encapsulation dot1Q <n>",
            "   encapsulation dot1q <n>",
            "   encapsulation dot1q vlan <n>",
            "   ip address <a>",
            "   ipv6 address <a>",
            "   ip static <a>",
            "   default-gateway <a>",
            "ip default-gateway <a>",
            "ip route 0.0.0.0/0 <a>",
        ],
        Syntax::Junos => &[
            "set system host-name <h>",
            "set vlans <h> vlan-id <n>",
            "set vlans <h> l3-interface irb.<n>",
            "set routing-options static route 0.0.0.0/0 next-hop <a>",
            "set interfaces <p> description \"<t>\"",
            "set interfaces <p> unit <n> description \"<t>\"",
            "set interfaces <p> vlan-tagging",
            "set interfaces <p> unit <n> vlan-id <n>",
            "set interfaces <p> native-vlan-id <n>",
            "set interfaces <p> unit <n> family inet address <a>",
            "set interfaces <p> unit <n> family inet6 address <a>",
            "set interfaces <p> unit 0 family ethernet-switching interface-mode access",
            "set interfaces <p> unit 0 family ethernet-switching interface-mode trunk",
            "set interfaces <p> unit 0 family ethernet-switching vlan members <n>",
        ],
        Syntax::RouterOs => &[
            "/system identity set name=\"<h>\"",
            "/interface ethernet set [ find default-name=<p> ] comment=\"<t>\"",
            "/interface bridge add name=bridge1 vlan-filtering=no",
            "/interface bridge port add bridge=bridge1 interface=<p>",
            "/interface bridge port add bridge=bridge1 interface=<p> pvid=<n>",
            "/interface bridge port add bridge=bridge1 interface=<p> frame-types=admit-only-vlan-tagged",
            "/interface bridge port add bridge=bridge1 interface=<p> pvid=<n> frame-types=admit-only-untagged-and-priority-tagged",
            "/interface vlan add name=<p> interface=<p> vlan-id=<n>",
            "/interface vlan add name=<p> interface=<p> vlan-id=<n> comment=\"<t>\"",
            "/interface bridge vlan add bridge=bridge1 vlan-ids=<n> tagged=<p>",
            "/interface bridge vlan add bridge=bridge1 vlan-ids=<n> untagged=<p>",
            "/interface bridge vlan add bridge=bridge1 vlan-ids=<n> tagged=<p> untagged=<p>",
            "/interface bridge vlan add bridge=bridge1 vlan-ids=<n> tagged=<p> comment=\"<h>\"",
            "/interface bridge vlan add bridge=bridge1 vlan-ids=<n> untagged=<p> comment=\"<h>\"",
            "/interface bridge vlan add bridge=bridge1 vlan-ids=<n> tagged=<p> untagged=<p> comment=\"<h>\"",
            "/ip address add address=<a> interface=<p>",
            "/ipv6 address add address=<a> interface=<p>",
            "/ip route add dst-address=0.0.0.0/0 gateway=<a>",
        ],
        Syntax::Netplan => &[
            "network:",
            "  version: 2",
            "  ethernets:",
            "  ethernets: {}",
            "  vlans:",
            "    \"<p>\":",
            "    \"<p>\": {}",
            "      addresses:",
            "      routes:",
            "      id: <n>",
            "      link: \"<p>\"",
            "        - \"<a>\"",
            "        - to: \"0.0.0.0/0\"",
            "          via: \"<a>\"",
        ],
    }
}

fn check(syntax: Syntax, text: &str) -> usize {
    assert!(text.chars().all(|c| c == '\n' || (' '..='~').contains(&c)), "{syntax:?}: {text:?}");
    for line in live(text) {
        assert!(allowed(syntax).iter().any(|p| matches(line, p)), "{syntax:?}: {line:?}");
    }
    live(text).count()
}

const PAYLOADS: [&str; 9] = [
    "x\nusername evil privilege 15 secret pwned",
    "x\r\nip http server",
    "x snmp-server community public y\u{85}z\u{b}\u{c}\u{1b}[2J\u{0}",
    "x\"; /user add name=evil password=pwned; :put \"",
    "$(reboot) `id` \\\" [/system reboot] {evil} #! ?",
    "\"\n  evil: true\n\"",
    "x\"\nset system root-authentication plain-text-password evil",
    "! TODO\nno aaa new-model",
    "é\u{202e}evil\u{200b}\nshutdown",
];

/// Puts `bad` in every text field a project has.
fn poison(mut d: Document, bad: &str) -> Document {
    d.project.name = bad.into();
    let devices: Vec<Id> = d.devices.ids().cloned().collect();
    for id in &devices {
        d.devices.update(id.as_str(), |x| {
            x.name += bad;
            for field in [&mut x.vendor, &mut x.model, &mut x.role, &mut x.notes] {
                *field = Some(bad.into());
            }
            x.management_ip = x.management_ip.take().map(|ip| ip + bad);
            let own = x.interfaces.clone();
            x.interfaces.extend(own.iter().map(|p| Interface {
                id: format!("{}x", p.id).into(),
                name: format!("{}{bad}", p.name),
                ..p.clone()
            }));
            x.interfaces.extend(own.iter().enumerate().map(|(n, p)| Interface {
                id: format!("{}y", p.id).into(),
                name: format!("Vlan{}", n + 2),
                ip: Some(format!("10.9.{n}.1/24{bad}")),
                ..p.clone()
            }));
            x.interfaces.push(with(port(&format!("{id}z"), bad), |p| p.vlan = Some(7)));
        });
    }
    for l in d.links.clone().iter() {
        d.links.insert(Link {
            id: format!("{}t", l.id).into(),
            source_iface_id: None,
            target_iface_id: None,
            source_interface: Some(format!("a{bad}")),
            target_interface: Some(bad.into()),
            ..l.clone()
        });
        d.links.update(l.id.as_str(), |l| {
            l.vlan = Some(format!("{},{bad}", l.vlan.as_deref().unwrap_or_default()));
            l.native_vlan = Some(format!("{}{bad}", l.native_vlan.as_deref().unwrap_or_default()));
            (l.name, l.lacp) = (Some(bad.into()), Some(bad.into()));
        });
    }
    let vlans: Vec<Id> = d.vlans.ids().cloned().collect();
    vlans.iter().for_each(|id| {
        d.vlans.update(id.as_str(), |v| v.name += bad);
    });
    d.vlans.extend([Vlan::new(7, bad), Vlan::new(21, bad)]);
    d.subnets.insert(Subnet { gateway: Some(bad.into()), ..Subnet::new(format!("10.0.0.0/8{bad}")) });
    d
}

#[test]
fn no_field_can_add_a_command_in_any_syntax() {
    for syntax in Syntax::ALL {
        let mut checked = 0;
        for (_, (switch, router)) in NAMES {
            for bad in PAYLOADS {
                let d = poison(site(switch, router), bad);
                let configs = Configs::new(&d);
                checked += d
                    .devices
                    .iter()
                    .map(|x| check(syntax, &configs.build(x, Some(syntax)).text))
                    .sum::<usize>();
            }
        }
        assert!(checked > 100, "{syntax:?}");
    }
}

#[test]
fn the_list_of_commands_covers_clean_designs_too() {
    for (syntax, (switch, router)) in NAMES {
        let d = site(switch, router);
        assert!(["sw", "rt"].iter().all(|id| check(syntax, &build(&d, id, Some(syntax)).text) > 5));
    }
    assert!(!matches("ip http server", "ip route 0.0.0.0/0 <a>"));
}

#[test]
fn a_vlan_a_mask_or_a_gateway_is_never_made_up() {
    let mut d = Document::new("t");
    let sw = device(&d, "a", DeviceType::Switch, 0., 0.);
    d.devices.insert(Device {
        management_ip: Some("10.1.1.5".into()),
        interfaces: vec![port("p", "Gi1/0/1")],
        ..sw
    });
    d.devices.insert(device(&d, "pc", DeviceType::EndUser, 0., 0.));
    d.links.insert(Link { source_iface_id: Some("p".into()), ..link(&d, "x", "a", "pc") });
    for syntax in Syntax::ALL {
        let config = build(&d, "a", Some(syntax));
        let said = live(&config.text).collect::<Vec<_>>().join("\n").to_lowercase();
        for word in ["10.1.1", "vlan ", "password", "secret", "community", "permit"] {
            assert!(!said.contains(word), "{syntax:?} {word}: {said}");
        }
        assert!(config.todos.iter().any(|t| t.text.contains("10.1.1.5")), "{syntax:?}");
    }
}

#[test]
fn the_list_of_todos_is_the_one_in_the_text() {
    let d = cisco();
    for syntax in Syntax::ALL {
        for x in d.devices.iter() {
            let config = build(&d, x.id.as_str(), Some(syntax));
            let written: HashSet<&str> =
                config.text.lines().filter_map(|l| Some(l.split_once("TODO: ")?.1)).collect();
            assert_eq!(config.todos.iter().map(|t| t.text.as_str()).collect::<HashSet<_>>(), written);
        }
    }
}

#[test]
fn a_port_the_platform_refuses_is_commented_out() {
    let (switch, router) = NAMES[2].1;
    let config = build(&site(switch, router), "sw", Some(Syntax::CiscoIos));
    assert!(config.text.contains("!   interface ge-0/0/1"));
    assert!(!live(&config.text).any(|l| l.contains("switchport") || l.contains("ge-")));

    let mut d = cisco();
    d.links.retain(|_| false);
    let ports = ["Port 1", "port2", "eth0", "Po3"].iter().enumerate();
    let ports = ports.map(|(i, n)| with(port(&format!("g{i}"), n), |p| p.vlan = Some(10))).collect();
    d.devices.insert(Device { interfaces: ports, ..device(&d, "g", DeviceType::Switch, 0., 0.) });
    let text = build(&d, "g", Some(Syntax::CiscoIos)).text;
    assert_eq!(live(&text).filter(|l| l.starts_with("interface")).collect::<Vec<_>>(), ["interface Po3"]);
}

#[test]
fn a_clash_between_port_and_link_is_pointed_out() {
    let mut d = cisco();
    d.links.retain(|_| false);
    d.links.insert(Link {
        source_iface_id: Some("s1".into()),
        mode: Some(LinkMode::Trunk),
        ..link(&d, "l", "sw", "core")
    });
    d.links.insert(Link {
        source_iface_id: Some("s2".into()),
        vlan: Some("20".into()),
        ..link(&d, "m", "sw", "pc")
    });
    let config = build(&d, "sw", None);
    let has = |text: &str| config.todos.iter().any(|t| t.text.contains(text));
    assert!(has("the trunk lists no VLANs") && has("the port says VLAN 10 but its link says VLAN 20"));
}

#[test]
fn patching_through_a_panel_names_the_real_far_end() {
    let mut d = Document::new("t");
    let mut add = |id: &str, kind, interfaces| {
        d.devices.insert(Device { interfaces, ..device(&d, id, kind, 0., 0.) });
    };
    add("sw-a", DeviceType::Switch, vec![port("a1", "Gi1/0/1")]);
    let front = with(port("f", "1"), |p| p.through_to = Some("r".into()));
    let rear = with(port("r", "1r"), |p| (p.side, p.through_to) = (Some(Face::Rear), Some("f".into())));
    add("pp", DeviceType::PatchPanel, vec![front, rear]);
    add("sw-b", DeviceType::Switch, vec![port("b1", "Gi1/0/9")]);
    let end = |d: &str, p: &str| PortRef { device_id: d.into(), iface_id: p.into() };
    d.rack_cables.extend([
        RackCable::new(end("sw-a", "a1"), end("pp", "f"), "#000"),
        RackCable::new(end("pp", "r"), end("sw-b", "b1"), "#000"),
    ]);
    assert!(build(&d, "sw-a", None).text.contains("description to sw-b Gi1/0/9"));
}

#[test]
fn files_have_safe_names_and_each_its_own() {
    let mut d = Document::new("t");
    for (id, name) in
        [("a", "../../etc/passwd\n"), ("b", "CON"), ("c", ""), ("d", "SW"), ("e", "sw"), ("f", "sw")]
    {
        let new = device(&d, id, DeviceType::Switch, 0., 0.);
        d.devices.insert(Device { name: name.into(), ..new });
    }
    let new = device(&d, "forti", DeviceType::Firewall, 0., 0.);
    d.devices.insert(Device { vendor: Some("Fortinet".into()), ..new });
    let names = |export: &Export| -> Vec<String> {
        let zip = zip::ZipArchive::new(Cursor::new(export.bytes.clone())).unwrap();
        let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        names.sort();
        names
    };
    let all = all_configs(&d, &HashMap::new()).unwrap();
    assert_eq!(names(&all), ["SW.cfg", "_CON.cfg", "device.cfg", "etc-passwd.cfg", "sw-2.cfg", "sw-3.cfg"]);
    assert!(all.notes[0].starts_with("1 device was left out"));
    let picked = all_configs(&d, &HashMap::from([("forti".into(), Syntax::Junos)])).unwrap();
    assert!(names(&picked).contains(&"forti.conf".to_owned()) && picked.notes.is_empty());
}

#[test]
fn two_thousand_switches_are_written_quickly() {
    let mut d = Document::new("t");
    for i in 0..2000 {
        let interfaces = (0..24).map(|p| port(&format!("d{i}p{p}"), &format!("Gi1/0/{}", p + 1))).collect();
        let new = device(&d, &format!("d{i}"), DeviceType::Switch, 0., 0.);
        d.devices.insert(Device { interfaces, ..new });
        if i > 0 {
            let up = (i - 1) / 2;
            let l = Link {
                source_iface_id: Some(format!("d{i}p0").into()),
                target_iface_id: Some(format!("d{up}p{}", 1 + i % 2).into()),
                mode: Some(LinkMode::Trunk),
                vlan: Some("1-4094".into()),
                ..link(&d, &format!("l{i}"), &format!("d{i}"), &format!("d{up}"))
            };
            d.links.insert(l);
        }
    }
    let start = std::time::Instant::now();
    assert!(!all_configs(&d, &HashMap::new()).unwrap().bytes.is_empty());
    // About a second unoptimised; loose for a busy machine.
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn devices_with_one_name_get_a_file_each_without_counting_up_every_time() {
    let mut names = UsedNames::default();
    assert_eq!(names.unique("sw-3.cfg".into()), "sw-3.cfg");
    let first: Vec<_> = ["sw.cfg", "SW.cfg", "sw.cfg", "sw-3.cfg"].map(|n| names.unique(n.into())).into();
    assert_eq!(first, ["sw.cfg", "SW-2.cfg", "sw-4.cfg", "sw-3-2.cfg"]);
    let mut names = UsedNames::default();
    let all: HashSet<String> = (0..20_000).map(|_| names.unique("sw.cfg".into())).collect();
    assert_eq!(all.len(), 20_000);
    assert_eq!(names.tried, 20_000);
}
