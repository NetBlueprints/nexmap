//! Labels for cables, devices and patch-panel ports, on sheets or tape.

mod content;
mod layout;
mod stock;

use nexmap_model::{Document, Id, Rect};
use std::collections::HashSet;

use crate::{Export, draw::Drawing, names, pdf, progress, raster, svg, svg::Fonts};

pub use content::{Fields, Kind, Label, LabelLine, labels};
pub use layout::{Job, JobOptions, Style, TapeLength};
pub use stock::{CustomSheet, Sheet, SheetSize, Stock, Tape, sheets, tapes};

/// What part of the project to label.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LabelScope {
    /// Everything that is in a rack.
    #[default]
    All,
    Rack(Id),
    /// The racks of one area, or those that have none.
    Area(Option<Id>),
    Devices(HashSet<Id>),
}

/// Every page as a PDF at its true size. Print it at 100%, not "fit to page".
/// `None` when there is nothing to label.
pub fn pdf(document: &Document, job: &Job) -> Option<Export> {
    if job.pages == 0 {
        return None;
    }
    let mut halves = progress::stage(2);
    halves.next();
    let mut parts = progress::stage(job.pages);
    let pages: Vec<Drawing> = (0..job.pages)
        .map(|i| {
            parts.next();
            job.page(i)
        })
        .collect();
    drop(parts);
    halves.next();
    let mut notes = vec!["Print at 100%, not “fit to page”, or the labels will not line up.".to_owned()];
    notes.extend(job.notes());
    Some(Export {
        file_name: names::file_name(&format!("{} labels", document.project.name), "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title: "Labels", true_size: true }),
        notes,
    })
}

/// One page as SVG in millimetres, for a preview.
pub fn page_svg(job: &Job, page: usize) -> String {
    svg::write(&job.page(page), Fonts::Named)
}

/// One page as a PNG, `dots` to the inch.
pub fn page_png(job: &Job, page: usize, dots: f64) -> Result<Vec<u8>, crate::ExportError> {
    Ok(raster::png(&job.page(page), dots / 25.4)?.0)
}

pub(crate) fn millimetres(width: f64, height: f64) -> Drawing {
    Drawing {
        unit: crate::draw::Unit::Millimetre,
        view: Rect { x: 0., y: 0., width, height },
        ground: Some(crate::colour::WHITE),
        title: "Labels".into(),
        ..Drawing::default()
    }
}
