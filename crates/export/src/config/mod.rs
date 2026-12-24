//! Starter configurations for switches, routers, firewalls and servers.
//!
//! They hold what the design records and nothing else. What is missing becomes a
//! TODO comment, and the same list comes back beside the text.

mod cli;
mod facts;
mod junos;
mod netplan;
mod routeros;
mod sanitise;
mod syntax;
mod vlans;
mod writer;

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, Document, Id};

use crate::{Export, ExportError, names, package, progress};

pub use facts::Configs;
pub use syntax::{Fit, Syntax, default_syntax, is_configurable};
pub use writer::ConfigTodo;

/// A device's configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceConfig {
    pub syntax: Syntax,
    pub file_name: String,
    pub text: String,
    pub todos: Vec<ConfigTodo>,
}

impl Configs<'_> {
    /// Writes one device's configuration. `chosen` is the person's own pick of
    /// syntax, which silences the note about guessing.
    pub fn build(&self, device: &Device, chosen: Option<Syntax>) -> DeviceConfig {
        let (default, fit) = default_syntax(device);
        let syntax = chosen.unwrap_or(default);
        let header = writer::Header {
            syntax: syntax.label(),
            caution: if chosen.is_some() { None } else { fit.reason() },
        };
        // The facts borrow from the design, so take the design's own copy.
        let device = self.document.devices.get(device.id.as_str());
        let Some(device) = device else {
            return DeviceConfig {
                syntax,
                file_name: names::file_name("device", syntax.extension()),
                text: String::new(),
                todos: Vec::new(),
            };
        };
        let facts = self.facts(device);
        let w = match syntax {
            Syntax::CiscoIos => cli::generate(&facts, cli::Dialect::Ios, &header),
            Syntax::AristaEos => cli::generate(&facts, cli::Dialect::Eos, &header),
            Syntax::ArubaCx => cli::generate(&facts, cli::Dialect::Cx, &header),
            Syntax::Junos => junos::generate(&facts, &header),
            Syntax::RouterOs => routeros::generate(&facts, &header),
            Syntax::Netplan => netplan::generate(&facts, &header),
        };
        let (text, todos) = w.finish();
        let file_name = names::file_name(&sanitise::file_stem(&device.name), syntax.extension());
        DeviceConfig { syntax, file_name, text, todos }
    }
}

/// One device's configuration. Use [`Configs`] for many.
pub fn device_config(document: &Document, device: &Device, chosen: Option<Syntax>) -> DeviceConfig {
    Configs::new(document).build(device, chosen)
}

/// Every configuration in one ZIP. Devices whose vendor has no matching syntax are
/// left out, unless one is picked for them in `chosen`.
pub fn all_configs(document: &Document, chosen: &HashMap<Id, Syntax>) -> Result<Export, ExportError> {
    let configs = Configs::new(document);
    let mut used = UsedNames::default();
    let mut files = Vec::new();
    let mut skipped = 0;
    let mut parts = progress::stage(document.devices.len());
    for device in document.devices.iter().filter(|d| is_configurable(d)) {
        parts.next();
        let pick = chosen.get(&device.id).copied();
        if pick.is_none() && matches!(default_syntax(device).1, Fit::Unsupported(_)) {
            skipped += 1;
            continue;
        }
        let config = configs.build(device, pick);
        files.push((used.unique(config.file_name), config.text.into_bytes()));
    }
    let mut notes = Vec::new();
    if skipped > 0 {
        let count = names::plural_as(skipped, "device was", "devices were");
        notes.push(format!(
            "{count} left out, as NexMap has no syntax for the vendor. Pick one to include them."
        ));
    }
    Ok(Export {
        file_name: names::file_name(&format!("{} configs", document.project.name), "zip"),
        media_type: "application/zip",
        bytes: package::zip(&files)?,
        notes,
    })
}

/// The names given out in one archive.
#[derive(Default)]
pub(crate) struct UsedNames {
    used: HashSet<String>,
    /// The next number to try after a name, so that thousands of devices with one
    /// name do not each count up from two.
    next: HashMap<String, usize>,
    #[cfg(test)]
    tried: usize,
}

impl UsedNames {
    /// Gives each file its own name, ignoring case as most desktops do.
    pub fn unique(&mut self, name: String) -> String {
        let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
        let next = self.next.entry(name.to_lowercase()).or_insert(1);
        let mut out = name.clone();
        loop {
            #[cfg(test)]
            {
                self.tried += 1;
            }
            if *next > 1 {
                out = format!("{stem}-{next}.{ext}");
            }
            *next += 1;
            if self.used.insert(out.to_lowercase()) {
                return out;
            }
        }
    }
}

#[cfg(test)]
mod tests;
