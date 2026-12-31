//! The makers and models that NexMap itself offers. Whoever has one of them tells nobody anything
//! by its name, so they are what a safe copy keeps of the words about gear.

use std::{
    collections::HashSet,
    sync::{Arc, LazyLock},
};

use nexmap_import::MAKERS;
use nexmap_rack::models::MODELS;

use crate::editor::HARDWARE;

static KNOWN: LazyLock<Arc<HashSet<String>>> = LazyLock::new(|| {
    let offered = HARDWARE.iter();
    let together = offered.clone().map(|h| format!("{} {}", h.vendor, h.model));
    let names = offered.flat_map(|h| [h.vendor, h.model]).chain(MAKERS).chain(MODELS.iter().map(|m| m.name));
    Arc::new(names.map(str::to_owned).chain(together).map(|name| name.to_lowercase()).collect())
});

/// Their names in small letters.
pub fn makers_and_models() -> Arc<HashSet<String>> {
    KNOWN.clone()
}
