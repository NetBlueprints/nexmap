//! Broken and malicious input. Every reader must answer with a value or an error,
//! quickly, whatever it is given.

// Helpers outside a test function may unwrap too.
#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/vsdx.rs"]
mod vsdx;

use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use common::*;
use nexmap_import::{ImportError, Preview, detect_commands, limits, read, read_text};
use nexmap_model::Document;

const GRAPHML: &str = r#"<?xml version="1.0"?><graphml><key id="d" attr.name="label"/><graph>
  <node id="a"><data key="d">Core &amp; Router</data></node><node id="b"><data key="d">&#x41;</data></node>
  <edge source="a" target="b"/></graph></graphml>"#;
const DRAWIO: &str = r#"<mxfile><diagram name="P"><mxGraphModel><root><mxCell id="0"/>
  <mxCell id="1" value="&lt;b&gt;fw&lt;/b&gt;" vertex="1"/><object id="2" label="x"><mxCell vertex="1"/></object>
  <mxCell id="3" edge="1" source="1" target="2" value="up"/></root></mxGraphModel></diagram></mxfile>"#;
const NMAP: &str = r#"<nmaprun><host><status state="up"/><address addr="10.0.0.1" addrtype="ipv4"/>
  <hostnames><hostname name="gw.example"/></hostnames><os><osmatch name="Linux"/></os></host></nmaprun>"#;
const NETBOX: &str = r#"{"results":[{"name":"sw-1","device_role":{"name":"switch"},"device_type":{"model":"X","manufacturer":{"name":"Acme"}},"primary_ip":{"address":"10.0.0.2/24"}}]}"#;
const TOPOLOGY: &str = r#"{"devices":[{"name":"R1","type":"router","ip":"10.0.0.1"},{"name":"R2","notes":"a\nb"}],"links":[{"source":"R1","target":"R2"}]}"#;
const TABLES: &[&str] = &[
    "name,type,ip,notes\nR1,router,10.0.0.1,\"a \"\"b\"\", c\"\nR2;x,switch,,\n",
    "source;target;vlan;mode\nsw1;sw2;10,20;trunk\nsw1;nope;;\n",
    "cidr\tgateway\tvlan_id\n10.0.0.0/24\t10.0.0.1\t10\n",
    "vlan_id,name\n10,Users\n5000,Odd\nten,Bad\n",
];

/// Damaged copies tried of each sample.
const DAMAGED_COPIES: usize = 150;

/// One of each kind of file, with the name it would have.
fn samples() -> Vec<(Vec<u8>, &'static str)> {
    let mut all = vec![
        (GRAPHML.into(), "x.graphml"),
        (DRAWIO.into(), "x.drawio"),
        (NMAP.into(), "x.xml"),
        (NETBOX.into(), "x.json"),
        (TOPOLOGY.into(), "x.json"),
        (vsdx::office(), "x.vsdx"),
    ];
    let services = [SERVICES_SCHOOL, SERVICES_WIKI, SERVICES_MACHINES, SERVICES_COMPANY];
    all.extend(services.map(|t| (t.as_bytes().to_vec(), "x.csv")));
    all.extend(TABLES.iter().map(|t| (t.as_bytes().to_vec(), "x.csv")));
    all.extend(COMMAND_OUTPUT.iter().map(|t| (t.as_bytes().to_vec(), "x.txt")));
    all
}

/// Fails the test, instead of hanging it, when `work` takes too long.
fn within<T: Send + 'static>(seconds: u64, what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || sender.send(work()));
    match receiver.recv_timeout(Duration::from_secs(seconds)) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("{what} took more than {seconds} seconds"),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            worker.join().map(|_| unreachable!()).unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        }
    }
}

/// Small, repeatable pseudo-random numbers.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }
}

