//! Figures for particular models, found by the model number in a parts list.
//!
//! These are facts from public data sheets, looked up by number and never shown
//! as a brand: a unit keeps the words its owner used. Depth is the installed
//! depth, with power supplies and without the bezel or cable brackets. A figure
//! that could not be confirmed is left out.

use nexmap_model::{Device, Document, Id, Mount};

use crate::{
    catalogue::gear,
    gear::positive,
    placement::{PlaceError, Slot, Space},
};

#[derive(Debug)]
pub struct Model {
    /// Its model number as it is written, for a list to choose from.
    pub name: &'static str,
    /// Letters and digits that name it, lower case, in any of these spellings.
    numbers: &'static [&'static str],
    /// The kind of gear it is, as a catalogue key.
    pub gear: &'static str,
    pub span: i32,
    pub watts: Option<f64>,
    pub weight_kg: f64,
    pub depth_mm: Option<f64>,
    pub output_watts: Option<f64>,
}

const fn model(
    name: &'static str,
    numbers: &'static [&'static str],
    gear: &'static str,
    span: i32,
    watts: f64,
    weight_kg: f64,
    depth_mm: f64,
) -> Model {
    let watts = if watts > 0. { Some(watts) } else { None };
    Model { name, numbers, gear, span, watts, weight_kg, depth_mm: Some(depth_mm), output_watts: None }
}

const fn ups(
    name: &'static str,
    number: &'static [&'static str],
    span: i32,
    weight_kg: f64,
    depth_mm: f64,
    output: f64,
) -> Model {
    let output_watts = if output > 0. { Some(output) } else { None };
    Model { output_watts, ..model(name, number, "ups", span, 0., weight_kg, depth_mm) }
}

pub static MODELS: [Model; 34] = [
    model("9300-24T", &["930024t"], "sw-24", 1, 350., 5., 449.),
    model("9300-48P", &["930048p"], "sw-48", 1, 715., 6.6, 449.),
    model("9336C-FX2", &["9336cfx2", "n9k9336c", "nexus9336c"], "sw-spine", 1, 650., 9., 622.),
    model("7050SX3-48YC8", &["7050sx348yc8", "7050sx348"], "sw-48", 1, 250., 7., 468.),
    model("EX4300-48T", &["ex430048t"], "sw-48", 1, 350., 5.5, 445.),
    model("USW-Pro-48", &["uswpro48"], "sw-48", 1, 60., 5., 285.),
    model("6300M 48G", &["6300m48g"], "sw-48", 1, 500., 6., 385.),
    model("GS724T", &["gs724t"], "sw-24", 1, 30., 3., 169.),
    model("ISR 4331", &["isr4331"], "router", 1, 100., 6., 438.),
    model("ASR 1001-X", &["asr1001x"], "router", 1, 250., 12., 462.),
    model("MX204", &["mx204"], "router", 1, 400., 9., 519.),
    model("CCR2004-16G", &["ccr200416g"], "router", 1, 60., 3., 210.),
    model("PA-3220", &["pa3220"], "firewall", 1, 150., 9., 522.),
    model("FG-100F", &["fortigate100f", "fg100f"], "firewall", 1, 40., 4., 254.),
    model("FPR 1140", &["firepower1140", "fpr1140"], "firewall", 1, 100., 6., 269.),
    model("Netgate 6100", &["netgate6100"], "firewall", 1, 35., 3., 254.),
    model("F5 i2800", &["bigipi2800", "f5i2800"], "lb", 1, 300., 11., 572.),
    model("9800-40", &["980040", "c980040"], "wlc", 1, 250., 8., 495.),
    model("9800-L", &["9800l"], "wlc", 1, 87., 1.8, 230.),
    model("R650", &["r650"], "server-1u", 1, 700., 18., 758.),
    model("R750", &["r750"], "server-2u", 2, 1100., 28., 758.),
    model("DL360 Gen11", &["dl360gen11", "dl360g11"], "server-1u", 1, 800., 18., 753.),
    model("DL380 Gen11", &["dl380gen11", "dl380g11"], "server-2u", 2, 1200., 28., 727.),
    model("1029U", &["1029u"], "server-1u", 1, 750., 18., 724.),
    model("SR650", &["sr650"], "server-2u", 2, 1100., 27., 764.),
    model("5019D", &["5019d"], "server-short", 1, 0., 3.6, 249.),
    model("RS3621xs+", &["rs3621xs"], "storage", 2, 350., 16., 724.),
    model("ME5024", &["me5024"], "storage", 2, 580., 30., 548.),
    model("FAS2750", &["fas2750"], "storage", 2, 450., 24., 483.),
    model("RS422+", &["rs422"], "nas-1u", 1, 38., 4.4, 328.),
    // Sold with either of two outputs, so none is assumed.
    ups("SRT2200", &["srt2200"], 2, 23., 584., 0.),
    ups("5PX 3000", &["5px3000"], 2, 28., 648., 2700.),
    ups("OR1500LCDRM1U", &["or1500lcdrm1u", "or1500"], 1, 13., 389., 900.),
    ups("OR600ERM1U", &["or600erm1u", "or600"], 1, 7.8, 235., 360.),
];

