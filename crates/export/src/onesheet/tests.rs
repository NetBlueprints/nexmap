#![allow(clippy::unwrap_used)]

use super::*;

#[test]
#[ignore = "draws the design in SHEET_OF to the folder in PAGES_TO"]
fn draw_the_sheet() {
    let (Ok(from), Ok(folder)) = (std::env::var("SHEET_OF"), std::env::var("PAGES_TO")) else { return };
    let document = nexmap_model::load(&std::fs::read(&from).unwrap()).unwrap().document;
    draw_to(&document, &folder, std::path::Path::new(&from).file_stem().unwrap().to_str().unwrap());
}

#[test]
#[ignore = "draws designs of every size to the folder in PAGES_TO"]
fn draw_every_size() {
    let Ok(folder) = std::env::var("PAGES_TO") else { return };
    let only = std::env::var("ONLY").unwrap_or_default();
    for (name, make) in nexmap_running::sizes::ALL {
        if name.contains(&only) {
            let mut document = make();
            // With a note of so many letters for a bad day.
            let letters = std::env::var("NOTE").ok().and_then(|n| n.parse().ok());
            if let (Some(letters), Some((id, _))) = (letters, super::help(&document)) {
                document.devices.update(id.as_str(), |d| d.notes = Some(long_note(letters)));
            }
            draw_to(&document, &folder, name);
        }
    }
}

fn draw_to(document: &Document, folder: &str, name: &str) {
    let page = crate::viewer::html(document, &crate::diagram::DiagramOptions::default());
    std::fs::write(format!("{folder}/{name}.html"), page.bytes).unwrap();
    std::fs::write(format!("{folder}/{name}.nexmap"), nexmap_model::to_json(document).unwrap()).unwrap();
    for (paper, word) in [(Paper::A3, "a3"), (Paper::A4, "a4")] {
        let began = std::time::Instant::now();
        let options = SheetOptions { paper, date: "2026-12-27".into(), ..Default::default() };
        std::fs::write(format!("{folder}/{name}-{word}.pdf"), pdf(document, &options).bytes).unwrap();
        let made = made(document, &options);
        println!(
            "{name} {word}: {} pages, {:?}, {:?}",
            made.sheet.pages.len(),
            made.sheet.pages.iter().map(|p| p.scale).collect::<Vec<_>>(),
            began.elapsed()
        );
        for (ground, mode) in [(WHITE, "light"), ([14, 14, 14], "dark")] {
            if word == "a4" && mode == "dark" {
                continue;
            }
            let pages = made.pages(document, ground, None, 40);
            for (n, page) in pages.iter().enumerate() {
                let (bytes, _) = raster::png(page, 2.).unwrap();
                std::fs::write(format!("{folder}/{name}-{word}-{mode}-{}.png", n + 1), bytes).unwrap();
            }
        }
    }
}

/// A machine inside another one is on the first page as well as what runs in it, and what a power cut
/// does is said to the end.
#[test]
fn a_small_page_leaves_no_machine_out_and_cuts_no_sentence() {
    let mut document = Document::new("Food");
    let mut list =
        String::from("Internet > Firewall > Core switch\nFirewall: firewall\nCore switch: switch\n");
    for host in 1..=3 {
        list += &format!("  ESX-0{host}: server\n");
        list += &format!("    DC0{host}: service\n      DNS {host}\n      DHCP {host}\n");
        (1..=14).for_each(|n| list += &format!("    Program {host}-{n}: service\n"));
    }
    list += "UPS A\n  Firewall\n  Core switch\n  ESX-01\n  ESX-02\nUPS B\n  ESX-03";
    nexmap_running::typed::enter(&mut document, &list);
    let made = laid(&document, Paper::A4);
    assert!(made.sheet.pages.len() > 1, "a design for several pages");
    let first = texts_of(&made.sheet.pages[0]);
    for name in ["DC01", "DC02", "DC03"] {
        assert!(first.iter().any(|t| t == name), "{name} is not in {first:?}");
    }
    let all: String = made.sheet.pages.iter().flat_map(texts_of).map(|t| t + " ").collect();
    assert!(all.contains("written down."), "{all}");
    for page in &made.sheet.pages[1..] {
        assert!(page.scale <= 1.55, "{}", page.scale);
        assert!(!texts_of(page).iter().any(|t| t.ends_with('\u{2026}')), "{:?}", texts_of(page));
    }
}

const PAPERS: [Paper; 2] = [Paper::A3, Paper::A4];

fn laid(document: &Document, paper: Paper) -> Made {
    let options = SheetOptions { paper, date: "2026-12-27".into(), ..Default::default() };
    super::made(document, &options)
}

fn room_of(shape: &Shape) -> Option<Rect> {
    let Shape::Text { at, size, font, anchor, text, tracking, .. } = shape else { return None };
    let wide = crate::fonts::width(*font, text, *size) + tracking * text.chars().count() as f64;
    let x = match anchor {
        Anchor::Start => at.x,
        Anchor::Middle => at.x - wide / 2.,
        Anchor::End => at.x - wide,
    };
    // As high as a small letter, which is what would touch another.
    Some(Rect { x, y: at.y - size * 0.52, width: wide, height: size * 0.52 })
}

fn meet(a: &Rect, b: &Rect, by: f64) -> bool {
    a.x + a.width > b.x + by
        && b.x + b.width > a.x + by
        && a.y + a.height > b.y + by
        && b.y + b.height > a.y + by
}

/// Words that lie on others or leave the page.
fn misplaced(name: &str, made: &Made, faults: &mut Vec<String>) {
    let paper = made.options.paper;
    for (n, page) in made.sheet.pages.iter().enumerate() {
        let (w, h) = (made.sheet.size.0 / page.scale, made.sheet.size.1 / page.scale);
        let mut all: Vec<(Rect, &str)> = page
            .marks
            .iter()
            .filter_map(|m| match &m.shape {
                Shape::Text { text, .. } => Some((room_of(&m.shape)?, text.as_str())),
                _ => None,
            })
            .collect();
        for (room, text) in &all {
            let whole = room.x >= 0. && room.x + room.width <= w && room.y >= 0. && room.y + room.height <= h;
            if !whole {
                faults.push(format!("{name} {paper:?} page {}: “{text}” leaves the page", n + 1));
            }
        }
        all.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
        for (i, (a, first)) in all.iter().enumerate() {
            for (b, second) in all[i + 1..].iter().take_while(|(b, _)| b.y < a.y + a.height) {
                if meet(a, b, 0.8) {
                    faults.push(format!("{name} {paper:?} page {}: “{first}” and “{second}”", n + 1));
                }
            }
        }
    }
}

