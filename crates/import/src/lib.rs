//! Reading other formats and command output into a design.
//!
//! [`read`] works out what a file is and returns a [`Preview`]: everything that
//! would be added or changed, and what was left out and why. The person can turn
//! changes on and off, match columns, pick pages and say which device is which.
//! [`Preview::apply`] then makes the edits, and until then nothing has happened.
//!
//! Every byte is treated as hostile. Sizes, counts and depths are capped by
//! [`limits`], nothing is ever fetched, and passwords in device configurations
//! are dropped as they are read.

mod archive;
mod cli;
mod compose;
mod csv;
mod error;
mod graph;
mod json;
mod kinds;
pub mod limits;
mod merge;
mod names;
mod preview;
mod services;
mod text;
mod visio;
mod xlsx;
mod xml;

use nexmap_model::Document;

pub use cli::{Command, NAMELESS};
pub use compose::{
    Compose, ComposeNeed, ComposePort, ComposeService, Mounted, There, looks_like_compose, read_compose,
};
pub use csv::{Field, Table, TableKind};
pub use error::ImportError;
pub use graph::Graph;
pub use kinds::MAKERS;
pub use merge::{Match, MatchedBy, Output, PastedDevice, Target};
pub use nexmap_picture::{Picture, is_picture};
pub use preview::{
    Applied, Change, DeviceValue, Edit, Group, LinkValues, PortValues, Preview, ServiceValue, Source, Totals,
    Withheld,
};
pub use services::{Asked, Choices, Meant, Offer, Question, find_services, machine_type};
pub use visio::{Drawing, Page, Shape, ShapeRole, StencilChoice, StencilUse};

/// A kind of file or text that can be imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Table,
    Visio,
    DrawIo,
    GraphMl,
    Nmap,
    NetBox,
    Topology,
    CommandOutput,
}

impl Format {
    /// What to call it on screen.
    pub fn label(self) -> &'static str {
        match self {
            Self::Table => "Table",
            Self::Visio => "Visio drawing",
            Self::DrawIo => "draw.io diagram",
            Self::GraphMl => "GraphML file",
            Self::Nmap => "Nmap scan",
            Self::NetBox => "NetBox export",
            Self::Topology => "Topology JSON",
            Self::CommandOutput => "Command output",
        }
    }
}

/// Reads a file. Its contents decide what it is; the name only settles doubts.
pub fn read(bytes: &[u8], file_name: Option<&str>, document: &Document) -> Result<Preview, ImportError> {
    check_size(bytes.len())?;
    let extension = file_name.and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
    let extension = extension.as_deref().unwrap_or_default();
    // The older binary formats, which are also the wrapper of a password-protected file.
    if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Err(match extension {
            "" | "vsd" | "vsdx" | "vsdm" | "vst" | "vss" => ImportError::OldVisio,
            "xls" | "xlsx" | "xlsm" | "xlsb" | "xlt" => ImportError::OldWorkbook,
            _ => ImportError::NothingToRead,
        });
    }
    if bytes.starts_with(b"PK") {
        let archive = archive::Archive::open(bytes, archive::Budget::default())?;
        let (format, source) = if xlsx::is_workbook(&archive) {
            (Format::Table, Source::Table(xlsx::read(archive)?))
        } else if visio::is_drawing(&archive) {
            (Format::Visio, Source::Drawing(visio::read(archive)?))
        } else {
            return Err(ImportError::NothingToRead);
        };
        return Ok(Preview::new(format, source, document));
    }
    read_decoded(&text::decode(bytes), extension, document)
}

/// Reads pasted text: a table, command output, or any of the text formats.
pub fn read_text(text: &str, document: &Document) -> Result<Preview, ImportError> {
    check_size(text.len())?;
    read_decoded(text, "", document)
}

/// The commands whose output is in `text`, for a "Found: …" line while pasting.
/// Only the first part of a long text is looked at.
pub fn detect_commands(text: &str) -> Vec<Command> {
    merge::detect(text)
}

/// Reads a PNG, JPG, WebP, GIF or SVG picture, or a bitmap that was copied.
pub fn read_picture(bytes: &[u8]) -> Result<Picture, ImportError> {
    // A copied screen is large as it is not packed. Its pixels are counted instead.
    if !nexmap_picture::bitmap::is_bitmap(bytes) {
        check_size(bytes.len())?;
    }
    Ok(nexmap_picture::read(bytes)?)
}

