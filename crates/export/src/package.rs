//! Everything about a project in one ZIP, for handing over.

use std::io::{Cursor, Write};

use nexmap_engine::{LengthUnit, Severity, validate};
use nexmap_model::{Document, Id};
use nexmap_rack::{buying::There, schedules::Scope as RackScope};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{
    Export, ExportError, config, csv,
    diagram::{self, DiagramOptions, Scope},
    document::{self, is_only_racks},
    floors::{self, FloorOptions},
    names::{self, line, plural},
    onesheet::{self, SheetOptions},
    pages::{self, Pages, PdfOptions},
    progress,
    racks::{self, ElevationOptions},
    services::{self, PlanOptions},
    sheet::{Page, Paper},
};

#[derive(Clone, Debug, PartialEq)]
pub struct PackageOptions {
    /// How the diagram is drawn, and whether any drawing says names or addresses. What its scope
    /// leaves out is in the lists all the same.
    pub diagram: DiagramOptions,
    /// Pixels to a unit of the drawing in the PNG.
    pub scale: f64,
    pub paper: Paper,
    /// Add a starter configuration for each device that takes one.
    pub configs: bool,
    /// What the lengths of cables are in.
    pub unit: LengthUnit,
    /// As in [`FloorOptions`].
    pub photos: Vec<Id>,
    /// Put this in as the editable project instead of a plain copy, so that a
    /// protected project stays protected.
    pub project: Option<Vec<u8>>,
    /// Say what things cost, in the list of parts and in the project's copy.
    pub buying: bool,
    /// What the install packet takes as there already.
    pub there: There,
}

impl Default for PackageOptions {
    fn default() -> Self {
        Self {
            diagram: DiagramOptions::default(),
            scale: 2.,
            paper: Paper::A4,
            configs: true,
            unit: LengthUnit::default(),
            photos: Vec::new(),
            project: None,
            buying: false,
            there: There::Nothing,
        }
    }
}

/// Packs files. Names use `/` between folders. No times are stored, so the same
/// files give the same bytes.
pub(crate) fn zip(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, ExportError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        // Pictures are compressed already.
        let stored = [".png", ".pdf", ".zip"].iter().any(|e| name.ends_with(e));
        let method = if stored { CompressionMethod::Stored } else { CompressionMethod::Deflated };
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o644);
        zip.start_file(name.as_str(), options).map_err(|_| ExportError::Package)?;
        zip.write_all(bytes).map_err(|_| ExportError::Package)?;
    }
    Ok(zip.finish().map_err(|_| ExportError::Package)?.into_inner())
}

/// Every finding as plain text, the most serious first.
fn validation(document: &Document) -> String {
    let mut findings = validate(document);
    let rank = |s: Severity| match s {
        Severity::Error => 0,
        Severity::Warning => 1,
        _ => 2,
    };
    findings.sort_by_key(|i| rank(i.severity()));
    let mut out = format!(
        "NexMap validation report\n{}\n\nDevices {}  Links {}  VLANs {}  Subnets {}  Racks {}\n{}\n\n",
        line(&document.project.name, 200),
        document.devices.len(),
        document.links.len(),
        document.vlans.len(),
        document.subnets.len(),
        document.racks.len(),
        plural(findings.len(), "finding"),
    );
    if findings.is_empty() {
        out += "Nothing to review.\n";
    }
    for i in findings {
        out +=
            &format!("[{}] {}\n", ["ERROR", "WARNING", "NOTE"][rank(i.severity())], line(&i.message, 1000));
    }
    out
}

/// The files that take long, for telling how far along it is. Configurations are the last step.
const STEPS: [&str; 5] =
    ["diagram.svg", "diagram.png", "diagram.pdf", "documentation.html", "racks/install-packet.pdf"];

/// Whether there is a diagram to hand over, and links to list. A design that is only
/// racks, or only what runs, has none.
pub fn has_diagram(document: &Document) -> bool {
    !is_only_racks(document) && (document.services.is_empty() || document.is_drawn())
}

