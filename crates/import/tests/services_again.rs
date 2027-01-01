//! Tables of services pasted again into a design that somebody has worked on since, and workbooks
//! that were made to take long.

#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/vsdx.rs"]
#[allow(dead_code)]
mod vsdx;

use std::collections::BTreeSet;

use nexmap_import::{Group, Meant, Preview, Source, read};
use nexmap_model::{Document, Lifecycle, Service, StartOrder, Target};

struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }
    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.roll(of.len())]
    }
}

const NAMES: [&str; 22] = [
    "DNS",
    "Mail",
    "Files",
    "Wiki",
    "Postgres",
    "Docker",
    "Caddy (reverse proxy)",
    "Exchange 2019",
    "ERP",
    "Backup",
    "Active Directory",
    "Grafana",
    "VM-DB",
    "web-01",
    "Print",
    "DNS",
    "Mail",
    "Shop, old",
    "Web/App",
    "Kasse \u{200b}1",
    "DHCP & DNS",
    "pi",
];
const PLACES: [&str; 14] = [
    "srv-01",
    "SRV01",
    "srv 02",
    "nas",
    "",
    "?",
    "Docker",
    "Docker on srv-01",
    "cloud",
    "tbd",
    "srv-01, srv 02",
    "VM-DB",
    "web-01 on srv-01",
    "srv-011",
];
const NEEDS: [&str; 16] = [
    "",
    "DNS",
    "Mail, DNS",
    "Postgres and DNS",
    "DNS or AD",
    "internet",
    "-",
    "mail server",
    "DNS/DHCP",
    "srv-01",
    "2 of DNS, Mail, Files",
    "the firewall",
    "Postgress",
    "Wiki (optional)",
    "DNS\nFiles",
    "ERP; Files",
];
const OWNERS: [&str; 7] =
    ["", "Mia Holm", "mia holm", "IT team", "Mia Holm, Jon Berg", "n/a", "jon@example.net"];
const PRIOS: [&str; 7] = ["", "1", "2", "3", "high", "P2", "low"];

fn made(dice: &mut Dice) -> String {
    let mut out = String::from("Service\tRuns on\tNeeds\tOwner\tPriority\tStatus\tNotes\tPorts\tAddress\n");
    let mut names: Vec<&str> = Vec::new();
    for _ in 0..2 + dice.roll(7) {
        let name = dice.one(&NAMES);
        if std::env::var("DOUBLES").is_err() && names.contains(&name) {
            continue;
        }
        names.push(name);
        let cells = [
            name,
            dice.one(&PLACES),
            dice.one(&NEEDS),
            dice.one(&OWNERS),
            dice.one(&PRIOS),
            dice.one(&["", "live", "planned", "retired"]),
            dice.one(&["", "Ask Mia first", "two\nlines"]),
            dice.one(&["", "443", "53/udp", "80, 443"]),
            dice.one(&["", "192.0.2.7", "mail.example.net"]),
        ];
        let cells: Vec<String> = cells
            .iter()
            .map(|c| if c.contains('\n') { format!("\"{c}\"") } else { (*c).to_owned() })
            .collect();
        out += &(cells.join("\t") + "\n");
    }
    out
}

/// Answers all that is asked, by chance. The same key has the same answer the next time.
fn answer_all(preview: &mut Preview, doc: &Document, seed: u64) {
    for _ in 0..40 {
        let Some(question) = preview.questions.iter().find(|q| q.answer.is_none()).cloned() else { return };
        let hash = question.key.bytes().fold(seed, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let meant = match question.asked {
            nexmap_import::Asked::Together => [Meant::Both, Meant::OneIsEnough][hash as usize % 2].clone(),
            nexmap_import::Asked::Scale => question.offers[0].meant.clone(),
            _ => match hash % 5 {
                0 => Meant::NewService,
                1 => Meant::NewMachine,
                2 => Meant::Internet,
                _ => question.offers.first().map_or(Meant::NewService, |o| o.meant.clone()),
            },
        };
        let Source::Table(table) = &mut preview.source else { panic!("no table") };
        table.services.answer(&question.key, Some(meant));
        preview.refresh(doc);
    }
}

fn target(t: &Target) -> String {
    format!("{:?}/{:?}", t.kind, t.id)
}

/// All that a service says, piece by piece.
fn said(own: &Service) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let text = |name: &str, t: &Option<String>| t.as_ref().map(|t| format!("{name}={t}"));
    out.extend(
        [
            text("notes", &own.notes),
            text("address", &own.address),
            text("public", &own.public_name),
            text("priority", &own.priority),
            own.start_order.as_ref().map(|o| format!("order={o}")),
            own.status.as_ref().map(|o| format!("status={}", o.as_str())),
        ]
        .into_iter()
        .flatten(),
    );
    out.extend(own.runs_on.iter().enumerate().map(|(i, t)| format!("on {i} {}", target(t))));
    out.extend(own.keepers.iter().map(|k| format!("keeper {k}")));
    out.extend(own.ports.iter().map(|p| format!("port {:?} {:?}", p.port, p.protocol)));
    for n in own.needs.iter().filter(|n| !n.any_of.is_empty()) {
        let any: BTreeSet<String> = n.any_of.iter().map(target).collect();
        out.insert(format!("need {any:?} {:?} {:?}", n.optional, n.at_least));
    }
    out
}

