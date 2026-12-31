//! The diagram as one web page to pan, zoom and search, for people without NexMap.
//!
//! The page holds one fixed script, and its security policy allows that script
//! alone, by its hash. Everything from the design is written as escaped text, never
//! into the script, so nothing in a design can run.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

use base64::Engine as _;
use nexmap_engine::topology::display_name;
use nexmap_model::{Device, Document, Id};
use nexmap_plan::places::Located;
use sha2::{Digest as _, Sha256};

use crate::{
    Export, ExportError,
    bare::{Taken, without_addresses},
    colour::WHITE,
    diagram::{self, DiagramOptions, Scope},
    fonts::{Font, Used},
    layers,
    names::{self, filled, line, plural},
    onesheet::unaddressed,
    raster,
    rules::{self, Status},
    svg::{self, Fonts, escape},
};

const SCRIPT: &str = include_str!("viewer.js");
const STYLE: &str = include_str!("viewer.css");

fn e(text: &str) -> String {
    escape(&line(text, 2000))
}

/// What the page tells of a device.
struct Tells<'a> {
    names: bool,
    located: Located,
    addresses: bool,
    /// What is in the file, where that is not everything.
    only: Option<HashSet<&'a Id>>,
}

/// What a click on a device shows. Serial numbers, notes and prices stay out: the
/// page is made to be passed around.
fn details(
    document: &Document,
    device: &Device,
    links: &[&nexmap_model::Link],
    tells: &Tells,
    out: &mut String,
) {
    let id = &device.id;
    let _ = write!(
        out,
        "<article data-for=\"{}\" hidden><div class=\"own\"><p class=\"eyebrow\">{}</p><h2>{}</h2><dl>",
        escape(id.as_str()),
        e(nexmap_rack::gear::kind_label(device)),
        e(display_name(device))
    );
    let make = [&device.vendor, &device.model].map(|t| t.as_deref().unwrap_or_default()).join(" ");
    let status = device.status.as_ref().map_or("active", |s| s.as_str());
    for (name, value, mono) in [
        ("Address", device.management_ip.as_deref().filter(|_| tells.addresses), true),
        ("Model", Some(make.as_str()), false),
        ("Role", device.role.as_deref(), false),
        ("Location", tells.names.then(|| tells.located.say(device)), false),
        ("Status", Some(status), false),
    ] {
        if let Some(value) = filled(value) {
            let class = if mono { " class=\"mono\"" } else { "" };
            let _ = write!(out, "<div><dt>{name}</dt><dd{class}>{}</dd></div>", e(value));
        }
    }
    let _ = write!(out, "</dl></div><ul><li class=\"eyebrow\">{}</li>", plural(links.len(), "link"));
    let mut away = 0;
    for l in links {
        let near_first = l.source_id == *id;
        let far = if near_first { &l.target_id } else { &l.source_id };
        if tells.only.as_ref().is_some_and(|only| !only.contains(far)) {
            away += 1;
            continue;
        }
        let end = |first: bool| {
            let (id, iface, typed) = if first == near_first {
                (&l.source_id, &l.source_iface_id, &l.source_interface)
            } else {
                (&l.target_id, &l.target_iface_id, &l.target_interface)
            };
            let device = document.devices.get(id.as_str());
            let named = iface.as_ref().and_then(|i| device?.interface(i.as_str())).map(|i| i.name.as_str());
            let port = filled(named).or(filled(typed.as_deref())).filter(|_| tells.names);
            (id, device, port.unwrap_or_default())
        };
        let ((_, _, port), (far, device, far_port)) = (end(true), end(false));
        let _ = write!(
            out,
            "<li><span class=\"mono near\">{}</span> <button type=\"button\" data-target=\"{}\">{}</button> \
             <span class=\"mono\">{}</span></li>",
            e(port),
            escape(far.as_str()),
            e(device.map_or("missing device", display_name)),
            e(far_port),
        );
    }
    if away > 0 {
        let things = if away == 1 { "something that is" } else { "things that are" };
        let _ = write!(out, "<li class=\"why\">{} to {things} not in this file</li>", plural(away, "link"));
    }
    out.push_str("</ul></article>");
}

