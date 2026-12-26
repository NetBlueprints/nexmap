//! New versions of NexMap: finding out about them, fetching one safely, and putting it
//! in place of this one. Nothing here runs unless the app is asked to, and the app only
//! asks once the person has agreed.
//!
//! What is known about the newest version is one small file on the release page, with a
//! signature over its exact bytes. The signature is checked before the file is read, and
//! the file says how long each download is and what it must hash to.

#[cfg(target_os = "linux")]
pub mod admin;
mod error;
mod fetch;
pub mod install;
mod key;
mod manifest;
pub mod notes;
pub mod publish;
pub mod starts;

pub use error::Error;
pub use fetch::{Client, Found};
pub use install::Install;
pub use key::{PublicKey, SigningKey};
pub use manifest::{Asset, FORMAT, Kind, Manifest, Note, Signed};
pub use semver::Version;

/// The public keys a new version may be signed with, in base64.
///
/// The first signs releases. The second is a spare, kept away from the first, so that
/// people can still be reached if the first is lost. While the list is empty the app says
/// that it cannot look for new versions, and a release is refused.
///
/// To change keys, add the new one beside the old one and release that. Later releases
/// can then be signed with the new key, and the old one removed after a while.
pub const PUBLIC_KEYS: &[&str] =
    &["sd6RYDzFeLr7tySmBanUdIzovktbUWJ4vXPIP4CFEQ4=", "brmsQi7CPTb18AAZkicodKRIBDLZvcH8Pnt4cOHIqmI="];

/// Where people get NexMap by hand.
pub const DOWNLOADS: &str = "https://github.com/NetBlueprints/nexmap/releases/latest";

/// The project's own pages. Notes may link here and nowhere else.
pub const REPOSITORY: &str = "https://github.com/NetBlueprints/nexmap";