/// What is ticked without a word only adds. All else waits for somebody.
#[test]
fn a_table_pasted_again_doubles_nothing_and_takes_nothing_away_unasked() {
    let (mut again_changes, mut lost, mut seen) = (Vec::new(), Vec::new(), 0);
    for seed in 1..std::env::var("SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(300u64) {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let text = made(&mut dice);
        let empty = Document::new("x");
        let Ok(mut first) = read(text.as_bytes(), Some("s.tsv"), &empty) else { continue };
        let Source::Table(_) = first.source else { continue };
        // What the answers mean for a name is another thing once it is there.
        let quiet = first.questions.iter().all(|q| q.asked == nexmap_import::Asked::Scale);
        answer_all(&mut first, &empty, seed);
        if first.questions.iter().any(|q| q.answer.is_none()) {
            continue;
        }
        let mut doc = empty.clone();
        first.apply(&mut doc);
        doc.settle_names();
        seen += 1;
        // The same again, with the same answers.
        let mut again = read(text.as_bytes(), Some("s.tsv"), &doc).unwrap();
        answer_all(&mut again, &doc, seed);
        if quiet && again.changes.iter().any(|c| c.on) {
            let what: Vec<String> =
                again.changes.iter().filter(|c| c.on).map(|c| format!("{} -> {}", c.label, c.to)).collect();
            again_changes.push(format!("seed {seed}: {what:?}\n{text}"));
        }
        // Somebody works on it, and then a changed table comes.
        let ids: Vec<_> = doc.services.ids().cloned().collect();
        let other = Service::new("Typed by hand");
        let other_id = other.id.clone();
        doc.services.insert(other);
        for id in &ids {
            doc.services.update(id.as_str(), |s| match dice.roll(6) {
                0 => s.notes = Some("By hand".into()),
                1 => s.start_order = Some(StartOrder::Later),
                2 => s.runs_on = vec![Target::service(other_id.clone())],
                3 => s.needs.push(nexmap_model::Need::new([Target::service(other_id.clone())])),
                4 => s.status = Some(Lifecycle::Maintenance),
                _ => s.priority = Some("gold".into()),
            });
        }
        let changed =
            text.replace("DNS, Mail", "DNS").replace("Mail, DNS", "Files").replace("srv 02", "srv-05");
        for table in [&text, &changed] {
            let mut next = read(table.as_bytes(), Some("s.tsv"), &doc).unwrap();
            answer_all(&mut next, &doc, seed);
            assert!(next.changes.iter().all(|c| !c.on || c.group != Group::Conflict));
            let mut after = doc.clone();
            next.apply(&mut after);
            for before in doc.services.iter() {
                let now = after.services.get(before.id.as_str()).unwrap();
                let gone: Vec<String> = said(before).difference(&said(now)).cloned().collect();
                if !gone.is_empty() {
                    lost.push(format!("seed {seed}: {} lost {gone:?}\n{table}", before.name));
                }
            }
            assert!(doc.devices.iter().all(|d| after.devices.get(d.id.as_str()) == Some(d)));
        }
    }
    println!("{seen} tables; again {}; lost {}", again_changes.len(), lost.len());
    println!("{}", again_changes.iter().take(6).cloned().collect::<Vec<_>>().join("\n---\n"));
    println!("{}", lost.iter().take(6).cloned().collect::<Vec<_>>().join("\n---\n"));
    assert!(again_changes.is_empty() && lost.is_empty());
}