#[test]
fn no_words_lie_on_others_and_none_leave_the_page_in_any_size() {
    let mut faults = Vec::new();
    for (name, make) in nexmap_running::sizes::ALL {
        for paper in PAPERS {
            let made = laid(&make(), paper);
            misplaced(name, &made, &mut faults);
        }
    }
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults[..faults.len().min(60)].join("\n"));
}

/// With names, roles and places as long as people write them, on each paper.
#[test]
fn long_names_and_places_do_not_lie_on_each_other() {
    let mut faults = Vec::new();
    for (name, make) in nexmap_running::sizes::ALL {
        let mut document = make();
        // The largest take their time, and are laid out alike.
        if document.devices.len() > 400 {
            continue;
        }
        let ids: Vec<Id> = document.devices.ids().cloned().collect();
        for (n, id) in ids.iter().enumerate() {
            document.devices.update(id.as_str(), |d| {
                d.name = format!("{} of the south wing", d.name);
                d.location = Some(format!("Long corridor beside the kitchen {}", n % 4));
                d.location_id = None;
            });
        }
        for paper in [Paper::A3, Paper::A4, Paper::Letter] {
            misplaced(name, &laid(&document, paper), &mut faults);
        }
    }
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults[..faults.len().min(60)].join("\n"));
}