/// Every file of a package but the configurations, in order. Whoever lists what is in one asks here,
/// so that nothing is packed without a word.
pub fn files(document: &Document, names: bool) -> Vec<&'static str> {
    let mut out = vec!["project.nexmap"];
    let has_diagram = has_diagram(document);
    if has_diagram {
        out.extend(["diagram.svg", "diagram.png", "diagram.pdf"]);
    }
    out.extend(["documentation.html", "documentation.md", "inventory.csv"]);
    if document.devices.iter().any(|d| !d.interfaces.is_empty()) {
        out.push("ports.csv");
    }
    if has_diagram {
        out.push("links.csv");
    }
    // It is nothing but names and addresses.
    if names && has_sheet(document) {
        out.push("sheet.pdf");
    }
    if !document.services.is_empty() {
        out.extend(["services.csv", "services.svg", "services.pdf"]);
    }
    if !document.floor_plans.is_empty() {
        out.push("floor-plans.pdf");
    }
    if !document.invariants.is_empty() || !document.custom_rules.is_empty() {
        out.push("rules.csv");
    }
    if !document.racks.is_empty() {
        out.extend(["racks/install-packet.pdf", "racks/elevation.svg", "racks/cables.csv"]);
        if document.racks.iter().any(|r| r.location_id.is_some()) {
            out.push("racks/rooms.csv");
        }
        out.extend(["racks/power-cords.csv", "racks/power-strips.csv", "racks/bill-of-materials.csv"]);
    }
    out.push("validation-report.txt");
    out
}

/// Whether there is a Sheet to hand over, where names may be said.
pub fn has_sheet(document: &Document) -> bool {
    !is_only_racks(document) && !document.devices.is_empty()
}

