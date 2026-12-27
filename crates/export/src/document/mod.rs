//! The as-built document: what a client, an auditor or the next administrator
//! needs to know. One outline feeds the HTML and the Markdown, so the two always
//! hold the same facts.

mod html;
mod markdown;
mod outline;

use nexmap_model::Document;

use crate::{Export, Stamp, diagram::DiagramOptions, names};

pub(crate) use outline::natural;
pub use outline::{Outline, Section, Table, outline};

/// Whether a design is racks alone. Without a diagram there is nothing to say of links,
/// or of failures on the network.
pub fn is_only_racks(document: &Document) -> bool {
    !document.racks.is_empty()
        && !document.is_drawn()
        && document.links.is_empty()
        && document.subnets.is_empty()
}

/// The document as one web page that needs nothing else: the diagram, fonts and
/// styles are inside, and it holds no script.
pub fn html(document: &Document, diagram: &DiagramOptions) -> Export {
    let outline = outline(document, diagram.stamp());
    Export {
        file_name: names::file_name(&format!("{} documentation", document.project.name), "html"),
        media_type: "text/html",
        bytes: html::write(&outline, document, diagram).into_bytes(),
        notes: Vec::new(),
    }
}

/// The document as text, for a wiki or a repository.
pub fn markdown(document: &Document, stamp: impl Into<Stamp>) -> Export {
    Export {
        file_name: names::file_name(&format!("{} documentation", document.project.name), "md"),
        media_type: "text/markdown",
        bytes: markdown::write(&outline(document, stamp)).into_bytes(),
        notes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::office;

    fn text(export: Export) -> String {
        String::from_utf8(export.bytes).unwrap()
    }

    #[test]
    fn both_formats_hold_the_same_sections() {
        let d = office();
        let page = text(html(&d, &DiagramOptions::default()));
        let words = text(markdown(&d, "2026-03-14"));
        for section in &outline(&d, "2026-03-14").sections {
            assert!(page.contains(&format!("<section id=\"{}\"", section.id)), "{}", section.id);
            assert!(words.contains(&format!("<a id=\"{}\"></a>", section.id)));
        }
        assert!(page.contains("Twe1/0/23") && words.contains("Twe1/0/23"));
    }

    #[test]
    fn the_page_runs_no_script_and_loads_nothing() {
        let page = text(html(&office(), &DiagramOptions::default()));
        assert!(page.contains("default-src 'none'") && !page.contains("<script"));
        let links = page.replace("http://www.w3.org/2000/svg", "");
        assert!(!links.contains("http:") && !links.contains("https:"));
    }

    #[test]
    fn the_same_design_gives_the_same_bytes() {
        let (d, options) = (office(), DiagramOptions { date: "2026-03-14".into(), ..Default::default() });
        assert_eq!(html(&d, &options), html(&d, &options));
        assert_eq!(markdown(&d, "2026-03-14"), markdown(&d, "2026-03-14"));
    }
}