fn rules_panel(report: &[rules::Entry], out: &mut String) {
    if report.is_empty() {
        return;
    }
    let _ = write!(out, "<section><p class=\"eyebrow\">Rules</p><h2>{}</h2><ul>", e(&rules::verdict(report)));
    for entry in report {
        let class = match entry.status {
            Status::Met => "met",
            Status::Broken => "broken",
            Status::Unmatched(_) | Status::NotChecked => "unchecked",
        };
        let _ = write!(
            out,
            "<li><span class=\"dot {class}\"></span>{} <span class=\"why\">{}{}</span>",
            e(&entry.label),
            entry.status.label(),
            if entry.detail.is_empty() { String::new() } else { format!(". {}", e(&entry.detail)) },
        );
        if !entry.offenders.is_empty() {
            out.push_str("<ul>");
            for o in &entry.offenders {
                let _ = write!(
                    out,
                    "<li><button type=\"button\" data-target=\"{}\">{}</button> <span class=\"why\">{}</span></li>",
                    escape(o.id.as_str()),
                    e(&o.name),
                    e(&o.reason)
                );
            }
            out.push_str("</ul>");
        }
        out.push_str("</li>");
    }
    out.push_str("</ul></section>");
}

/// The options of a page, and whether anything in it says names.
fn of_page(options: &DiagramOptions) -> (DiagramOptions, bool) {
    let ground = options.ground.or(Some(WHITE));
    (DiagramOptions { ground, ..options.clone() }, options.labels || options.names_on_click)
}

/// The drawing in the page. Without addresses it has none in a note or a name either, as they
/// would be found by the search.
fn drawn<'a>(taken: &'a Taken) -> diagram::Scene<'a> {
    let mut scene = taken.scene();
    if !taken.options.addresses {
        scene.drawing.hide_addresses();
    }
    scene
}

/// The drawing as it is in the page, as a PNG at most `longest` pixels wide or high, and what to
/// say about the page.
pub fn preview(
    document: &Document,
    options: &DiagramOptions,
    longest: f64,
) -> Result<(Vec<u8>, Vec<String>), ExportError> {
    let (options, names) = of_page(options);
    let taken = Taken::for_page(document, &options, names);
    let diagram::Scene { drawing, mut notes, .. } = drawn(&taken);
    let told = rules::told(&taken.document, &taken.options).len();
    notes.extend(rules::left_out(document, told, names));
    let scale = (longest / drawing.view.width.max(drawing.view.height).max(1.)).clamp(0.01, 2.);
    Ok((raster::png(&drawing, scale)?.0, notes))
}

