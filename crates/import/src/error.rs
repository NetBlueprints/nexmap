use crate::{limits, text::thousands};

/// Why a file or some text could not be read. Every message can be shown as it is.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("There is nothing in this file.")]
    Empty,
    #[error("This is {megabytes} MB. Imports can be up to {} MB, so try a smaller piece.", limits::MAX_INPUT_BYTES / MB)]
    TooLarge { megabytes: usize },
    #[error(
        "NexMap does not recognise this file. It reads CSV, .xlsx, .vsdx, draw.io, GraphML, Nmap, NetBox and JSON files, pictures, and output from switches and routers."
    )]
    Unrecognised,
    #[error(
        "NexMap looked for neighbours, ARP and MAC tables, interface status, addresses, VLANs, inventory and configuration, and found none."
    )]
    NoCommandOutput,
    #[error("The table has no headings, so there is nothing to match its columns to.")]
    NoHeadings,

    #[error("Part of the file is not valid XML.")]
    BadXml,
    #[error("The file declares its own document type, which NexMap does not read.")]
    DocumentType,
    #[error("The file is nested more than {limit} levels deep, which is too deep to import.")]
    TooDeep { limit: usize },
    #[error("The file has more than {} elements, which is too many to import.", thousands(*limit))]
    TooManyElements { limit: usize },
    #[error("This is not {expected}.")]
    WrongKind { expected: &'static str },

    #[error("The file is damaged or is not a ZIP archive.")]
    BadArchive,
    #[error("The file holds more than {} parts, which is too many to import.", thousands(*limit))]
    TooManyParts { limit: usize },
    #[error(
        "The file unpacks to more than {megabytes} MB, far more than a drawing or a list should, so it was not read."
    )]
    UnpacksTooBig { megabytes: u64 },
    #[error("The file is protected by a password. Save a copy without one and import that.")]
    Encrypted,
    #[error("The file is packed in a way NexMap cannot read.")]
    UnknownCompression,
    #[error(
        "This is an older .vsd drawing or a password-protected one. In Visio, save it as an unprotected .vsdx and import that."
    )]
    OldVisio,
    #[error("This drawing has no pages in it.")]
    NoVisioPages,
    #[error(
        "This is an older .xls workbook or one with a password. Save it as CSV in Excel, or copy the cells and paste them here."
    )]
    OldWorkbook,
    #[error(
        "NexMap finds no drawing and no table in this file. If it is a spreadsheet, save it as CSV, or copy the cells and paste them here."
    )]
    NothingToRead,

    #[error("The file is not valid JSON, or is nested too deeply to be a list of devices.")]
    BadJson,
    #[error("The file has no \"{list}\" list, so there is nothing to import.")]
    NoList { list: &'static str },
    #[error("Line {line} of this file is not valid YAML, so it was not read. Check the spaces at its start.")]
    BadYaml { line: usize },
    #[error("This is {megabytes} MB. A Compose file can be up to {} MB.", limits::MAX_COMPOSE_BYTES / MB)]
    ComposeTooLarge { megabytes: usize },
    #[error("There are no services in this file. A Compose file lists them under \"services:\".")]
    NoServices,
    #[error("This file has more than {} services, which is too many to import.", thousands(*limit))]
    TooManyServices { limit: usize },
    #[error(transparent)]
    Picture(#[from] nexmap_picture::PictureError),
    #[error("This is a NexMap project. Open it instead of importing it.")]
    IsProject,
    #[error(
        "This project was made with the NexMap web app. Projects from the web app and from NexMap for the desktop do not work with each other."
    )]
    IsWebProject,
}

const MB: usize = 1024 * 1024;