/// The model a text names. The longest number wins, so a "9300-48P" is not taken
/// for something shorter inside it.
pub fn find_model(text: &str) -> Option<&'static Model> {
    let plain: String =
        text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    let longest = |m: &Model| {
        let found = m.numbers.iter().filter(|n| stands_alone(&plain, n));
        found.map(|n| n.len()).max()
    };
    MODELS.iter().filter_map(|m| Some((longest(m)?, m))).max_by_key(|(len, _)| *len).map(|(_, m)| m)
}

/// The models that are the kind of thing a device is.
pub fn models_for(device: &Device) -> impl Iterator<Item = &'static Model> {
    let (kind, rail) = (device.device_type.clone(), device.mount == Some(Mount::Rail));
    MODELS.iter().filter(move |m| !rail && gear(m.gear).is_some_and(|g| *g.device_type == kind))
}

/// Gives a device a model's number and figures. Its name, maker and ports stay,
/// except that a device without ports gets the model's, and one without a look of
/// its own gets one that fits. In a rack, the model has
/// to fit where the device is.
pub fn apply_model(document: &mut Document, id: &str, model: &Model) -> Result<(), PlaceError> {
    let device = document.devices.get(id).ok_or(PlaceError::NoDevice)?;
    let mut next = device.clone();
    next.model = Some(model.name.to_owned());
    next.watts = model.watts.or(next.watts);
    next.weight_kg = Some(model.weight_kg);
    next.depth_mm = model.depth_mm.or(next.depth_mm);
    next.rated_watts = model.output_watts.or(next.rated_watts);
    next.ru_span = Some(model.span);
    // A look somebody chose is theirs to change.
    if next.look.is_none()
        && let Some(look) = gear(model.gear).and_then(|gear| gear.look)
    {
        next.set_look(look);
    }
    if next.interfaces.is_empty()
        && next.parts.is_empty()
        && let Some(ready) = crate::layouts::of_model(model.name)
    {
        crate::parts::dress(&mut next, ready.layout(), &Default::default());
    } else if next.interfaces.is_empty()
        && let Some(gear) = gear(model.gear)
    {
        next.interfaces = gear.device("", next.layer_id.clone()).interfaces;
    }
    let mounted = device.rack_id.as_ref().filter(|_| device.ru.is_some());
    if let Some(space) = mounted.and_then(|r| Space::in_document(document, r.as_str())) {
        space.fit(&Slot::of(&next), Some(&next.id))?;
    }
    document.devices.insert(next);
    Ok(())
}

/// Whether `number` is in `plain` without cutting a longer number in two.
fn stands_alone(plain: &str, number: &str) -> bool {
    plain.match_indices(number).any(|(at, _)| {
        let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        let starts =
            number.starts_with(|c: char| c.is_ascii_digit()) && digit(plain[..at].chars().next_back());
        let ends = number.ends_with(|c: char| c.is_ascii_digit())
            && digit(plain[at + number.len()..].chars().next());
        !starts && !ends
    })
}

/// The depth of the model a device names, when the device records none.
pub fn known_depth(device: &Device) -> Option<f64> {
    if positive(device.depth_mm).is_some() {
        return None;
    }
    let name = format!("{} {}", device.vendor.as_deref().unwrap_or_default(), device.model.as_deref()?);
    find_model(&name)?.depth_mm
}

