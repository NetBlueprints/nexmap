//! What stands on hidden layers. It is not in a drawing, so nothing beside one tells of it either,
//! unless a person takes it in.

use std::{borrow::Cow, collections::HashSet};

use nexmap_model::{Document, Id};

use crate::diagram::Scope;

pub(crate) fn hidden(document: &Document) -> HashSet<&Id> {
    document.layers.iter().filter(|l| !l.visible).map(|l| &l.id).collect()
}

/// How many things in the scope a drawing leaves out as their layer is hidden: devices, links
/// between two that are drawn, notes, zones and pictures.
pub fn left_out(document: &Document, scope: &Scope) -> usize {
    let layers = hidden(document);
    if layers.is_empty() {
        return 0;
    }
    let is_in =
        |id: &Id| matches!(scope, Scope::Whole) || matches!(scope, Scope::Only(ids) if ids.contains(id));
    let on = |id: &Id| document.devices.get(id.as_str()).is_some_and(|d| !d.is_parked() && is_in(id));
    let devices = document.devices.iter().filter(|d| layers.contains(&d.layer_id) && on(&d.id)).count();
    let links = document.links.iter().filter(|l| layers.contains(&l.layer_id));
    // One to a hidden device is gone with that.
    let drawn =
        |id: &Id| on(id) && document.devices.get(id.as_str()).is_some_and(|d| !layers.contains(&d.layer_id));
    let links = links.filter(|l| drawn(&l.source_id) && drawn(&l.target_id)).count();
    let own =
        |o: &&nexmap_model::CanvasObject| o.is_on_diagram() && layers.contains(&o.layer_id) && is_in(&o.id);
    devices + links + document.objects.iter().filter(own).count()
}

/// The devices on hidden layers. What waits in a rack is on none.
pub(crate) fn devices(document: &Document) -> HashSet<Id> {
    let layers = hidden(document);
    let on = document.devices.iter().filter(|d| !d.is_parked() && layers.contains(&d.layer_id));
    on.map(|d| d.id.clone()).collect()
}

/// The design as if nothing had ever stood on a hidden layer.
pub(crate) fn without(document: &Document) -> Cow<'_, Document> {
    let layers = hidden(document);
    if layers.is_empty() {
        return Cow::Borrowed(document);
    }
    let mut out = document.clone();
    out.remove_devices(&devices(document));
    out.links.retain(|l| !layers.contains(&l.layer_id));
    out.objects.retain(|o| !layers.contains(&o.layer_id));
    Cow::Owned(out)
}

/// The design with every layer in view, or `None` where nothing is hidden.
pub fn all_shown(document: &Document) -> Option<Document> {
    let layers: Vec<Id> = hidden(document).into_iter().cloned().collect();
    (!layers.is_empty()).then(|| {
        let mut out = document.clone();
        for id in &layers {
            out.layers.update(id.as_str(), |l| l.visible = true);
        }
        out
    })
}
