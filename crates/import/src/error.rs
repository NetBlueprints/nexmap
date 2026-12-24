use crate::{limits, text::thousands};

/// Why a file or some text could not be read. Every message can be shown as it is.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("There is nothing in this file.")]
    Empty,
    #[error("This is {megabytes} MB. Imports can be up to {} MB, so try a smaller piece.", limits::MAX_INPUT_BYTES / MB)]
    TooLarge { megabytes: usize },
    #[error(
        "NexMap does not recognise this file. It reads CSV, .vsdx, draw.io, GraphML, Nmap, NetBox and JSON files, pictures, and output from switches and routers."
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
    #[error("The file holds more than {} parts, which is too many for a drawing.", thousands(*limit))]
    TooManyParts { limit: usize },
    #[error(
        "The file unpacks to more than {megabytes} MB, far more than a drawing should, so it was not read."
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
    #[error("This file has no Visio pages in it.")]
    NoVisioPages,

    #[error("The file is not valid JSON, or is nested too deeply to be a list of devices.")]
    BadJson,
    #[error("The file has no \"{list}\" list, so there is nothing to import.")]
    NoList { list: &'static str },
    #[error("This is not a picture NexMap can use. It takes PNG, JPG, WebP, GIF and SVG.")]
    NotAPicture,
    #[error("The picture is damaged, so it could not be read.")]
    BadPicture,
    #[error(
        "This picture is {width} by {height} pixels, which is too large to open here. Make it smaller first."
    )]
    PictureTooLarge { width: u32, height: u32 },
    #[error("This is a NexMap project. Open it instead of importing it.")]
    IsProject,
}

const MB: usize = 1024 * 1024;