/// Damages a copy of `bytes`: flips, cuts, repeats and swaps pieces about.
fn mutate(bytes: &[u8], dice: &mut Dice) -> Vec<u8> {
    const NASTY: &[&[u8]] = &[
        b"<",
        b">",
        b"&",
        b"\"",
        b"\0",
        b"[",
        b"{",
        b"\r",
        b"\n",
        b"\xff",
        b"/",
        b"#",
        b":",
        b"::",
        b",",
        b"\t",
        b"99999999999999999999",
        b"-1",
        b"\xe2\x80\xa8",
        b"]]>",
        b"<!--",
        b"0/0/0",
        b"NaN",
        b" - 4294967295",
    ];
    let mut out = bytes.to_vec();
    for _ in 0..=dice.roll(6) {
        let at = dice.roll(out.len());
        let end = (at + dice.roll(40)).min(out.len());
        match dice.roll(6) {
            0 if !out.is_empty() => out[at] = dice.roll(256) as u8,
            1 => out.truncate(at),
            2 => drop(out.drain(at..end)),
            3 => {
                let piece = out[at..end].repeat(1 + dice.roll(20));
                out.splice(at..at, piece);
            }
            4 => drop(out.splice(at..at, NASTY[dice.roll(NASTY.len())].iter().copied())),
            _ => {
                let piece = out[at..end].to_vec();
                let to = dice.roll(out.len());
                out.splice(to..to, piece);
            }
        }
    }
    out
}

/// Takes an import all the way, and checks that the design is still sound.
fn carry_out(mut preview: Preview, document: &Document) {
    preview.refresh(document);
    for change in &mut preview.changes {
        change.on = true;
    }
    let after = applied(&preview, document);
    for link in after.links.iter() {
        for (device, port) in
            [(&link.source_id, &link.source_iface_id), (&link.target_id, &link.target_iface_id)]
        {
            let device = after.devices.get(device.as_str()).expect("a link ends on a device");
            assert!(port.as_ref().is_none_or(|p| device.interface(p.as_str()).is_some()));
        }
    }
    assert!(after.devices.iter().all(|d| d.x.is_finite() && d.y.is_finite()));
    assert!(after.devices.iter().all(|d| d.name.chars().count() <= limits::MAX_NAME));
    preview.totals();
}

#[test]
fn damaged_files_are_read_or_refused_but_never_crash() {
    within(400, "reading damaged files", || {
        let document = design(vec![switch("sw1", &["Gi1/0/1"]), switch("sw2", &[])], vec![], vec![]);
        let mut dice = Dice(0x2545_f491_4f6c_dd1d);
        for (bytes, name) in samples() {
            let whole = read(&bytes, Some(name), &document);
            assert!(whole.is_ok(), "{name}: {:?}", whole.err());
            for _ in 0..DAMAGED_COPIES {
                let bad = mutate(&bytes, &mut dice);
                for name in [Some(name), None] {
                    match read(&bad, name, &document) {
                        Ok(preview) => carry_out(preview, &document),
                        Err(error) => {
                            let message = error.to_string();
                            assert!(message.ends_with('.') && message.len() < 400, "{message}");
                        }
                    }
                }
            }
        }
    });
}

#[test]
fn damaged_parts_inside_a_sound_archive_never_crash() {
    within(120, "reading damaged drawings", || {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(vsdx::office())).unwrap();
        let parts: Vec<(String, Vec<u8>)> = (0..archive.len())
            .map(|i| {
                let mut part = archive.by_index(i).unwrap();
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut part, &mut bytes).unwrap();
                (part.name().unwrap().into_owned(), bytes)
            })
            .collect();
        for _ in 0..DAMAGED_COPIES {
            let bad: Vec<(&str, Vec<u8>)> = parts
                .iter()
                .map(|(name, bytes)| {
                    let hit = dice.roll(3) == 0;
                    (name.as_str(), if hit { mutate(bytes, &mut dice) } else { bytes.clone() })
                })
                .collect();
            let files: Vec<(&str, &[u8])> = bad.iter().map(|(n, b)| (*n, b.as_slice())).collect();
            if let Ok(preview) = read(&vsdx::zip(&files), None, &empty()) {
                carry_out(preview, &empty());
            }
        }
    });
}