/// Fills in the depth of every device that names a known model and has none.
/// Returns how many were filled.
pub fn fill_depths(document: &mut Document) -> usize {
    let found: Vec<(Id, f64)> =
        document.devices.iter().filter_map(|d| Some((d.id.clone(), known_depth(d)?))).collect();
    for (id, depth) in &found {
        document.devices.update(id.as_str(), |d| d.depth_mm = Some(*depth));
    }
    found.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    #[test]
    fn every_model_is_a_kind_of_gear_we_have() {
        for m in &MODELS {
            assert!(gear(m.gear).is_some(), "{m:?}");
            assert_eq!(find_model(m.name).map(|f| f.name), Some(m.name));
            for number in m.numbers {
                assert_eq!(find_model(number).unwrap().numbers, m.numbers, "{number}");
            }
        }
    }

    #[test]
    fn a_model_is_not_taken_for_a_similar_one() {
        let span = |text| find_model(text).map(|m| (m.gear, m.span));
        assert_eq!(span("C9300-48P-E"), Some(("sw-48", 1)));
        assert_eq!(span("Catalyst 9300-24T"), Some(("sw-24", 1)));
        assert_eq!(find_model("SR650").unwrap().weight_kg, 27.);
        assert!(find_model("R6500").is_none());
        assert!(find_model("Catalyst 9800-80").is_none());
        assert_eq!(find_model("Catalyst 9800-L").unwrap().depth_mm, Some(230.));
        assert!(find_model("24-port patch panel").is_none());
        assert!(find_model("日本 é").is_none());
    }

    #[test]
    fn only_missing_depths_are_filled() {
        let named = |id: &str, depth| Device {
            model: Some("PowerEdge R650".into()),
            depth_mm: depth,
            ..racked(id, nexmap_model::DeviceType::Server, 1, 1)
        };
        let mut doc = document(
            [],
            [named("a", None), named("b", Some(500.)), racked("c", nexmap_model::DeviceType::Server, 2, 1)],
            [],
        );
        assert_eq!(fill_depths(&mut doc), 1);
        let depth = |id: &str| doc.devices.get(id).unwrap().depth_mm;
        assert_eq!((depth("a"), depth("b"), depth("c")), (Some(758.), Some(500.), None));
    }

    #[test]
    fn a_model_fills_in_the_figures_and_must_fit_the_rack() {
        use nexmap_model::DeviceType::{Server, Switch};
        let mut doc = document(
            [rack("r1", 4)],
            [with_ports(racked("srv", Server, 1, 1), 1), racked("sw", Switch, 2, 1)],
            [],
        );
        let pick = |name: &str| find_model(name).unwrap();
        let before = doc.clone();
        assert!(matches!(apply_model(&mut doc, "srv", pick("R750")), Err(PlaceError::Blocked(_))));
        assert!(doc == before, "a taller model does not push its neighbour out");
        apply_model(&mut doc, "srv", pick("R650")).unwrap();
        let srv = doc.devices.get("srv").unwrap();
        assert_eq!((srv.model.as_deref(), srv.watts, srv.interfaces.len()), (Some("R650"), Some(700.), 1));
        apply_model(&mut doc, "sw", pick("9300-48P")).unwrap();
        // A layout we have for the model comes whole, with uplinks, management and supplies.
        let ready = crate::layouts::of_model(pick("9300-48P").name).unwrap().layout();
        let sw = doc.devices.get("sw").unwrap();
        assert_eq!((sw.interfaces.len(), sw.parts.len()), (ready.interfaces.len(), ready.parts.len()));
        assert_eq!(doc.devices.get("sw").unwrap().look.as_deref(), Some("rack-48"));
        doc.devices.update("sw", |d| d.look = Some("stack".into()));
        apply_model(&mut doc, "sw", pick("GS724T")).unwrap();
        assert_eq!(doc.devices.get("sw").unwrap().look.as_deref(), Some("stack"), "a chosen look stays");
        let kinds: Vec<&str> = models_for(doc.devices.get("sw").unwrap()).map(|m| m.name).collect();
        assert!(kinds.contains(&"9336C-FX2") && !kinds.contains(&"R650"));
    }
}
