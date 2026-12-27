//! What people are doing, in a few words, by what they use, and what they miss without it.

use nexmap_model::{Document, Need, Target, TargetKind};
use nexmap_services::{Group, find};

use super::{Kind, Net};

/// What one does with a kind of service, after "is" or "are", and what is missed without it,
/// after "cannot".
fn with(kind: Option<&str>, group: Option<&str>) -> Option<(&'static str, &'static str)> {
    let known = kind.and_then(find);
    let group = known.map(|k| k.group).or_else(|| Group::find(group?))?;
    Some(match (kind.unwrap_or_default(), group) {
        ("jellyfin" | "plex" | "emby", _) => ("watching a film", "watch the film"),
        ("audiobookshelf" | "navidrome" | "music-assistant", _) => ("listening to something", "listen on"),
        (_, Group::Media) => ("watching something", "watch it"),
        ("immich" | "photoprism", _) => ("sorting photos", "get at the photos"),
        ("zoom" | "microsoft-teams" | "jitsi-meet", _) => ("on a video call", "hear the others"),
        ("windows-print-server" | "cups" | "papercut" | "print-server", _) => ("printing", "print"),
        (_, Group::Voice) => ("on the phone", "phone anybody"),
        (_, Group::Messaging) => ("writing messages", "read or write messages"),
        (_, Group::Files | Group::Storage) => ("working on files", "get at the files"),
        (_, Group::Home) => ("dimming the lights", "switch the lights"),
        (_, Group::Games) => ("playing", "play"),
        (_, Group::Monitoring) => ("looking at charts", "see how things are"),
        (_, Group::Development) => ("writing code", "get at the code"),
        (_, Group::Network) => ("working from elsewhere", "get in from outside"),
        _ => return None,
    })
}

impl Net {
    fn words(&self, document: &Document, target: &Target) -> Option<(String, String)> {
        if target.kind == TargetKind::Internet {
            return Some(("on the internet".into(), "reach the internet".into()));
        }
        if let Some(service) = target.service_id().and_then(|id| document.services.get(id.as_str())) {
            return Some(match with(service.kind.as_deref(), service.group.as_deref()) {
                Some((busy, lost)) => (busy.into(), lost.into()),
                None => (format!("working with {}", service.name), format!("work with {}", service.name)),
            });
        }
        let device = target.device_id().and_then(|id| document.devices.get(id.as_str()))?;
        Some((format!("using {}", device.name), format!("use {}", device.name)))
    }

    /// Says what everybody is doing: the first thing they need, as that is what comes to mind.
    pub(super) fn busy(&mut self, document: &Document) {
        for i in 0..self.people.len() {
            let Some(own) = document.people.get(self.people[i].id.as_str()) else { continue };
            let first = own.needs.iter().filter(|n: &&Need| !n.is_optional()).find_map(|n| n.any_of.first());
            let words = first.and_then(|t| self.words(document, t)).map(|w| w.0);
            // A team is one and many at once, so it is said without a verb.
            let be = if self.people[i].size > 1 { ":" } else { " is" };
            self.people[i].content = format!("{be} {}", words.as_deref().unwrap_or("here"));
        }
    }

    /// What somebody says who cannot go on, after the name: by what they miss.
    pub fn lost(&self, document: &Document, missed: Option<usize>) -> String {
        let target = missed.and_then(|n| {
            let node = self.nodes.get(n)?;
            match &node.kind {
                Kind::Service(i) => Some(Target::service(self.services.get(*i)?.id.clone())),
                Kind::Line => Some(Target::internet()),
                _ => Some(Target::device(node.device.clone()?)),
            }
        });
        let words = target.and_then(|t| self.words(document, &t));
        words.map_or_else(|| " cannot go on".into(), |w| format!(" cannot {}", w.1))
    }
}