/// How many it is not known of stands with the number, and not only in the words below it.
#[test]
fn what_is_not_known_stays_beside_the_number() {
    let (mut faults, mut seen) = (Vec::new(), 0);
    for (name, make) in nexmap_running::sizes::ALL {
        let mut document = make();
        if document.devices.len() > 400 {
            continue;
        }
        document.services.insert(nexmap_model::Service::new("Lost"));
        for paper in [Paper::A3, Paper::A4, Paper::Letter] {
            let made = laid(&document, paper);
            let words: Vec<String> = made.sheet.pages.iter().flat_map(texts_of).collect();
            // The first is there on every page, however narrow.
            let Some(own) = made.tolls.all.first().map(|t| t.count_words()) else { continue };
            seen += usize::from(own.ends_with(" not known"));
            if !words.contains(&own) {
                faults.push(format!("{name} {paper:?}: {own}"));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(seen > 10, "{seen}");
}

#[test]
#[ignore = "what lies on each other in the designs in the folder DESIGNS"]
fn what_is_misplaced_in_a_folder() {
    let Ok(folder) = std::env::var("DESIGNS") else { return };
    let mut faults = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok(loaded) = nexmap_model::load(&bytes) else { continue };
        for paper in PAPERS {
            let name = path.file_name().unwrap().to_string_lossy();
            misplaced(&name, &laid(&loaded.document, paper), &mut faults);
        }
    }
    println!("{} faults:\n{}", faults.len(), faults.join("\n"));
}

#[test]
fn no_cable_crosses_a_card_or_a_word() {
    let mut faults = Vec::new();
    for (name, make) in nexmap_running::sizes::ALL {
        for paper in PAPERS {
            let made = laid(&make(), paper);
            for (n, page) in made.sheet.pages.iter().enumerate() {
                // What stands upright, is thin, and is no bar beside services.
                let cables: Vec<Rect> = page
                    .marks
                    .iter()
                    .filter_map(|m| match &m.shape {
                        Shape::Rect {
                            rect,
                            fill: Some(Tone::Net(_) | Tone::Cable),
                            radius,
                            edge: None,
                            ..
                        } if *radius == 0. && rect.height > 20. && rect.width != 3. => Some(*rect),
                        _ => None,
                    })
                    .collect();
                for mark in &page.marks {
                    let (room, what) = match &mark.shape {
                        Shape::Rect { rect, edge: Some(_), dashed: false, .. } if rect.width > 60. => {
                            (*rect, "a card")
                        }
                        Shape::Text { text, .. } => (room_of(&mark.shape).unwrap(), text.as_str()),
                        _ => continue,
                    };
                    if let Some(cable) = cables.iter().find(|c| meet(c, &room, 1.5)) {
                        faults.push(format!(
                            "{name} {paper:?} page {}: {what} at {:.0} {:.0}, cable at {:.0}",
                            n + 1,
                            room.x,
                            room.y,
                            cable.x
                        ));
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults[..faults.len().min(40)].join("\n"));
}

#[test]
fn everything_is_somewhere_and_the_least_type_is_six_points() {
    for (name, make) in nexmap_running::sizes::ALL {
        let document = make();
        for paper in PAPERS {
            let made = laid(&document, paper);
            let mut there = std::collections::HashSet::new();
            for page in &made.sheet.pages {
                for spot in &page.spots {
                    match spot.what {
                        What::Thing(t) => drop(there.insert(t)),
                        What::Group(g) => there.extend(made.sheet.groups[g].iter().copied()),
                        What::Help(_) => {}
                        What::Page(p) => assert!(p < made.sheet.pages.len(), "{name}: page {p}"),
                    }
                }
                for mark in &page.marks {
                    if let Shape::Text { size, text, .. } = &mark.shape {
                        assert!(size * page.scale * POINTS >= 5.99, "{name}: {text} is {size}");
                    }
                }
            }
            let design = &made.facts.design;
            let missing: Vec<&str> = made
                .facts
                .gear
                .iter()
                .filter_map(|g| g.thing)
                .chain(
                    (0..design.things.len())
                        .filter(|t| design.things[*t].is == nexmap_running::plan::Is::Service),
                )
                .filter(|t| {
                    !there.contains(t) && !matches!(design.things[*t].is, nexmap_running::plan::Is::Strip(_))
                })
                .map(|t| &*design.things[t].name)
                .collect();
            assert!(
                missing.is_empty(),
                "{name} {paper:?}: {} are nowhere: {:?}",
                missing.len(),
                &missing[..missing.len().min(8)]
            );
        }
    }
}

#[test]
fn no_page_but_the_last_is_a_third_empty() {
    let mut bare = Vec::new();
    for (name, make) in nexmap_running::sizes::ALL {
        for paper in PAPERS {
            let made = laid(&make(), paper);
            let count = made.sheet.pages.len();
            for (n, page) in made.sheet.pages.iter().enumerate().take(count.max(2) - 1) {
                let part = page.used / made.sheet.size.1;
                if part < 0.66 {
                    bare.push(format!("{name} {paper:?} page {} of {count}: {part:.2}", n + 1));
                }
            }
        }
    }
    assert!(bare.is_empty(), "{} pages:\n{}", bare.len(), bare.join("\n"));
}

/// On a narrow card, as that of an access point, the words are longer than one line.
#[test]
fn power_over_the_cable_is_said_in_full() {
    let (mut said, mut cut) = (0, Vec::new());
    for (name, make) in nexmap_running::sizes::ALL {
        let mut document = make();
        for id in document.links.ids().cloned().collect::<Vec<_>>() {
            document.links.update(id.as_str(), |l| l.poe = Some(true));
        }
        for paper in PAPERS {
            for mark in laid(&document, paper).sheet.pages.iter().flat_map(|p| &p.marks) {
                if let Shape::Text { text, .. } = &mark.shape
                    && text.starts_with("power over")
                {
                    said += 1;
                    cut.extend(text.ends_with('\u{2026}').then(|| format!("{name} {paper:?}: {text}")));
                }
            }
        }
    }
    assert!(said > 0 && cut.is_empty(), "{cut:#?}");
}

#[test]
fn names_take_a_second_line_before_they_are_cut() {
    let mut cut = Vec::new();
    for (name, make) in nexmap_running::sizes::ALL {
        for paper in PAPERS {
            let made = laid(&make(), paper);
            for (n, page) in made.sheet.pages.iter().enumerate() {
                for mark in page.marks.iter().filter(|m| m.part == Part::Name && m.owner.is_some()) {
                    if let Shape::Text { text, .. } = &mark.shape
                        && text.ends_with('\u{2026}')
                    {
                        cut.push(format!("{name} {paper:?} page {}: {text}", n + 1));
                    }
                }
            }
        }
    }
    assert!(cut.is_empty(), "{} names:\n{}", cut.len(), cut[..cut.len().min(40)].join("\n"));
}

#[test]
fn the_same_design_gives_the_same_sheet() {
    for (name, make) in nexmap_running::sizes::ALL {
        let document = make();
        let [a, b] = [0, 1].map(|_| laid(&document, Paper::A3).sheet);
        assert!(format!("{:?}", a.pages) == format!("{:?}", b.pages), "{name}");
    }
}

#[test]
fn a_small_design_is_not_told_what_it_does_not_have() {
    let made = laid(&nexmap_running::sizes::three_devices(), Paper::A3);
    assert_eq!(made.sheet.pages.len(), 1);
    assert!(made.sheet.pages[0].scale >= 2., "large type");
    let said: Vec<String> = made.sheet.pages[0]
        .marks
        .iter()
        .filter_map(
            |m| if let Shape::Text { text, .. } = &m.shape { Some(text.to_lowercase()) } else { None },
        )
        .collect();
    for word in ["vlan", "power", "services", "one colour", "runs on", "ups"] {
        assert!(!said.iter().any(|t| t.contains(word)), "{word} in {said:?}");
    }
}

/// The router of a home stood there twice: once by itself, and once with all that hangs on it.
#[test]
fn each_thing_stands_once_among_what_stops() {
    for (name, make) in nexmap_running::sizes::ALL {
        let made = laid(&make(), Paper::A3);
        let single = made.tolls.all.iter().map(|t| made.facts.design.things[t.thing].name.to_string());
        let all: Vec<String> = single.take(8).chain(made.tolls.wide.iter().map(|w| w.name.clone())).collect();
        let names: std::collections::HashSet<&String> = all.iter().collect();
        assert_eq!(names.len(), all.len(), "{name}: {all:?}");
    }
    let home = laid(&nexmap_running::sizes::home(), Paper::A3);
    let words: Vec<&str> = home.tolls.all.iter().map(|t| t.words.as_str()).collect();
    assert_eq!(words, ["Family files, Films, Photos", "Everything else here.", "Television and Console"]);
}

#[test]
fn only_what_others_wait_for_is_named_to_start_with() {
    let made = laid(&nexmap_running::sizes::lab(), Paper::A3);
    let design = &made.facts.design;
    let answer = |name: &str| {
        let key = design.things.iter().find(|t| *t.name == *name).unwrap().key.clone();
        Stops::new(&made.facts, &[key]).unwrap().words(&made.facts).1
    };
    let ups = answer("ups");
    assert!(
        ups.ends_with("Afterwards start with ups, then ridge, then cellar, then Home hub, then CT 200."),
        "{ups}"
    );
    assert!(!answer("cellar").contains("more"), "{}", answer("cellar"));
}

#[test]
fn a_home_is_asked_for_on_the_paper_that_people_have() {
    use nexmap_running::sizes;
    assert_eq!(
        [sizes::three_devices(), sizes::home(), sizes::lab()].map(|d| best_paper(&d)),
        [Paper::A4, Paper::A4, Paper::A3]
    );
}

#[test]
fn an_empty_design_and_one_of_nothing_but_services_do_no_harm() {
    for paper in PAPERS {
        assert_eq!(laid(&Document::new("Empty"), paper).sheet.pages.len(), 1);
    }
    let mut document = Document::new("Only services");
    for name in ["Films", "Photos"] {
        document.services.insert(nexmap_model::Service::new(name));
    }
    let pdf = pdf(&document, &SheetOptions::default());
    assert!(pdf.bytes.starts_with(b"%PDF") && pdf.file_name == "Only services sheet.pdf");
}

/// Where each card is, by the name of what it is about.
fn cards(made: &Made) -> std::collections::HashMap<String, (f64, f64)> {
    let mut out = std::collections::HashMap::new();
    let page = &made.sheet.pages[0];
    for spot in page.spots.iter().filter(|s| !s.asks) {
        if let What::Thing(t) = spot.what {
            let name = made.facts.design.things[t].name.to_string();
            out.entry(name).or_insert((spot.at.x * page.scale, spot.at.y * page.scale));
        }
    }
    out
}

#[test]
fn one_more_device_does_not_make_the_page_jump() {
    let mut jumps = Vec::new();
    for (name, make) in nexmap_running::sizes::ALL.into_iter().take(8) {
        let mut document = make();
        let before = laid(&document, Paper::A3);
        let to = before.facts.bands.last().map(|b| before.facts.gear[*b].id.clone()).unwrap();
        let layer = document.layers.ids().next().cloned().unwrap();
        let own = nexmap_model::Device {
            name: "One more".into(),
            ..nexmap_model::Device::new(nexmap_model::DeviceType::EndUser, 0., 0., layer.clone())
        };
        let id = own.id.clone();
        document.devices.insert(own);
        document.links.insert(nexmap_model::Link::new(to, id, layer));
        let after = laid(&document, Paper::A3);
        let (a, b) = (cards(&before), cards(&after));
        let moved: Vec<f64> =
            a.iter().filter_map(|(n, p)| Some((b.get(n)?.0 - p.0).hypot(b.get(n)?.1 - p.1))).collect();
        let far = moved.iter().filter(|d| **d > 180.).count();
        let pages = after.sheet.pages.len().abs_diff(before.sheet.pages.len());
        if far * 4 > moved.len() || pages > 1 {
            jumps.push(format!("{name}: {far} of {} moved far, {pages} more pages", moved.len()));
        }
    }
    assert!(jumps.is_empty(), "{jumps:?}");
}

#[test]
fn a_hall_of_eight_hundred_is_laid_out_at_once() {
    let document = nexmap_running::sizes::data_hall();
    assert!(document.devices.len() >= 800 && document.services.len() == 600);
    let design = std::sync::Arc::new(nexmap_running::plan::Design::new(&document));
    let tolls = Tolls::default();
    let began = std::time::Instant::now();
    let facts = Facts::of(&document, design);
    let read = began.elapsed();
    let sheet = Sheet::new(&facts, &SheetOptions::default(), &tolls);
    let took = began.elapsed();
    println!("read {read:?}, all {took:?}, {} pages", sheet.pages.len());
    let weighing = std::time::Instant::now();
    let count = stops::weigh(&facts).all.len();
    println!("weighed {count} in {:?}", weighing.elapsed());
    // A tenth of a second as it is shipped. Without optimising it is some twenty times slower.
    let most = if cfg!(debug_assertions) { 4000 } else { 100 };
    assert!(took.as_millis() < most, "{took:?}");
}

fn joined(kinds: &[(nexmap_model::DeviceType, &str)], links: &[(&str, &str)]) -> Document {
    let mut d = Document::new("Joined");
    let layer = d.layers.at(0).unwrap().id.clone();
    for (kind, name) in kinds {
        let own = nexmap_model::Device {
            name: (*name).into(),
            id: (*name).into(),
            ..nexmap_model::Device::new(kind.clone(), 0., 0., layer.clone())
        };
        d.devices.insert(own);
    }
    for (a, b) in links {
        d.links.insert(nexmap_model::Link::new((*a).into(), (*b).into(), layer.clone()));
    }
    d
}

/// Two buildings without a line to the internet: a firewall on the core, and floors of which
/// one has more plugged into it than the core.
fn two_buildings(with_wall: bool) -> Document {
    use nexmap_model::DeviceType::{EndUser, Firewall, Switch};
    let mut names: Vec<(nexmap_model::DeviceType, String)> =
        ["core", "floor-1", "floor-2", "hall"].map(|n| (Switch, n.to_owned())).to_vec();
    let mut links: Vec<(String, String)> =
        ["floor-1", "floor-2", "hall"].map(|n| ("core".to_owned(), n.to_owned())).to_vec();
    if with_wall {
        names.push((Firewall, "wall".into()));
        links.push(("core".into(), "wall".into()));
    }
    for (on, count) in [("core", 3), ("floor-1", 4), ("floor-2", 9), ("hall", 5)] {
        for n in 0..count {
            names.push((EndUser, format!("{on}-pc-{n}")));
            links.push((on.into(), format!("{on}-pc-{n}")));
        }
    }
    let names: Vec<_> = names.iter().map(|(k, n)| (k.clone(), n.as_str())).collect();
    let links: Vec<_> = links.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    joined(&names, &links)
}

/// Whoever asks how much hangs on a device gets the same number everywhere.
#[test]
fn one_number_for_one_device() {
    use nexmap_plan::blast::{StressTest, Target};
    let shop = {
        use nexmap_model::DeviceType::{AccessPoint, Camera, EndUser, Generic, Mobile, PointOfSale, Printer};
        joined(
            &[
                (Generic, "box"),
                (PointOfSale, "till"),
                (EndUser, "office"),
                (EndUser, "back"),
                (Printer, "printer"),
                (Camera, "camera"),
                (AccessPoint, "wifi"),
                (Mobile, "phone"),
            ],
            &[
                ("box", "till"),
                ("box", "office"),
                ("box", "back"),
                ("box", "printer"),
                ("box", "camera"),
                ("box", "wifi"),
                ("wifi", "phone"),
            ],
        )
    };
    let mut designs: Vec<(String, Document)> =
        nexmap_running::sizes::ALL.iter().map(|(n, make)| ((*n).to_owned(), make())).collect();
    designs.push(("with a firewall".into(), two_buildings(true)));
    designs.push(("without".into(), two_buildings(false)));
    designs.push(("shop".into(), shop.clone()));
    for (name, document) in designs {
        let made = laid(&document, Paper::A3);
        let test = StressTest::new(&document);
        let points: std::collections::HashMap<_, _> = nexmap_engine::health::single_points(&document)
            .into_iter()
            .map(|p| (p.device, p.isolates))
            .collect();
        for toll in &made.tolls.all {
            let id = made.facts.design.things[toll.thing].key.device().unwrap();
            let lost = test.fail([id], &Target::default()).isolated.len();
            // The foot, and what one is told who presses it.
            let asked = Stops::new(&made.facts, &[made.facts.design.things[toll.thing].key.clone()]).unwrap();
            let (now, later, _) = asked.ask.count(&made.facts.design);
            assert_eq!(
                (toll.how.services, toll.how.lost),
                (now + later, asked.ask.carries(&made.facts.design).lost),
                "{name}: the foot"
            );
            let dark = asked.ask.dark(&made.facts.design);
            assert_eq!(toll.how.dark, dark, "{name}: the foot and the Plan");
            let said = toll.count_words();
            assert_eq!(said.contains("stop"), now + later + dark > 0 || toll.how.lost == 0, "{name}: {said}");
            assert_eq!(
                ["cut off", "internet", "lose", "reach"].iter().any(|w| said.contains(w)),
                toll.how.lost > 0,
                "{name}: {said}"
            );
            // What takes no other gear with it is a question of the cables alone.
            let dark = |g: &read::Gear| g.id != *id && g.thing.is_some_and(|t| asked.ask.end(t) <= 0.);
            if !made.facts.gear.iter().any(dark) {
                assert_eq!(toll.how.lost, lost, "{name}: the sheet and the stress test");
            }
            assert_eq!(points.get(id).copied().unwrap_or(0), lost, "{name}: Health and the stress test");
            // And the card that is called by it.
            for (part, count) in made.facts.parts.iter().zip(&made.tolls.parts) {
                if part.head.is_some_and(|h| made.facts.gear[h].id == *id) {
                    assert_eq!(
                        (toll.how.services, toll.how.lost),
                        *count,
                        "{name}: the card of {}",
                        part.name
                    );
                }
            }
        }
    }
    let made = laid(&shop, Paper::A4);
    // The phone and its access point still have each other.
    let most = &made.tolls.all[0];
    assert_eq!((most.how.lost, most.words.as_str()), (7, "Everything else here."));
}

#[test]
fn without_a_line_outside_it_begins_at_the_firewall_or_the_core() {
    let first = |d: &Document| {
        let made = laid(d, Paper::A3);
        made.facts.bands.iter().take(2).map(|b| made.facts.gear[*b].name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(first(&two_buildings(true)), ["wall", "core"]);
    assert_eq!(first(&two_buildings(false))[0], "core");
}

#[test]
fn ports_that_only_the_links_name_are_on_the_sheet_and_the_phone() {
    use nexmap_model::DeviceType;
    let kinds = [
        (DeviceType::Firewall, "fw"),
        (DeviceType::Switch, "sw"),
        (DeviceType::Server, "s1"),
        (DeviceType::Server, "s2"),
    ];
    let mut document = joined(&kinds, &[("fw", "sw"), ("sw", "s1"), ("sw", "s2")]);
    let ids: Vec<_> = document.links.iter().map(|l| l.id.clone()).collect();
    // Two links say one port: it is that of the first, and the other keeps its row.
    for (id, (from, to)) in ids.iter().zip([("lan1", "49"), ("7", "eth0"), ("7", "eth0")]) {
        document.links.update(id.as_str(), |l| {
            (l.source_interface, l.target_interface) = (Some(from.into()), Some(to.into()));
        });
    }
    let made = laid(&document, Paper::A4);
    let switch = made.facts.gear.iter().find(|g| g.name == "sw").unwrap();
    assert_eq!(switch.ports.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["7", "49"]);
    let ends: Vec<_> = made.facts.wires.iter().map(|w| w.ends.map(|(_, port)| port)).collect();
    assert_eq!(ends, [[Some(0), Some(1)], [Some(0), Some(0)], [None, Some(0)]]);
    let page = crate::viewer::html(&document, &crate::diagram::DiagramOptions::default());
    let page = String::from_utf8(page.bytes).unwrap();
    for port in ["lan1", "49", "7"] {
        assert!(page.contains(&format!("<span class=\"port mono\">{port}</span>")), "{port}");
    }
}

#[test]
fn what_to_do_stands_once_in_its_own_place() {
    use nexmap_model::DeviceType;
    let kinds = [(DeviceType::Isp, "Internet"), (DeviceType::Router, "box"), (DeviceType::EndUser, "till")];
    for note in ["Restart the box and wait five minutes", "Marie, 0800 000 111"] {
        let mut document = joined(&kinds, &[("Internet", "box"), ("box", "till")]);
        document.devices.update("Internet", |d| d.notes = Some(note.into()));
        for paper in PAPERS {
            let made = laid(&document, paper);
            let words: Vec<String> = made.sheet.pages[0]
                .marks
                .iter()
                .filter_map(|m| {
                    if let Shape::Text { text, .. } = &m.shape { Some(text.to_string()) } else { None }
                })
                .collect();
            let first = note.split(' ').next().unwrap();
            assert_eq!(words.iter().filter(|w| w.contains(first)).count(), 1, "{words:?}");
            assert!(!words.iter().any(|w| w.starts_with("What to do")), "{words:?}");
        }
    }
}

#[test]
fn what_is_written_from_the_export_window_stands_on_the_sheet() {
    use nexmap_model::DeviceType;
    let kinds = [(DeviceType::Isp, "Internet"), (DeviceType::Router, "box"), (DeviceType::EndUser, "till")];
    let mut document = joined(&kinds, &[("Internet", "box"), ("box", "till")]);
    document.devices.update("Internet", |d| d.notes = Some("Contract 4711".into()));
    let (id, written) = super::help(&document).expect("the way in");
    assert!(!written);
    super::write_help(&mut document, &id, "  ");
    assert_eq!(super::help(&document), Some((id.clone(), false)), "nothing is not an answer");
    // Words that would not be known for what they are among other notes.
    super::write_help(&mut document, &id, "Marie knows");
    assert_eq!(super::help(&document), Some((id.clone(), true)));
    let notes = document.devices.get(id.as_str()).unwrap().notes.clone().unwrap();
    assert_eq!(notes, "If something goes wrong: Marie knows\nContract 4711");
    let words = written_on(&laid(&document, Paper::A4));
    assert!(words.contains(&"Marie knows".to_owned()), "once, and without the heading twice: {words:?}");
    // The count at the top is the one that stands everywhere else.
    assert!(words.contains(&"3".to_owned()) && words.contains(&"devices".to_owned()), "{words:?}");
}

/// The export window says that it is on it, so it is, on the first page and whatever the size.
#[test]
fn what_the_export_window_promises_is_on_the_pages_of_every_size() {
    let (mut one, mut many, mut faults) = (0, 0, Vec::new());
    for (name, make) in nexmap_running::sizes::ALL {
        let mut document = make();
        let Some((id, _)) = super::help(&document) else { continue };
        super::write_help(&mut document, &id, "Restart the blue box, then call Marie");
        assert_eq!(super::help(&document), Some((id, true)), "{name}");
        for paper in [Paper::A3, Paper::A4, Paper::Letter] {
            for addresses in [true, false] {
                let options =
                    SheetOptions { paper, addresses, author: "Robin".into(), ..SheetOptions::default() };
                let made = super::made(&document, &options);
                let pages: Vec<Vec<String>> = made.sheet.pages.iter().map(texts_of).collect();
                let count = pages.len();
                (one, many) = (one + usize::from(count == 1), many + usize::from(count > 1));
                let mut need = |good: bool, what: &str| {
                    if !good {
                        faults
                            .push(format!("{name} {paper:?}, addresses {addresses}, {count} pages: {what}"));
                    }
                };
                let first = pages[0].join(" ");
                need(first.contains("IF SOMETHING GOES WRONG"), "the heading");
                need(first.contains("Restart the blue box, then call Marie"), "what to do");
                let all: String = pages.concat().join(" ");
                need(all.matches("Restart the blue box").count() == 1, "it stands there once");
                need(pages.iter().all(|p| p.iter().any(|t| t.contains("Robin"))), "who made it");
                let last = format!("Page {count} of {count}");
                need(count == 1 || pages[count - 1].contains(&last), "the number of pages");
                let listed = document.devices.iter().filter_map(|d| d.management_ip.as_deref());
                let listed = listed.filter(|a| parse_host(a).is_some()).count();
                need(
                    !addresses || listed == 0 || all.to_uppercase().contains("FIND AN ADDRESS"),
                    "the addresses",
                );
            }
        }
    }
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults.join("\n"));
    assert!(one > 5 && many > 5, "{one} of one page and {many} of more");
}

#[test]
fn a_note_that_stands_nowhere_else_is_not_taken_from_its_device() {
    use nexmap_model::DeviceType;
    let kinds = [(DeviceType::Isp, "Internet"), (DeviceType::Router, "box"), (DeviceType::Switch, "sw")];
    let mut document = joined(&kinds, &[("Internet", "box"), ("box", "sw")]);
    document.devices.update("box", |d| d.notes = Some("If it hangs, restart it".into()));
    document.devices.update("sw", |d| d.notes = Some("When in doubt, ask Marie".into()));
    let words = written_on(&laid(&document, Paper::A4)).join(" ");
    assert!(words.contains("If it hangs") && words.contains("When in doubt"), "{words}");
}

fn texts_of(page: &PageOf) -> Vec<String> {
    let texts = page.marks.iter().filter_map(|m| match &m.shape {
        Shape::Text { text, .. } => Some(text.to_string()),
        _ => None,
    });
    texts.collect()
}

/// Every text on the first page.
fn written_on(made: &Made) -> Vec<String> {
    texts_of(&made.sheet.pages[0])
}

#[test]
fn a_site_is_counted_once_however_many_rooms_it_has() {
    use nexmap_model::DeviceType::Switch;
    let mut document = joined(&[(Switch, "a"), (Switch, "b"), (Switch, "c")], &[("a", "b"), ("b", "c")]);
    for (id, place) in [("a", "Head Office, First"), ("b", "Head Office, Second"), ("c", "Barn")] {
        document.devices.update(id, |d| d.location = Some(place.into()));
    }
    let made = laid(&document, Paper::A4);
    let sites: std::collections::HashSet<_> = made.facts.sites.iter().filter(|s| !s.is_empty()).collect();
    assert_eq!(sites.len(), 2);
}

#[test]
fn a_server_on_the_line_itself_is_joined_to_something() {
    use nexmap_model::DeviceType::{Isp, Server};
    let document = joined(&[(Isp, "Internet"), (Server, "one"), (Server, "two")], &[("Internet", "one")]);
    let made = laid(&document, Paper::A4);
    let names = |all: &[usize]| all.iter().map(|g| made.facts.gear[*g].name.clone()).collect::<Vec<_>>();
    assert_eq!(
        (names(&made.facts.bands), names(&made.facts.loose)),
        (vec!["one".into()], vec!["two".into()])
    );
}

/// The sheet said of both that no cable of theirs is written down, and beside it where it goes.
#[test]
fn two_that_have_only_each_other_are_joined() {
    use nexmap_model::DeviceType::{IpPhone, Server, Switch};
    let kinds = [(IpPhone, "phone"), (Switch, "switch"), (Server, "alone")];
    let made = laid(&joined(&kinds, &[("phone", "switch")]), Paper::A4);
    let names = |all: &[usize]| all.iter().map(|g| made.facts.gear[*g].name.clone()).collect::<Vec<_>>();
    assert_eq!(
        (names(&made.facts.bands), names(&made.facts.loose)),
        (vec!["switch".into()], vec!["alone".into()])
    );
}

/// The panel of the plan shows it by and by. On paper and on the page to send it is whole.
#[test]
fn the_order_to_bring_things_back_is_whole_where_it_is_given_away() {
    let document = nexmap_running::sizes::lab();
    let design = nexmap_running::plan::Design::new(&document);
    let ask = nexmap_running::plan::Ask::new(&design, &[nexmap_running::plan::Key::Mains]).unwrap();
    let names: Vec<String> = ask.back(&design).iter().map(|i| design.things[*i].name.to_string()).collect();
    assert!(names.len() > 12, "{names:?}");
    let words = String::from_utf8(crate::document::markdown(&document, "2026-12-27").bytes).unwrap();
    let own = &words[words.find("After a power cut").expect("the heading")..];
    let mut from = 0;
    for (n, name) in names.iter().enumerate() {
        let row = format!("| {} | {name} |", n + 1);
        let at = own[from..].find(&row).unwrap_or_else(|| panic!("{row} in its place"));
        from += at;
    }
    let page = super::column(&document).html;
    let answers = &page[page.find("id=\"answers\"").unwrap()..];
    let orders: Vec<Vec<&str>> = answers
        .split("data-back=\"")
        .skip(1)
        .map(|a| a[..a.find('"').unwrap()].split(' ').collect())
        .collect();
    let longest = orders.iter().map(Vec::len).max();
    assert!(longest > Some(12), "{longest:?}");
    for id in orders.iter().flatten().filter(|id| !id.is_empty()) {
        let name = format!(
            "<i data-n=\"{id}\">{}</i>",
            super::phone::e(&design.things[id.parse::<usize>().unwrap()].name)
        );
        assert!(answers.contains(&name), "{name}");
    }
}

/// The install packet and the sheet know the same of a battery in a rack: nothing until
/// somebody says which feed it carries, and then everything that is on that feed.
#[test]
fn what_is_on_a_battery_is_the_same_on_the_sheet_as_in_the_racks() {
    use nexmap_model::{DeviceType, PowerFeed, Rack};
    use nexmap_rack::schedules::{Scope, power_source_rows};
    let kinds = [(DeviceType::Router, "box"), (DeviceType::Switch, "sw"), (DeviceType::Ups, "battery")];
    let mut document = joined(&kinds, &[("box", "sw")]);
    let rack = Rack::new("R1", 24);
    let rack_id = rack.id.clone();
    document.racks.insert(rack);
    for (n, (_, name)) in kinds.iter().enumerate() {
        document.devices.update(name, |d| {
            (d.rack_id, d.ru, d.watts) = (Some(rack_id.clone()), Some(1 + 3 * n as i32), Some(100.));
        });
    }
    document.devices.update("battery", |d| (d.watts, d.rated_watts) = (None, Some(1000.)));
    let nothing = "nothing is written down as being on it";
    let read = |document: &Document| {
        let rows = power_source_rows(document, Scope::All);
        (
            rows.iter().map(|r| r.load.clone()).collect::<Vec<_>>(),
            written_on(&laid(document, Paper::A3)).join(" "),
        )
    };
    let (rows, words) = read(&document);
    assert!(rows == [""] && words.contains(nothing), "{rows:?} {words}");
    document.devices.update("battery", |d| d.power_feed = Some(PowerFeed::A));
    let (rows, words) = read(&document);
    assert!(rows.len() == 1 && rows[0].starts_with("0.20 kW"), "{rows:?}");
    assert!(!words.contains(nothing) && words.contains("box, sw"), "{words}");
    assert!(words.contains("are on a UPS 2"), "{words}");
}

/// With one strip nothing has another feed, and the foot says what goes with it. What no outlet is
/// left for is said there and on its own card.
#[test]
fn a_design_with_one_strip_says_what_hangs_on_it() {
    use nexmap_model::{DeviceType::Server, Rack};
    let kinds = [(Server, "one"), (Server, "two"), (Server, "three")];
    let mut document = joined(&kinds, &[("one", "two"), ("two", "three")]);
    let rack = Rack::new("R1", 24);
    let rack_id = rack.id.clone();
    document.racks.insert(rack);
    for (n, (_, name)) in kinds.iter().enumerate() {
        document.devices.update(name, |d| {
            (d.rack_id, d.ru, d.watts) = (Some(rack_id.clone()), Some(1 + 3 * n as i32), Some(100.));
        });
    }
    let strip = nexmap_rack::suggestions::add_strip(&mut document, &rack_id, nexmap_rack::Feed::A).unwrap();
    let read = |document: &Document| {
        let phone = super::phone::column(document).html;
        (written_on(&laid(document, Paper::A3)).join(" "), phone)
    };
    let (paper, phone) = read(&document);
    assert!(!paper.contains("Nothing here takes much") && !paper.contains("no power"), "{paper}");
    assert!(paper.contains("3 stop") && paper.contains("3 devices stop with it."), "{paper}");
    assert!(phone.contains("3 stop") && !phone.contains("Without power"));
    document.devices.update(strip.as_str(), |d| d.interfaces.truncate(2));
    let (paper, phone) = read(&document);
    let said = "has no power, because no outlet is left for it in its rack.";
    // On paper it may take two lines, and is not cut.
    assert!(phone.contains(said), "{phone}");
    let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>().join(" ");
    assert!(words(&paper).contains(said), "{paper}");
    assert!(paper.contains("no power \u{b7}") && paper.contains("2 stop"), "{paper}");
}

/// Words that are each unlike the others, so that none can be missing unseen.
fn long_note(letters: usize) -> String {
    let mut out = String::from("If the internet is gone, call Ines, 0555 0100, or Piotr.");
    for n in 0.. {
        if out.chars().count() >= letters {
            break;
        }
        out += &match n {
            4 => format!(" {}", "Donaudampfschifffahrt".repeat(6)),
            n if n % 9 == 8 => format!("\nStep {n}: "),
            n => format!(" word{n}"),
        };
    }
    out.chars().take(letters).collect::<String>().trim().to_owned()
}

#[test]
fn a_note_for_a_bad_day_is_printed_to_the_last_letter() {
    let (mut faults, mut on_more) = (Vec::new(), 0);
    for (name, make) in nexmap_running::sizes::ALL {
        let bare = make();
        let Some((id, _)) = super::help(&bare) else { continue };
        for letters in [60, 300, 1_000, 3_000, 20_000] {
            // The largest of all take their time, and are laid out alike.
            if letters == 3_000 && bare.devices.len() > 400 {
                continue;
            }
            let note = long_note(letters);
            let mut document = bare.clone();
            document.devices.update(id.as_str(), |d| d.notes = Some(note.clone()));
            for paper in [Paper::A3, Paper::A4, Paper::Letter] {
                let made = laid(&document, paper);
                let what = format!("{name} {paper:?} {letters} letters");
                misplaced(&what, &made, &mut faults);
                let plain = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
                let (whole, mut from, mut pages) = (plain(&note), 0, Vec::new());
                for (n, page) in made.sheet.pages.iter().enumerate() {
                    let mut here = false;
                    let end = made.sheet.size.1 / page.scale - lay::MARGIN;
                    for mark in &page.marks {
                        let Shape::Text { text, at, .. } = &mark.shape else { continue };
                        let text = plain(text);
                        if from < whole.len() && !text.is_empty() && whole[from..].starts_with(&text) {
                            from += text.len();
                            here = true;
                            if at.y > end {
                                faults.push(format!("{what}: below the page"));
                            }
                        }
                    }
                    if here {
                        pages.push(n);
                    }
                }
                if from < whole.len() {
                    faults.push(format!("{what}: {from} of {} letters, on {pages:?}", whole.len()));
                }
                if pages.first() != Some(&0) || letters <= 3_000 && pages.len() > 1 {
                    faults.push(format!("{what}: on pages {pages:?}"));
                }
                if pages.len() > 1 {
                    on_more += 1;
                    let first = texts_of(&made.sheet.pages[0]);
                    if !first.contains(&"This continues on page 2.".to_owned()) {
                        faults.push(format!("{what}: the first page does not say that there is more"));
                    }
                }
            }
        }
    }
    assert!(on_more > 5, "{on_more}");
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults[..faults.len().min(40)].join("\n"));
}

/// A server beside the switch with two services, and one of them needs the other.
fn a_small_server(services: usize) -> Document {
    use nexmap_model::DeviceType::{Server, Switch};
    let mut document = joined(&[(Switch, "Core"), (Server, "SRV-02")], &[("Core", "SRV-02")]);
    let mut before: Option<nexmap_model::Id> = None;
    for n in 1..=services {
        let mut own = nexmap_model::Service::new(format!("Part {n}"));
        own.runs_on = vec![nexmap_model::Target::device("SRV-02".into())];
        if let Some(before) = before.replace(own.id.clone()) {
            own.needs = vec![nexmap_model::Need::new([nexmap_model::Target::service(before)])];
        }
        document.services.insert(own);
    }
    document
}

/// A small card says what its services need, and where it has no room for that, the page says so.
#[test]
fn a_small_card_says_what_its_services_need_or_that_it_is_left_out() {
    for count in [2, 4, 9] {
        for paper in [Paper::A4, Paper::A3] {
            let words = written_on(&laid(&a_small_server(count), paper)).join(" ");
            assert!(words.contains("\u{2192} needs Part 1"), "{count} on {paper:?}: {words}");
            assert!(!words.contains("left out"), "{count} on {paper:?}: {words}");
        }
    }
    // A switch with more on it than a small card lists.
    let mut document = a_small_server(5);
    document.devices.update("SRV-02", |d| d.device_type = nexmap_model::DeviceType::Switch);
    let words = written_on(&laid(&document, Paper::A4)).join(" ");
    assert!(words.contains("5 services") && words.contains("need is left out"), "{words}");
}

#[test]
fn no_page_leaves_out_what_a_service_needs_without_a_word() {
    let mut seen = [0, 0];
    for (name, make) in nexmap_running::sizes::ALL {
        let document = make();
        if document.devices.len() > 400 {
            continue;
        }
        for paper in [Paper::A3, Paper::A4] {
            let made = laid(&document, paper);
            let lay = super::lay::Lay::new(&made.facts);
            let needy = (0..made.facts.design.things.len()).filter(|t| !lay.needs(*t).is_empty()).count();
            let all: Vec<String> = made.sheet.pages.iter().flat_map(texts_of).collect();
            let told = all.iter().filter(|t| t.starts_with("\u{2192} needs")).count();
            let is_said = all.iter().any(|t| t.contains("need is left out"));
            seen[usize::from(is_said)] += 1;
            assert!(is_said || told >= needy, "{name} on {paper:?}: {told} of {needy}");
        }
    }
    println!("with all of it {}, and with less {}", seen[0], seen[1]);
}

/// Where a cable is in another port than its link says, the first page says at its foot that some are.
#[test]
fn a_sheet_says_when_links_and_cables_disagree() {
    use nexmap_model::{Interface, PortRef, RackCable};
    let mut document = nexmap_running::sizes::small_office();
    let link = document.links.iter().next().unwrap().clone();
    let at = |id: &nexmap_model::Id, n: usize| PortRef {
        device_id: id.clone(),
        iface_id: format!("{id}-more-{n}").into(),
    };
    for id in [&link.source_id, &link.target_id] {
        document.devices.update(id.as_str(), |d| {
            d.interfaces.extend(
                (0..2).map(|n| Interface { id: at(id, n).iface_id, ..Interface::new(format!("X{n}")) }),
            );
        });
    }
    document.links.update(link.id.as_str(), |l| {
        l.source_iface_id = Some(at(&link.source_id, 0).iface_id);
        l.target_iface_id = Some(at(&link.target_id, 0).iface_id);
    });
    for (port, count) in [(0, 0), (1, 1)] {
        let cable = RackCable::new(at(&link.source_id, port), at(&link.target_id, 0), "#000");
        document.rack_cables.insert(RackCable { id: "c".into(), ..cable });
        for paper in [Paper::A3, Paper::A4] {
            let made = laid(&document, paper);
            let told = written_on(&made).iter().filter(|t| t.contains("the cable in the racks.")).count();
            assert_eq!(told, count, "{paper:?}");
        }
    }
}