/// Each of them names every row, which has taken half a minute with the optimiser on.
#[test]
fn merged_cells_without_number_are_read_once() {
    for (rows, merges) in [(20_000usize, 100_000usize), (1_000, 200_000)] {
        let mut page = String::from("<worksheet><sheetData>");
        for r in 1..=rows {
            page += &format!("<row r=\"{r}\"><c r=\"A{r}\"><v>{r}</v></c><c r=\"B{r}\"><v>{r}</v></c></row>");
        }
        page += "</sheetData><mergeCells>";
        for _ in 0..merges {
            page += &format!("<mergeCell ref=\"A1:A{rows}\"/>");
        }
        page += "</mergeCells></worksheet>";
        let file = vsdx::zip(&[
            ("xl/workbook.xml", br#"<workbook><sheets><sheet name="a" r:id="r1"/></sheets></workbook>"#),
            (
                "xl/_rels/workbook.xml.rels",
                br#"<Relationships><Relationship Id="r1" Target="worksheets/a.xml"/></Relationships>"#,
            ),
            ("xl/worksheets/a.xml", page.as_bytes()),
        ]);
        let _ = read(&file, Some("a.xlsx"), &Document::new("x"));
    }
}

/// Two lines about one service, of which only the second says where it runs, are one: also the next time.
#[test]
fn a_service_with_two_lines_is_not_doubled_by_the_next_paste() {
    let mut doubled = Vec::new();
    for (name, text) in [
        (
            "place in the second",
            "Service;Runs on;Needs\nWiki;;DNS\nWiki;srv01;Mail\nDNS;srv01;\nMail;srv01;\n",
        ),
        (
            "place in the first",
            "Service;Runs on;Needs\nWiki;srv01;DNS\nWiki;;Mail\nDNS;srv01;\nMail;srv01;\n",
        ),
        ("open place first", "Service;Runs on;Needs\nWiki;?;DNS\nWiki;srv01;Mail\nDNS;srv01;\nMail;srv01;\n"),
        ("no place", "Service;Runs on;Needs\nWiki;;DNS\nWiki;;Mail\nDNS;srv01;\nMail;srv01;\n"),
        ("two places", "Service;Runs on;Needs\nDNS;srv01;\nDNS;srv02;\nMail;srv01;DNS on srv02\n"),
        ("three", "Service;Runs on;Needs\nDNS;srv01;\nDNS;srv02;\nDNS;;Mail\nMail;srv01;\n"),
        ("moves", "Service;Runs on;Needs\nDNS;srv01, srv02;\nDNS;srv02;\nMail;srv01;\n"),
    ] {
        let mut doc = Document::new("x");
        for turn in 1..4 {
            let preview = read(text.as_bytes(), Some("s.csv"), &doc).unwrap();
            let what: Vec<String> =
                preview.changes.iter().filter(|c| c.on).map(|c| format!("{} -> {}", c.label, c.to)).collect();
            println!(
                "{name}, {turn}: {what:?} {:?}",
                preview.questions.iter().map(|q| &q.name).collect::<Vec<_>>()
            );
            if turn > 1 && !what.is_empty() {
                doubled.push(format!("{name}, time {turn}: {what:?}"));
            }
            preview.apply(&mut doc);
        }
        println!(
            "   {:?}",
            doc.services.iter().map(|s| format!("{} {}", s.name, s.needs.len())).collect::<Vec<_>>()
        );
    }
    assert!(doubled.is_empty(), "{}", doubled.join("\n"));
}

/// Somebody said that it is active, so a list made of it can say so too. Where nobody did, the same
/// word in a table changes nothing, as it counts as in use already.
#[test]
fn active_is_kept_where_a_table_says_it() {
    let bring = |text: &str, doc: &mut Document| {
        let preview = read(text.as_bytes(), Some("s.tsv"), doc).unwrap();
        let on = preview.changes.iter().filter(|c| c.on).count();
        preview.apply(doc);
        on
    };
    let mut doc = Document::new("x");
    bring("Service\tRuns on\tStatus\nDNS\tsrv\tActive\nMail\tsrv\tRunning\nFiles\tsrv\t\n", &mut doc);
    let status = |doc: &Document, name: &str| {
        doc.services.iter().find(|s| s.name == name).and_then(|s| s.status.clone())
    };
    let active = Some(Lifecycle::Active);
    assert_eq!(["DNS", "Mail", "Files"].map(|n| status(&doc, n)), [active.clone(), active, None]);
    assert_eq!(bring("Service\tRuns on\tStatus\nFiles\tsrv\tActive\n", &mut doc), 0);

    bring("Name,Type,Status\na,Switch,active\nb,Switch,\n", &mut doc);
    let all: Vec<_> =
        ["a", "b"].map(|n| doc.devices.iter().find(|d| d.name == n).unwrap().status.clone()).into();
    assert_eq!(all, [Some(Lifecycle::Active), None]);
}