/// What a file is that is no project, as far as its contents say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// It can be imported. "a draw.io diagram"
    Importable(&'static str),
    /// NexMap has no use for it. "a PDF", or nothing when nobody can say.
    Other(Option<&'static str>),
}

/// Looks at the beginning of a file, and reads it only where that says too little.
pub fn file_kind(bytes: &[u8], file_name: &str) -> FileKind {
    if is_picture(bytes) {
        return FileKind::Importable("a picture");
    }
    if let Ok(preview) = read(bytes, Some(file_name), &Document::new("")) {
        return FileKind::Importable(match preview.format {
            Format::Table => "a table",
            Format::Visio => "a Visio drawing",
            Format::DrawIo => "a draw.io diagram",
            Format::GraphMl => "a GraphML file",
            Format::Nmap => "an Nmap scan",
            Format::NetBox => "an export of NetBox",
            Format::Topology => "a list of devices",
            Format::CommandOutput => "what a switch or router has answered",
        });
    }
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    if looks_like_compose(&String::from_utf8_lossy(&bytes[..bytes.len().min(limits::MAX_COMPOSE_BYTES)])) {
        return FileKind::Other(Some("a Compose file"));
    }
    let extension = file_name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    FileKind::Other(match () {
        () if bytes.starts_with(b"%PDF") => Some("a PDF"),
        () if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) => Some("an older Office file"),
        () if matches!(extension.as_str(), "docx" | "odt") => Some("a text document"),
        () if matches!(extension.as_str(), "pptx" | "odp") => Some("a presentation"),
        () if bytes.starts_with(b"PK") || bytes.starts_with(&[0x1f, 0x8b]) => Some("a packed file"),
        () if bytes.starts_with(b"\x7fELF") || bytes.starts_with(b"MZ") => Some("a program"),
        () if bytes.is_empty() => Some("an empty file"),
        () if text.trim_start().starts_with('<') => Some("a web page or an XML file"),
        () if !text.contains(['\0', '\u{fffd}']) && !text.trim_start().starts_with('{') => Some("a text"),
        () => None,
    })
}

fn check_size(bytes: usize) -> Result<(), ImportError> {
    if bytes > limits::MAX_INPUT_BYTES {
        return Err(ImportError::TooLarge { megabytes: bytes.div_ceil(1024 * 1024) });
    }
    Ok(())
}

fn read_decoded(text: &str, extension: &str, document: &Document) -> Result<Preview, ImportError> {
    let start = text.trim_start_matches('\u{feff}').trim_start();
    let (format, source) = if start.is_empty() {
        return Err(ImportError::Empty);
    } else if start.starts_with('<') {
        read_xml(start)?
    } else if start.starts_with('{') || (extension == "json" && !start.starts_with('<')) {
        let (kind, source) = json::read(start)?;
        let format = match kind {
            json::JsonKind::Netbox => Format::NetBox,
            json::JsonKind::Topology => Format::Topology,
        };
        (format, source)
    } else if matches!(extension, "csv" | "tsv") {
        (Format::Table, Source::Table(Table::read(start)?))
    } else {
        // Tables are tried second: a line of a configuration may well hold a comma.
        match merge::read(start) {
            Ok(output) => (Format::CommandOutput, Source::Output(output)),
            Err(_)
                if matches!(extension, "txt" | "log" | "cfg" | "conf") && !csv::looks_like_table(start) =>
            {
                return Err(ImportError::NoCommandOutput);
            }
            Err(_) if csv::looks_like_table(start) => (Format::Table, Source::Table(known_table(start)?)),
            Err(_) => return Err(ImportError::Unrecognised),
        }
    };
    Ok(Preview::new(format, source, document))
}

/// A table whose headings make sense, so that prose with a comma is not one.
fn known_table(text: &str) -> Result<Table, ImportError> {
    let table = Table::read(text)?;
    if table.missing_column().is_some() { Err(ImportError::Unrecognised) } else { Ok(table) }
}

fn read_xml(text: &str) -> Result<(Format, Source), ImportError> {
    // The root element says what the file is, whatever it is called.
    let (format, graph) = match xml::root_name(text)?.as_str() {
        "graphml" => (Format::GraphMl, graph::read_graphml(text)?),
        "nmaprun" => (Format::Nmap, graph::read_nmap(text)?),
        "mxfile" | "mxGraphModel" => (Format::DrawIo, graph::read_drawio(text)?),
        _ => return Err(ImportError::Unrecognised),
    };
    Ok((format, Source::Graph(graph)))
}
