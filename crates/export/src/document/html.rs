//! The document as one web page.

use std::fmt::Write;

use nexmap_model::Document;

use super::{Outline, Section, Table};
use crate::{
    colour::WHITE,
    diagram::{self, DiagramOptions},
    fonts::{Font, Used},
    names::line,
    onesheet::{self, SheetOptions},
    svg::{self, Fonts, escape},
};

/// More columns than an upright sheet of paper has room for.
const WIDE: usize = 6;
/// Contents list at most this many parts of a section.
const MOST_PARTS: usize = 24;

const STYLE: &str = include_str!("document.css");

fn e(text: &str) -> String {
    escape(&line(text, 4000))
}

/// Which columns hold names, numbers and addresses, set in mono.
fn is_mono(title: &str) -> bool {
    matches!(
        title,
        "Port"
            | "Address"
            | "Subnet"
            | "Gateway"
            | "VLAN"
            | "ID"
            | "Unit"
            | "Serial"
            | "Asset tag"
            | "Count"
            | "Circuit"
            | "Hosts"
            | "Used"
            | "Free"
            | "Used %"
            | "Ports"
            | "Links"
            | "Devices cut off"
            | "Speed"
    )
}

/// A status word gets a mark in its colour. The word is always there too.
fn status(title: &str, text: &str) -> Option<&'static str> {
    match (title, text) {
        ("Status", "Met" | "active") => Some("good"),
        ("Status", "Broken" | "decommissioned") | ("Severity", "Error") => Some("bad"),
        ("Status", "maintenance") | ("Severity", "Warning") => Some("warn"),
        ("Status", "planned") | ("Severity", "Note") => Some("info"),
        ("Status", "Not checked" | "No device matches" | "No subnets yet") => Some("none"),
        _ => None,
    }
}