#[test]
fn every_prefix_of_every_file_is_safe() {
    within(120, "reading cut files", || {
        for (bytes, name) in samples() {
            for end in (0..bytes.len()).step_by(1 + bytes.len() / 60) {
                if let Ok(preview) = read(&bytes[..end], Some(name), &empty()) {
                    carry_out(preview, &empty());
                }
            }
        }
    });
}

#[test]
fn a_file_over_the_size_limit_is_refused_before_it_is_read() {
    let big = vec![b'a'; limits::MAX_INPUT_BYTES + 1];
    assert_eq!(read(&big, None, &empty()).unwrap_err(), ImportError::TooLarge { megabytes: 21 });
    let text = String::from_utf8(big).unwrap();
    assert_eq!(read_text(&text, &empty()).unwrap_err(), ImportError::TooLarge { megabytes: 21 });
}

#[test]
fn a_zip_bomb_is_abandoned_at_the_limit() {
    let zeros = vec![b' '; limits::MAX_PART_BYTES as usize + 1_000_000];
    let mut bomb = vsdx::zip(&[("visio/pages/pages.xml", &zeros)]);
    drop(zeros);
    assert!(bomb.len() < 1_000_000);
    // Making it takes a while as well, and is not what is measured.
    let started = Instant::now();
    let refused = |bytes: &[u8]| read(bytes, Some("x.vsdx"), &empty()).unwrap_err();
    assert_eq!(refused(&bomb), ImportError::UnpacksTooBig { megabytes: 60 });
    // Claiming to be small does not get it any further.
    let entry = bomb.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
    bomb[entry + 24..entry + 28].copy_from_slice(&10_u32.to_le_bytes());
    refused(&bomb);
    assert!(started.elapsed() < Duration::from_secs(60), "{:?}", started.elapsed());
}

