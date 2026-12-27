//! Projects on disk: the user's files, and a catalogue that organises them.
//!
//! The `.nexmap` file is the truth for a design. The catalogue holds what
//! surrounds it: folders, tags, tasks, versions, drafts and the search index.
//! Losing the catalogue never loses a design.
//!
//! Every call blocks. [`Library`] is `Send`, so keep it on a background thread.

mod ahead;
#[cfg(test)]
mod corpus;
mod design;
mod error;
mod files;
mod later;
mod library;
mod origin;
mod retention;
mod scan;
mod schema;
mod seal;
mod search;
mod session;
mod shared;
mod sides;
mod tasks;
#[cfg(test)]
mod tests;
mod types;
mod vault;
mod versions;
mod watch;

pub use ahead::{Ahead, Fault, Faults, Warranty};
pub use error::{Error, Result};
pub use files::MAX_FILE_BYTES;
pub use later::PutAway;
pub use library::{Counted, Library, Places, Uncounted, documents};
pub use origin::check_replaceable;
pub use retention::{MAX_AUTOMATIC, MAX_NAMED};
pub use session::{OpenProject, read_file, read_own_file};
pub use shared::{Brought, Home};
pub use types::*;
pub use vault::{MIN_PASSWORD, marked};
pub use watch::{Lost, Sight, Subject, Turn, Watch};

use time::OffsetDateTime;

pub(crate) fn now() -> Millis {
    (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as Millis
}