fn table(t: &Table, out: &mut String) {
    // A column nobody filled in says nothing.
    let keep: Vec<usize> = (0..t.columns.len())
        .filter(|i| *i == 0 || t.rows.iter().any(|r| r.get(*i).is_some_and(|c| !c.is_empty())))
        .collect();
    out.push_str("<div class=\"wrap\"><table><thead><tr>");
    for i in &keep {
        let _ = write!(out, "<th scope=\"col\">{}</th>", e(&t.columns[*i]));
    }
    out.push_str("</tr></thead><tbody>");
    for row in &t.rows {
        out.push_str("<tr>");
        for i in &keep {
            let text = row.get(*i).map_or("", String::as_str);
            let title = t.columns[*i].as_str();
            let class = if *i == 0 {
                " class=\"lead\""
            } else if is_mono(title) {
                " class=\"mono\""
            } else {
                ""
            };
            match status(title, text) {
                Some(mark) => {
                    let _ = write!(out, "<td{class}><span class=\"dot {mark}\"></span>{}</td>", e(text));
                }
                None => {
                    let _ = write!(out, "<td{class}>{}</td>", e(text));
                }
            }
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table></div>");
}

fn section(s: &Section, depth: usize, out: &mut String) {
    let h = depth.min(6);
    let wide = s.table.as_ref().is_some_and(|t| t.columns.len() > WIDE);
    let class = match (depth, wide) {
        (2, true) => "top wide",
        (2, false) => "top",
        (_, true) => "sub wide",
        _ => "sub",
    };
    let _ = write!(out, "<section id=\"{}\" class=\"{class}\"><h{h}>{}</h{h}>", e(&s.id), e(&s.title));
    if !s.intro.is_empty() {
        let _ = write!(out, "<p class=\"intro\">{}</p>", e(&s.intro));
    }
    if !s.figures.is_empty() {
        out.push_str("<dl class=\"figures\">");
        for (value, name) in &s.figures {
            let _ = write!(out, "<div><dt>{}</dt><dd>{}</dd></div>", e(name), e(value));
        }
        out.push_str("</dl>");
    }
    for p in &s.paragraphs {
        let _ = write!(out, "<p>{}</p>", e(p));
    }
    if !s.bullets.is_empty() {
        out.push_str("<ul>");
        s.bullets.iter().for_each(|b| {
            let _ = write!(out, "<li>{}</li>", e(b));
        });
        out.push_str("</ul>");
    }
    if let Some(t) = s.table.as_ref().filter(|t| !t.rows.is_empty()) {
        table(t, out);
    }
    s.sections.iter().for_each(|s| section(s, depth + 1, out));
    out.push_str("</section>");
}

pub(super) fn write(outline: &Outline, document: &Document, options: &DiagramOptions) -> String {
    let mut body = String::new();
    let only_racks = super::is_only_racks(document);
    let (logo, logo_style) = crate::logo::page(document, 48);
    let _ = write!(
        body,
        "<header>{logo}<div><p class=\"eyebrow\">{}</p><h1>{}</h1><p class=\"subtitle\">{}</p></div></header>",
        if only_racks { "Rack documentation" } else { "Network documentation" },
        e(&outline.title),
        e(&outline.subtitle)
    );
    body.push_str("<div class=\"page\"><nav aria-label=\"Contents\"><p class=\"eyebrow\">Contents</p><ol>");
    for s in &outline.sections {
        let _ = write!(body, "<li><a href=\"#{}\">{}</a>", e(&s.id), e(&s.title));
        if !s.sections.is_empty() && s.sections.len() <= MOST_PARTS {
            body.push_str("<ol>");
            for s in &s.sections {
                let _ = write!(body, "<li><a href=\"#{}\">{}</a></li>", e(&s.id), e(&s.title));
            }
            body.push_str("</ol>");
        }
        body.push_str("</li>");
    }
    body.push_str("</ol></nav><main>");

    let mut drawn = String::new();
    let mut used = Used::default();
    let (drawing, label) = if only_racks {
        let options = crate::racks::ElevationOptions { names: options.labels, ..Default::default() };
        (
            crate::racks::plain_elevation(document, nexmap_rack::schedules::Scope::All, &options),
            "Rack drawing",
        )
    } else {
        let ground = options.ground.or(Some(WHITE));
        let options = DiagramOptions { ground, ..options.clone() };
        let (document, options) = &crate::bare::drawn(document, &options);
        (diagram::scene(document, options).drawing, "Network diagram")
    };
    // All of it on one page comes first, for whoever has never seen the design.
    if !only_racks && options.labels && !document.devices.is_empty() {
        let own = SheetOptions {
            date: options.date.clone(),
            logo: false,
            addresses: options.addresses,
            ground: options.ground.unwrap_or(WHITE),
            ..SheetOptions::default()
        };
        let sheet = onesheet::first(document, &own);
        sheet.each_text(&mut |t| used.add(t.font, &t.text));
        let svg = svg::write(&sheet, Fonts::Named);
        let _ = write!(
            drawn,
            "<figure class=\"diagram\" role=\"img\" aria-label=\"The whole design as a sheet\">{svg}</figure>"
        );
    }
    if document.devices.is_empty() && document.objects.is_empty() && !only_racks {
        // Nothing to show.
    } else {
        drawing.each_text(&mut |t| used.add(t.font, &t.text));
        let svg = svg::write(&drawing, Fonts::Named);
        let _ = write!(drawn, "<figure class=\"diagram\" role=\"img\" aria-label=\"{label}\">{svg}</figure>");
    }
    for (i, s) in outline.sections.iter().enumerate() {
        section(s, 2, &mut body);
        if i == 0 {
            body.push_str(&drawn);
        }
    }
    body.push_str("</main></div><footer>Made on this computer by NexMap. Nothing was uploaded.</footer>");

    // Any letter may be set in any of the page's faces.
    for font in [Font::Sans, Font::SansSemi, Font::Mono, Font::MonoMedium] {
        used.add(font, &body);
        used.add(font, &body.to_uppercase());
    }
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; \
         font-src data:; img-src data:; base-uri 'none'; form-action 'none'\">\
         <title>{}</title><style>{}{STYLE}{logo_style}</style></head><body>{body}</body></html>\n",
        e(&outline.title),
        used.css(),
    )
}