#[test]
fn an_archive_with_too_many_parts_is_refused() {
    let names: Vec<String> = (0..=limits::MAX_PARTS).map(|i| format!("f{i}")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    let error = read(&vsdx::zip(&files), Some("x.vsdx"), &empty()).unwrap_err();
    assert_eq!(error, ImportError::TooManyParts { limit: limits::MAX_PARTS });
}

#[test]
fn drawings_that_cannot_be_read_say_what_to_do() {
    let refused = |bytes: &[u8]| read(bytes, Some("x.vsdx"), &empty()).unwrap_err();
    assert_eq!(refused(&[0xd0, 0xcf, 0x11, 0xe0, 0, 0, 0, 0]), ImportError::OldVisio);
    assert_eq!(refused(&vsdx::zip(&[("word/document.xml", b"<a/>")])), ImportError::NothingToRead);
    assert_eq!(refused(b"PK"), ImportError::BadArchive);
    let mut locked = vsdx::zip(&[("visio/pages/pages.xml", b"<Pages/>")]);
    let entry = locked.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
    locked[6] |= 1;
    locked[entry + 8] |= 1;
    assert_eq!(refused(&locked), ImportError::Encrypted);
}

#[test]
fn entities_are_never_expanded_or_fetched() {
    let laughs: String =
        (1..10).map(|i| format!("<!ENTITY l{i} \"{}\">", format!("&l{};", i - 1).repeat(10))).collect();
    let bomb =
        format!("<!DOCTYPE graphml [<!ENTITY l0 \"lol\">{laughs}]><graphml><node id=\"&l9;\"/></graphml>");
    let file = "<!DOCTYPE graphml [<!ENTITY x SYSTEM \"file:///etc/hostname\">]><graphml><graph><node id=\"a\"><data key=\"name\">&x;</data></node></graph></graphml>";
    for xml in [bomb.as_str(), file] {
        assert_eq!(read_text(xml, &empty()).unwrap_err(), ImportError::DocumentType);
    }
    let pages = "<!DOCTYPE Pages [<!ENTITY a \"b\">]><Pages>&a;</Pages>";
    let drawing = vsdx::zip(&[("visio/pages/pages.xml", pages.as_bytes())]);
    assert_eq!(read(&drawing, None, &empty()).unwrap_err(), ImportError::DocumentType);
}

#[test]
fn deep_nesting_is_refused_without_running_out_of_stack() {
    let deep = |open: &str, close: &str| open.repeat(100_000) + &close.repeat(100_000);
    let xml = format!("<graphml>{}</graphml>", deep("<graph>", "</graph>"));
    let limit = limits::MAX_XML_DEPTH;
    assert_eq!(read_text(&xml, &empty()).unwrap_err(), ImportError::TooDeep { limit });
    let json = format!("{{\"devices\":[{}]}}", deep("{\"a\":", "}").replace("::", ":"));
    assert_eq!(read_text(&json, &empty()).unwrap_err(), ImportError::BadJson);
    // Lists are read past, not stored, so depth there does no harm.
    let json = format!("{{\"devices\":{}}}", deep("[", "]"));
    let _ = read_text(&json, &empty());
}

#[test]
fn huge_diagrams_are_cut_and_say_so() {
    let nodes: String = (0..limits::MAX_DEVICES + 10).map(|i| format!("<node id=\"n{i}\"/>")).collect();
    let preview = read_text(&format!("<graphml>{nodes}</graphml>"), &empty()).unwrap();
    assert_eq!((preview.changes.len(), preview.skipped), (limits::MAX_DEVICES, 10));
    assert!(said(&preview, "Only the first 20,000 devices"));

    let rows = "{},".repeat(limits::MAX_LINKS + 10);
    let json = format!("{{\"results\":[{}{{}}]}}", rows);
    let preview = read_text(&json, &empty()).unwrap();
    assert_eq!(preview.changes.len(), limits::MAX_DEVICES);
}

#[test]
fn stored_text_is_clamped() {
    let big = "x".repeat(50_000);
    let json = format!(r#"{{"devices":[{{"name":"{big}","vendor":"{big}","notes":"{big}","ip":"{big}"}}]}}"#);
    let (doc, _) = import(&json, &empty());
    let device = doc.devices.at(0).unwrap();
    for text in [Some(&device.name), device.vendor.as_ref(), device.management_ip.as_ref()] {
        assert_eq!(text.unwrap().len(), limits::MAX_NAME);
    }
    assert_eq!(device.notes.as_ref().unwrap().len(), limits::MAX_TEXT);
}

#[test]
fn absurd_coordinates_stay_on_the_canvas() {
    let mut v = vsdx::Visio::default();
    let shapes = v.device(1, "Router", 1e300, f64::NAN, "a")
        + &v.device(2, "__proto__", 9e6, 1., "b")
        + &v.device(3, "Switch", -9e6, 1., "c");
    let ends = "<Connect FromSheet='2' FromCell='Controls.Row_1' ToSheet='3'/>";
    let preview = read(&v.page(shapes, ends.into()), None, &empty()).unwrap();
    let doc = applied(&preview, &empty());
    assert_eq!(doc.devices.len(), 3);
    assert!(doc.devices.iter().all(|d| d.x.abs() <= nexmap_model::MAX_COORD));
}

#[test]
fn crafted_text_is_read_in_reasonable_time() {
    let repeat = |line: &str, n: usize| line.repeat(n);
    let long = |head: &str, body: &str, n: usize| format!("{head}{}\n", body.repeat(n));
    let sessions: String = (0..30_000).map(|i| format!("h{i}#show run\ninterface Gi1/0/{i}\n")).collect();
    let blocks: String = (0..30_000)
        .map(|i| {
            format!(
                "-----\nDevice ID: host-{}\n  IP address: 10.{}.{}.1\nInterface: Gi1/0/{},  Port ID (outgoing port): Gi0/{}\n",
                i % 7000,
                i % 200,
                i % 250,
                i % 48,
                i % 24
            )
        })
        .collect();
    let ports: String = (0..200)
        .flat_map(|i| (0..110).map(move |j| (i, j)))
        .map(|(i, j)| {
            format!("-----\nDevice ID: peer\nInterface: Gi0/{i},  Port ID (outgoing port): Gi1/{j}\n")
        })
        .collect();
    let edges = "<edge source=\"a\" target=\"b\"/>".repeat(200_000);
    let apps = |row: &dyn Fn(usize) -> String| {
        "Service,Runs on,Needs,Owner\n".to_owned() + &(0..20_000).map(row).collect::<String>()
    };
    let cases = vec![
        ("services in a row", apps(&|i| format!("s{i},s{},s{},p{i}\n", i + 1, i + 1))),
        (
            "services with odd needs",
            apps(&|i| format!("service {i},host {i},\"servce {i}, sevrice {i}/x{i}\",\n")),
        ),
        ("one service again and again", apps(&|i| format!("Mail,host{},Mail or DNS,\n", i % 7))),
        ("brackets", apps(&|_| format!("a,b,{},\n", "(".repeat(300)))),
        (
            "a long way",
            format!("Service,Runs on,Needs\nMail,{},{}\n", repeat("a > ", 200_000), repeat("b / ", 200_000)),
        ),
        (
            "many needs",
            format!(
                "Service,Runs on,Needs\nMail,a,\"{}\"\n",
                (0..200_000).map(|i| format!("n{i}, ")).collect::<String>()
            ),
        ),
        (
            "slashes",
            "sw1#show lldp neighbors detail\n".to_owned() + &long("Neighbor ", "/", 4_000).repeat(400),
        ),
        ("one long line", long("Device ID: ", "x", 5_000_000)),
        ("spaces", long("", " ", 5_000_000) + "Device ID: x"),
        ("addresses", long("", "1.2.3.4 ", 500_000)),
        (
            "status rows",
            "Port Name Status Vlan\n".to_owned() + &long("Gi1/0/1 ", "connected ", 3_000).repeat(200),
        ),
        ("vlan rows", "VLAN Name Status Ports\n".to_owned() + &long("1 ", "a ", 2_000).repeat(200)),
        ("ranges", repeat("interface range Gi1/0/1 - 4294967295, Gi2/0/1 - 99999\n", 5_000)),
        ("many devices", sessions),
        ("mac rows", repeat("10 aabb.cc00.0001 DYNAMIC Gi1/0/1\n", 60_000)),
        ("neighbours", "core#show cdp neighbors detail\n".to_owned() + &blocks),
        ("parallel links", "core#show cdp neighbors detail\n".to_owned() + &ports),
        ("quotes", "name,notes\n\"".to_owned() + &repeat("\"\",", 1_000_000)),
        (
            "angle brackets",
            format!("<mxfile><mxCell id=\"1\" vertex=\"1\" value=\"{}\"/></mxfile>", repeat("&lt;", 300_000)),
        ),
        (
            "ampersands",
            format!("<mxfile><mxCell id=\"1\" vertex=\"1\" value=\"{}\"/></mxfile>", repeat("&", 1_000_000)),
        ),
        ("attributes", format!("<graphml {}/>", repeat("a=\"\" ", 1_000_000))),
        ("edges", format!("<graphml><node id=\"a\"/><node id=\"b\"/>{edges}</graphml>")),
        ("numbers", format!("{{\"devices\":[{}0]}}", repeat("0,", 3_000_000))),
    ];
    for (what, text) in cases {
        // The machines of GitHub take several times as long as a desk.
        within(60, what, move || {
            detect_commands(&text);
            for name in ["x.txt", "x.csv", "x.json"] {
                if let Ok(preview) = read(text.as_bytes(), Some(name), &empty()) {
                    carry_out(preview, &empty());
                }
            }
        });
    }
}

#[test]
fn a_big_drawing_stays_quick() {
    within(30, "a big drawing", || {
        let mut v = vsdx::Visio::default();
        let (mut shapes, mut ends) = (String::new(), String::new());
        for i in 0..3_000_u32 {
            shapes += &v.device(i + 1, "Switch", f64::from(i % 60), f64::from(i / 60), &format!("sw{i}"));
        }
        for i in 0..2_999 {
            let (wire, connects) = v.wire(10_000 + i, i + 1, i + 2, None);
            shapes += &wire;
            ends += &connects;
        }
        let doc = applied(&read(&v.page(shapes, ends), None, &empty()).unwrap(), &empty());
        assert_eq!((doc.devices.len(), doc.links.len()), (3_000, 2_999));
    });
}
