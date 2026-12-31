//! The diagram as one web page to pan, zoom and search, for people without NexMap.
//!
//! The page holds one fixed script, and its security policy allows that script
//! alone, by its hash. Everything from the design is written as escaped text, never
//! into the script, so nothing in a design can run.

use std::{collections::HashMap, fmt::Write};

use base64::Engine as _;
use nexmap_engine::topology::display_name;
use nexmap_model::{Device, Document, Id};
use sha2::{Digest as _, Sha256};

use crate::{
    Export, bare,
    colour::WHITE,
    diagram::Scope,
    diagram::{self, DiagramOptions},
    fonts::{Font, Used},
    names::{self, filled, line, plural},
    rules::{self, Status},
    svg::{self, Fonts, escape},
};

const SCRIPT: &str = include_str!("viewer.js");
const STYLE: &str = include_str!("viewer.css");

fn e(text: &str) -> String {
    escape(&line(text, 2000))
}

/// What a click on a device shows. Serial numbers, notes and prices stay out: the
/// page is made to be passed around. With `numbered`, which has another name for each
/// device, it says only what kind of thing it is. `id_of` gives the ids that the drawing has.
fn details(
    document: &Document,
    device: &Device,
    links: &[&nexmap_model::Link],
    numbered: Option<&HashMap<&Id, String>>,
    id_of: &mut impl FnMut(&Id) -> String,
    out: &mut String,
) {
    let id = &device.id;
    let named = numbered.is_none();
    let called = |device: &Device| match numbered {
        Some(names) => names.get(&device.id).cloned().unwrap_or_default(),
        None => display_name(device).to_owned(),
    };
    let _ = write!(
        out,
        "<article data-for=\"{}\" hidden><div class=\"own\"><p class=\"eyebrow\">{}</p><h2>{}</h2><dl>",
        escape(&id_of(id)),
        e(if named { nexmap_rack::gear::kind_label(device) } else { bare::kind(device) }),
        e(&called(device))
    );
    let make = [&device.vendor, &device.model].map(|t| t.as_deref().unwrap_or_default()).join(" ");
    let status = match &device.status {
        Some(nexmap_model::Lifecycle::Other(_)) if !named => "",
        status => status.as_ref().map_or("active", |s| s.as_str()),
    };
    for (name, value, mono) in [
        ("Address", device.management_ip.as_deref().filter(|_| named), true),
        ("Model", named.then_some(make.as_str()), false),
        ("Role", device.role.as_deref().filter(|_| named), false),
        ("Location", device.location.as_deref().filter(|_| named), false),
        ("Status", Some(status), false),
    ] {
        if let Some(value) = filled(value) {
            let class = if mono { " class=\"mono\"" } else { "" };
            let _ = write!(out, "<div><dt>{name}</dt><dd{class}>{}</dd></div>", e(value));
        }
    }
    let _ = write!(out, "</dl></div><ul><li class=\"eyebrow\">{}</li>", plural(links.len(), "link"));
    for l in links {
        let near_first = l.source_id == *id;
        let end = |first: bool| {
            let (id, iface, typed) = if first == near_first {
                (&l.source_id, &l.source_iface_id, &l.source_interface)
            } else {
                (&l.target_id, &l.target_iface_id, &l.target_interface)
            };
            let device = document.devices.get(id.as_str());
            let own = iface.as_ref().and_then(|i| device?.interface(i.as_str())).map(|i| i.name.as_str());
            let port = filled(own).or(filled(typed.as_deref())).filter(|_| named);
            (id, device, port.unwrap_or_default())
        };
        let ((_, _, port), (far, device, far_port)) = (end(true), end(false));
        let _ = write!(
            out,
            "<li><span class=\"mono\">{}</span> <button type=\"button\" data-target=\"{}\">{}</button> \
             <span class=\"mono\">{}</span></li>",
            e(port),
            escape(&id_of(far)),
            e(&device.map_or("missing device".into(), called)),
            e(far_port),
        );
    }
    out.push_str("</ul></article>");
}

fn rules_panel(document: &Document, out: &mut String) {
    let report = rules::report(document);
    if report.is_empty() {
        return;
    }
    let _ =
        write!(out, "<section><p class=\"eyebrow\">Rules</p><h2>{}</h2><ul>", e(&rules::verdict(&report)));
    for entry in &report {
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

/// The diagram as a page that opens in any browser and needs nothing else.
pub fn html(document: &Document, options: &DiagramOptions) -> Export {
    let options = DiagramOptions { ground: options.ground.or(Some(WHITE)), ..options.clone() };
    let (document, options) = &bare::drawn(document, &options);
    let mut scene = diagram::scene(document, options);
    let mut ids = scene.ids.take();
    let mut id_of = |id: &Id| match &mut ids {
        Some(ids) => ids.of(id.as_str()),
        None => id.as_str().to_owned(),
    };
    let drawing = &scene.drawing;
    let mut links: HashMap<&Id, Vec<&nexmap_model::Link>> = HashMap::new();
    for l in document.links.iter() {
        links.entry(&l.source_id).or_default().push(l);
        if l.source_id != l.target_id {
            links.entry(&l.target_id).or_default().push(l);
        }
    }
    let numbered = (!options.labels).then(|| bare::numbered(document));
    let mut side = String::new();
    let mut shown = 0;
    for device in scene.spots.iter().filter_map(|(id, _)| document.devices.get(id.as_str())) {
        shown += 1;
        let links = links.get(&device.id).map_or(&[][..], Vec::as_slice);
        details(document, device, links, numbered.as_ref(), &mut id_of, &mut side);
    }
    side.push_str("<p id=\"hint\" class=\"hint\">Click a device to see its details and links.</p>");
    let left_out = match options.labels {
        true => {
            rules_panel(document, &mut side);
            None
        }
        false => bare::without_rules(document),
    };

    // The same in one column, for a phone and for whoever wants to read rather than look.
    let whole = options.labels && options.scope == Scope::Whole && !crate::onesheet::is_empty(document);
    let sheet = whole.then(|| crate::onesheet::column(document));
    let title = if options.labels { line(&document.project.name, 200) } else { String::new() };
    let title = if title.is_empty() { bare::TITLE.to_owned() } else { title };
    let (logo, logo_style) = crate::logo::page(document, 26);
    let find = if sheet.is_some() { "Find a name, address or port" } else { "Find a device" };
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
        file_name: match options.labels {
            true => names::file_name(&format!("{} viewer", document.project.name), "html"),
            false => names::file_name("Interactive page", "html"),
        },
        media_type: "text/html",
        bytes: html.into_bytes(),
        notes: scene.notes.into_iter().chain(left_out).collect(),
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
        let made = html(&d, &DiagramOptions { labels: false, addresses: true, ..Default::default() });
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
        let is_number = |id: &str| id.strip_prefix('n').is_some_and(|n| n.parse::<usize>().is_ok());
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
}