/// The diagram as a page that opens in any browser and needs nothing else.
pub fn html(document: &Document, options: &DiagramOptions) -> Export {
    let (options, names) = of_page(options);
    let taken = Taken::for_page(document, &options, names);
    let design = document;
    let (document, options) = (taken.document.as_ref(), taken.options.as_ref());
    let scene = drawn(&taken);
    let drawing = &scene.drawing;
    let part = options.scope != Scope::Whole;
    let hidden = layers::hidden(document);
    let tells = Tells {
        names,
        located: Located::of(document),
        addresses: options.addresses,
        only: (part || !hidden.is_empty()).then(|| scene.spots.iter().map(|(id, _)| *id).collect()),
    };
    let mut links: HashMap<&Id, Vec<&nexmap_model::Link>> = HashMap::new();
    for l in document.links.iter().filter(|l| !hidden.contains(&l.layer_id)) {
        links.entry(&l.source_id).or_default().push(l);
        if l.source_id != l.target_id {
            links.entry(&l.target_id).or_default().push(l);
        }
    }
    let mut side = String::new();
    let mut shown = 0;
    for device in scene.spots.iter().filter_map(|(id, _)| document.devices.get(id.as_str())) {
        shown += 1;
        details(document, device, links.get(&device.id).map_or(&[], Vec::as_slice), &tells, &mut side);
    }
    side.push_str("<p id=\"hint\" class=\"hint\">Click a device to see its details and links.</p>");
    let told = rules::told(document, options);
    rules_panel(&told, &mut side);

    // The same in one column, for a phone and for whoever wants to read rather than look.
    let seen = layers::without(document);
    let whole = names && !part && !crate::onesheet::is_empty(&seen);
    let bare = (whole && !options.addresses).then(|| unaddressed(&seen));
    let sheet = whole.then(|| crate::onesheet::column(bare.as_ref().unwrap_or(&seen)));
    let title = diagram::title(document);
    let (logo, logo_style) = crate::logo::page(document, 26);
    let find = match (&sheet, options.addresses) {
        (Some(_), true) => "Find a name, address or port",
        (Some(_), false) => "Find a name or port",
        (None, _) => "Find a device",
    };
    let views = if sheet.is_some() {
        "<nav aria-label=\"View\"><button id=\"to-sheet\" type=\"button\" aria-pressed=\"false\">Sheet</button>\
         <button id=\"to-drawing\" type=\"button\" aria-pressed=\"true\">Drawing</button></nav>"
    } else {
        ""
    };
    let column = sheet.as_ref().map_or(String::new(), |s| {
        format!(
            "<div id=\"sheet\" tabindex=\"-1\"><div class=\"columns\">{}</div><p id=\"none\" class=\"quiet\" hidden>Nothing here is called that.</p></div>\
             <div id=\"bar\" role=\"status\" hidden><div id=\"said\"></div><button id=\"ask\" type=\"button\">What stops without it?</button>\
             <button id=\"back\" type=\"button\">Put it back</button></div>",
            s.html
        )
    });
    let page = format!(
        "<header>{logo}<h1>{}</h1><span class=\"count\">{}</span>{views}<span class=\"gap\"></span>\
         <input id=\"search\" type=\"search\" placeholder=\"{find}\" aria-label=\"{find}\"></header>{column}\
         <main id=\"stage\">{}<div class=\"tools\">\
         <button id=\"out\" type=\"button\" aria-label=\"Zoom out\">−</button>\
         <button id=\"in\" type=\"button\" aria-label=\"Zoom in\">+</button>\
         <button id=\"fit\" type=\"button\">Fit</button></div></main><aside>{side}</aside>",
        e(&title),
        plural(shown, "device"),
        svg::write(drawing, Fonts::Named),
    );
    // Whatever else says one, such as a role, a service or a name in the sheet.
    let (page, title) = if options.addresses {
        (page, title)
    } else {
        (without_addresses(&page).into_owned(), without_addresses(&title).into_owned())
    };
    let mut used = Used::default();
    drawing.each_text(&mut |t| used.add(t.font, &t.text));
    let words = format!("{title}{side}{page}0123456789−+Fit→·");
    for font in [Font::Sans, Font::SansSemi, Font::Mono, Font::MonoMedium] {
        used.add(font, &words);
        used.add(font, &words.to_uppercase());
    }
    let sheet_style = sheet.map(|s| s.css).unwrap_or_default();
    let hash = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(SCRIPT.as_bytes()));
    let [r, g, b] = drawing.ground.unwrap_or(WHITE);
    let html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'sha256-{hash}'; \
         style-src 'unsafe-inline'; font-src data:; img-src data:; base-uri 'none'; form-action 'none'\">\
         <title>{}</title><style>{}{STYLE}{sheet_style}{logo_style}#stage{{background:#{r:02x}{g:02x}{b:02x}}}</style></head>\
         <body>{page}<script>{SCRIPT}</script></body></html>\n",
        e(&title),
        used.css(),
    );
    Export {
        file_name: names::file_name(
            &if names { format!("{} viewer", document.project.name) } else { "Interactive page".into() },
            "html",
        ),
        media_type: "text/html",
        bytes: html.into_bytes(),
        notes: scene.notes.into_iter().chain(rules::left_out(design, told.len(), names)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::office;

    fn text(document: &Document) -> String {
        String::from_utf8(html(document, &DiagramOptions::default()).bytes).unwrap()
    }

    #[test]
    fn only_its_own_script_may_run_and_nothing_is_fetched() {
        let page = text(&office());
        assert_eq!(page.matches("<script").count(), 1);
        let policy =
            page.split("Content-Security-Policy\" content=\"").nth(1).unwrap().split('"').next().unwrap();
        let script = policy.split(';').find(|p| p.trim().starts_with("script-src")).unwrap();
        assert!(!script.contains("unsafe") && script.contains("'sha256-"));
        assert!(policy.starts_with("default-src 'none'"));
        assert!(!SCRIPT.contains("</script") && !SCRIPT.contains("innerHTML") && !SCRIPT.contains("eval"));
        let rest = page.replace("http://www.w3.org/2000/svg", "");
        assert!(!rest.contains("http:") && !rest.contains("https:"));
    }

    #[test]
    fn the_sheet_is_in_it_with_what_stops_and_without_notes() {
        let mut d = nexmap_running::sizes::lab();
        let id = d.devices.iter().find(|x| x.name == "cellar").map(|x| x.id.clone()).unwrap();
        d.devices.update(id.as_str(), |x| x.notes = Some("spare key under the mat".into()));
        let page = text(&d);
        assert!(page.contains("id=\"sheet\"") && !page.contains("under the mat"));
        for words in ["films.lab.example", "RAID-Z1", "What outsiders can reach", "THINGS (Home Assistant)"] {
            assert!(page.contains(words), "{words}");
        }
        // Without the store ten services stop, and the page says which.
        let answer =
            page.split("<b>Without cellar</b>").next().unwrap().rsplit("<p data-of=").next().unwrap();
        let off = answer.split("data-off=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(off.split(' ').count() >= 10, "{off}");
        // Nothing says a name where names are left out, or only a part is drawn.
        for options in [
            DiagramOptions { labels: false, ..Default::default() },
            DiagramOptions { scope: Scope::Only([id].into()), ..Default::default() },
        ] {
            let page = String::from_utf8(html(&d, &options).bytes).unwrap();
            assert!(!page.contains("id=\"sheet\"") && !page.contains("films.lab.example"));
        }
    }

    /// On paper: colours as they are, no controls, and the paper turned as the drawing is.
    #[test]
    fn it_has_rules_for_paper() {
        let page = text(&office());
        let print = page
            .split("@media print{:root")
            .nth(1)
            .expect("rules for paper")
            .split("</style>")
            .next()
            .unwrap();
        for rule in [
            "print-color-adjust:exact",
            "header input,header nav,.tools,aside,#bar,#none{display:none}",
            "html,body{height:auto}",
            "max-height:calc(100vh - 48px)",
            "#sheet{overflow:visible",
        ] {
            assert!(print.contains(rule), "{rule}");
        }
        assert!(page.contains("@page wide{size:landscape}") && SCRIPT.contains("beforeprint"));
    }

    #[test]
    fn every_device_has_details_without_its_private_fields() {
        let mut d = office();
        d.devices.update("core-01", |x| {
            x.serial = Some("SER-SECRET".into());
            x.notes = Some("spare key under the mat".into());
        });
        let page = text(&d);
        assert_eq!(page.matches("<article").count(), 20);
        assert!(!page.contains("SER-SECRET") && !page.contains("under the mat"));
        assert!(page.contains("data-target=\"wh-sw\""));
    }

    #[test]
    fn without_names_a_click_says_what_kind_a_device_is_and_nothing_of_whose() {
        let mut d = office();
        d.project.name = "Wren Quarry".into();
        for id in d.devices.ids().cloned().collect::<Vec<Id>>() {
            d.devices.update(id.as_str(), |x| {
                x.name = format!("wren-{}", x.name);
                x.management_ip = Some("10.77.41.7".into());
                (x.role, x.location) = (Some("Wren core".into()), Some("Wren cellar".into()));
                (x.vendor, x.model) = (Some("Wren".into()), Some("Wren 77".into()));
                x.interfaces.iter_mut().for_each(|p| p.name = "wren port".into());
            });
        }
        for id in d.links.ids().cloned().collect::<Vec<Id>>() {
            d.links.update(id.as_str(), |l| {
                l.name = Some("Wren line".into());
                (l.source_interface, l.target_interface) = (Some("wren a".into()), Some("wren b".into()));
            });
        }
        let rule = nexmap_engine::rules::make_rule(nexmap_model::RuleKind::Naming, "server", "WREN-#", 0);
        d.custom_rules.insert(rule);
        assert!(text(&d).contains("wren-core-01"));
        let bare = DiagramOptions { labels: false, ..Default::default() };
        let made = html(&d, &bare);
        let page = String::from_utf8(made.bytes).unwrap();
        let found = page.to_lowercase().find("wren").map(|at| &page[at.saturating_sub(80)..at + 40]);
        assert_eq!(found, None);
        assert!(!page.contains("10.77.41.7") && made.file_name == "Interactive page.html");
        assert_eq!(page.matches("<article").count(), 20);
        assert!(page.contains("<h2>Switch 1</h2>") && page.contains(">Switch 2</button>"));
        assert!(made.notes.iter().any(|n| n.contains("rules name things")), "{:?}", made.notes);
    }

    /// Tidying puts a place that is only written in words into the id of the zone round it.
    #[test]
    fn without_names_ids_are_numbers_and_a_click_still_finds_its_device() {
        let mut d = office();
        for id in d.devices.ids().take(6).cloned().collect::<Vec<Id>>() {
            d.devices.update(id.as_str(), |x| x.location = Some("Wren Pier, Wren floor".into()));
        }
        let plan = nexmap_plan::sites::Plan { level: nexmap_plan::sites::Level::Site, zones: true };
        let d = nexmap_plan::sites::arrange(&d, plan, Device::bounds, || true).unwrap().document;
        assert!(text(&d).contains("data-id=\"site-zone:text:wren pier"));
        let options = DiagramOptions { labels: false, ..Default::default() };
        let page = String::from_utf8(html(&d, &options).bytes).unwrap();
        assert!(!page.to_lowercase().contains("wren"));
        let of = |name: &str| -> Vec<&str> {
            page.split(&format!(" {name}=\"")).skip(1).filter_map(|s| s.split('"').next()).collect()
        };
        let (drawn, details, targets) = (of("data-id"), of("data-for"), of("data-target"));
        assert_eq!(details.len(), 20);
        let is_number = |id: &str| {
            id.trim_start_matches("site-zone:").strip_prefix('n').is_some_and(|n| n.parse::<usize>().is_ok())
        };
        assert!(drawn.iter().all(|id| is_number(id)), "{drawn:?}");
        assert!(!targets.is_empty() && targets.iter().all(|id| details.contains(id)), "{targets:?}");
        // The thing that is clicked is the one that its details are of.
        let named = text(&d);
        let ids = |page: &str| -> Vec<String> {
            let all = page.split("<article data-for=\"").skip(1);
            all.map(|s| s.split('"').next().unwrap().to_owned()).collect()
        };
        let place = |page: &str, id: &str| {
            let own = page.split(&format!("data-id=\"{id}\"")).find_map(|s| s.strip_prefix("><use "));
            own.map(|s| s.split("/>").next().unwrap().to_owned())
        };
        for (new, old) in ids(&page).iter().zip(ids(&named)) {
            assert!(place(&page, new).is_some() && place(&page, new) == place(&named, &old), "{old}");
        }
    }
}