/// The whole project: the editable file, the diagram as SVG, PNG and PDF, the lists,
/// the documentation, and for racks their drawings and install packet.
pub fn handoff(document: &Document, options: &PackageOptions) -> Result<Export, ExportError> {
    let bare = (!options.buying).then(|| document.without_buying()).flatten();
    let document = bare.as_ref().unwrap_or(document);
    let diagram = &options.diagram;
    let page = Page { paper: options.paper, landscape: true };
    let all = RackScope::All;
    // A diagram without names does not say whose it is either, as when it is saved alone.
    let unsigned = (!diagram.labels && document.has_logo()).then(|| document.without_logo());
    let drawn = unsigned.as_ref().unwrap_or(document);
    let plan = PlanOptions {
        names: diagram.labels,
        addresses: diagram.addresses,
        paper: options.paper,
        date: diagram.date.clone(),
        author: diagram.author.clone(),
        ..PlanOptions::default()
    };
    let make = |name: &str| -> Result<Export, ExportError> {
        Ok(match name {
            "diagram.svg" => diagram::svg(drawn, diagram),
            "diagram.png" => diagram::png(drawn, diagram, options.scale)?,
            "diagram.pdf" => pages::pdf(drawn, diagram, &PdfOptions { page, pages: Pages::Auto }),
            "documentation.html" => document::html(document, diagram),
            "documentation.md" => document::markdown(document, diagram.stamp()),
            "inventory.csv" => csv::inventory(document, &Scope::Whole),
            "ports.csv" => csv::ports(document, &Scope::Whole),
            "links.csv" => csv::links(document, &Scope::Whole),
            "sheet.pdf" => {
                // On paper as large as it is laid out for, whatever the rest is printed on.
                let sheet = SheetOptions {
                    addresses: diagram.addresses,
                    date: diagram.date.clone(),
                    author: diagram.author.clone(),
                    ..SheetOptions::default()
                };
                onesheet::pdf(document, &sheet)
            }
            "services.csv" => services::table(document),
            "services.svg" => services::svg(document, &plan),
            "services.pdf" => services::pdf(document, &plan),
            "floor-plans.pdf" => {
                let floors = FloorOptions {
                    paper: options.paper,
                    unit: options.unit,
                    names: diagram.labels,
                    photos: options.photos.clone(),
                    date: diagram.date.clone(),
                    author: diagram.author.clone(),
                    ..FloorOptions::default()
                };
                floors::pdf(drawn, &floors)
            }
            "rules.csv" => csv::rules(document),
            "racks/install-packet.pdf" => racks::install_packet(
                document,
                all,
                options.paper,
                diagram.stamp(),
                &options.there,
                options.unit,
            ),
            "racks/elevation.svg" => {
                let racks = ElevationOptions {
                    names: diagram.labels,
                    unit: options.unit,
                    author: diagram.author.clone(),
                    ..Default::default()
                };
                racks::elevation_svg(document, all, &racks)
            }
            "racks/cables.csv" => csv::cable_schedule(document, all, options.unit),
            "racks/rooms.csv" => csv::areas(document),
            "racks/power-cords.csv" => csv::power_cords(document, all),
            "racks/power-strips.csv" => csv::power_sources(document, all),
            "racks/bill-of-materials.csv" => csv::bill_of_materials(document, all, options.unit),
            _ => return Err(ExportError::Package),
        })
    };
    let mut packed: Vec<(String, Vec<u8>)> = Vec::new();
    let mut notes = Vec::new();
    // A picture too large for this computer should not cost the rest of the package.
    let mut missing = None;
    // The drawings are most of the work: the PNG alone is about half.
    let mut parts = progress::stage(STEPS.len() + 1);
    for name in files(document, diagram.labels) {
        if STEPS.contains(&name) {
            parts.next();
        }
        progress::check();
        let bytes = match (name, &options.project) {
            ("project.nexmap", Some(bytes)) => bytes.clone(),
            ("project.nexmap", None) => {
                nexmap_model::to_json(document).map_err(|_| ExportError::Package)?.into_bytes()
            }
            ("validation-report.txt", _) => validation(document).into_bytes(),
            _ => match make(name) {
                Ok(export) => {
                    notes.extend(export.notes);
                    export.bytes
                }
                Err(error) if name == "diagram.png" => {
                    missing = Some(error);
                    continue;
                }
                Err(error) => return Err(error),
            },
        };
        packed.push((name.to_owned(), bytes));
    }
    parts.next();
    if options.configs {
        let configs = config::Configs::new(document);
        let mut used = config::UsedNames::default();
        let supported = |d: &&nexmap_model::Device| {
            config::is_configurable(d) && !matches!(config::default_syntax(d).1, config::Fit::Unsupported(_))
        };
        for device in document.devices.iter().filter(supported) {
            progress::check();
            let config = configs.build(device, None);
            packed.push((format!("configs/{}", used.unique(config.file_name)), config.text.into_bytes()));
        }
    }
    if let Some(error) = missing {
        notes.push(format!("diagram.png is not in the package. {error}"));
    }
    // The same thing said for two drawings is said once.
    let mut said = std::collections::HashSet::new();
    notes.retain(|n| said.insert(n.clone()));
    Ok(Export {
        file_name: names::file_name(&format!("{} handoff", document.project.name), "zip"),
        media_type: "application/zip",
        bytes: zip(&packed)?,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use std::{collections::HashSet, io::Read};

    use super::*;
    use crate::testing::office;

    fn open(export: &Export) -> Vec<(String, Vec<u8>)> {
        let mut zip = zip::ZipArchive::new(Cursor::new(&export.bytes)).unwrap();
        (0..zip.len())
            .map(|i| {
                let mut file = zip.by_index(i).unwrap();
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).unwrap();
                (file.name().unwrap().into_owned(), bytes)
            })
            .collect()
    }

    /// What draws the diagram shows the addresses, or does not, in every format.
    #[test]
    fn addresses_are_on_every_drawing_or_on_none() {
        let mut d = office();
        d.devices.update("core-01", |d| d.management_ip = Some("192.0.2.77".into()));
        // In a drawing, not in the lists and details beside it.
        let on = |svg: &str| svg.contains(">192.0.2.77</text>");
        for addresses in [true, false] {
            let diagram = DiagramOptions { addresses, ..Default::default() };
            let html = |export: Export| String::from_utf8(export.bytes).unwrap();
            assert_eq!(on(&html(crate::viewer::html(&d, &diagram))), addresses);
            assert_eq!(on(&html(document::html(&d, &diagram))), addresses);
            for pages in [Pages::One, Pages::Sheets, Pages::Areas] {
                let page = Page { landscape: true, ..Default::default() };
                let built = pages::build(&d, &diagram, &PdfOptions { page, pages }).pages;
                let drawn = built.iter().any(|p| on(&crate::svg::write(p, crate::svg::Fonts::Named)));
                assert_eq!(drawn, addresses, "{pages:?}");
            }
            let options = PackageOptions { diagram, scale: 0.25, configs: false, ..Default::default() };
            let files = open(&handoff(&d, &options).unwrap());
            for name in ["diagram.svg", "documentation.html"] {
                let file = files.iter().find(|f| f.0 == name).unwrap();
                assert_eq!(on(&String::from_utf8_lossy(&file.1)), addresses, "{name}");
            }
        }
    }

    #[test]
    fn the_lists_of_a_package_have_all_whatever_the_diagram_leaves_out() {
        let d = office();
        let mut options = PackageOptions { scale: 0.25, ..Default::default() };
        options.diagram.scope = Scope::Only(HashSet::from(["fw-01".into()]));
        let files = open(&handoff(&d, &options).unwrap());
        let get =
            |name: &str| files.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("{name}")).1.clone();
        let loaded = nexmap_model::load(&get("project.nexmap"));
        assert_eq!(loaded.map(|l| l.document).ok().as_ref(), Some(&d.without_buying().unwrap()));
        let diagram = String::from_utf8(get("diagram.svg")).unwrap();
        assert!(diagram.contains("fw-01") && !diagram.contains("core-02"));
        for name in ["documentation.html", "documentation.md", "inventory.csv"] {
            let text = String::from_utf8(get(name)).unwrap();
            assert!(text.contains("wh-sw") && text.contains("core-02"), "{name}");
        }
        assert!(get("diagram.png").starts_with(b"\x89PNG") && get("diagram.pdf").starts_with(b"%PDF"));
        assert!(get("racks/install-packet.pdf").starts_with(b"%PDF"));
        assert!(String::from_utf8(get("configs/core-01.cfg")).unwrap().contains("hostname core-01"));
        assert!(String::from_utf8(get("validation-report.txt")).unwrap().contains("[WARNING]"));
        assert!(files.iter().all(|f| !f.0.contains("..") && !f.0.starts_with('/')));
    }

    #[test]
    fn prices_stock_and_buying_notes_go_along_only_where_they_are_asked_for() {
        let mut d = office();
        assert!(d.priced() > 0);
        let own = nexmap_rack::buying::add_line(&mut d, "Cage nuts, M6");
        let say = |p: &mut nexmap_model::Purchase| {
            (p.have, p.spare, p.note) = (Some(15.), Some(3.), Some("Lies in the van".into()));
        };
        d.purchases.update(own.as_str(), |p| {
            say(p);
            p.quantity = Some(40.);
        });
        let mut stock = nexmap_model::Purchase::new();
        say(&mut stock);
        stock.model = Some("In a box".into());
        d.purchases.insert(stock);
        let with = |buying: bool| {
            let options = PackageOptions { scale: 0.1, buying, ..Default::default() };
            let files = open(&handoff(&d, &options).unwrap());
            let texts = files.iter().filter(|f| !f.0.ends_with(".png") && !f.0.ends_with(".pdf"));
            let texts: Vec<_> =
                texts.map(|f| (f.0.clone(), String::from_utf8_lossy(&f.1).into_owned())).collect();
            let telling = |words: &'static str| {
                texts.iter().filter(|f| f.1.contains(words)).map(|f| f.0.clone()).collect::<Vec<_>>()
            };
            let secret = ["priceUsd", "price_usd", "Lies in the van", "\"have\"", "In a box"];
            (secret.into_iter().flat_map(telling).collect::<Vec<_>>(), telling("Cage nuts"))
        };
        let (told, own) = with(false);
        assert_eq!(told, [""; 0]);
        let list = |all: &[String]| all.iter().any(|name| name.ends_with("bill-of-materials.csv"));
        assert!(list(&own) && own.contains(&"project.nexmap".into()), "what somebody added stays: {own:?}");
        let (told, _) = with(true);
        assert!(list(&told) && told.contains(&"project.nexmap".into()), "{told:?}");
    }

    #[test]
    fn a_protected_project_stays_protected() {
        let options = PackageOptions { scale: 0.1, project: Some(b"sealed".to_vec()), ..Default::default() };
        let files = open(&handoff(&Document::new("x"), &options).unwrap());
        assert_eq!(files[0], ("project.nexmap".into(), b"sealed".to_vec()));
        assert!(!files.iter().any(|f| f.0.starts_with("racks/") || f.0 == "rules.csv"));
    }

    #[test]
    fn a_design_that_is_only_racks_comes_without_an_empty_diagram() {
        let design = nexmap_rack::rooms::ROOMS[0].document(Default::default());
        let made = handoff(&design, &PackageOptions::default()).unwrap();
        let text = String::from_utf8_lossy(&made.bytes).into_owned();
        assert!(!text.contains("diagram.svg") && !text.contains("links.csv"));
        assert!(text.contains("racks/install-packet.pdf") && text.contains("documentation.html"));
        let page = document::html(&design, &DiagramOptions::default());
        let page = String::from_utf8_lossy(&page.bytes).into_owned();
        assert!(page.contains("Rack documentation") && page.contains("aria-label=\"Rack drawing\""));
        assert!(!page.contains("Topology score") && !page.contains("Network</h"));
        let both = nexmap_rack::rooms::Ready::Room(&nexmap_rack::rooms::ROOMS[0]);
        let both = both.on_both_sides(Default::default()).unwrap();
        assert!(!is_only_racks(&both));
    }
}
