//! Figures for particular models, found by the model number in a parts list.
//!
//! These are facts from public data sheets, looked up by number and never shown
//! as a brand: a unit keeps the words its owner used. Depth is the installed
//! depth, with power supplies and without the bezel or cable brackets. A figure
//! that could not be confirmed is left out.

use nexmap_model::{Device, Document, Id};

use crate::gear::positive;

#[derive(Debug)]
pub struct Model {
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
    numbers: &'static [&'static str],
    gear: &'static str,
    span: i32,
    watts: f64,
    weight_kg: f64,
    depth_mm: f64,
) -> Model {
    let watts = if watts > 0. { Some(watts) } else { None };
    Model { numbers, gear, span, watts, weight_kg, depth_mm: Some(depth_mm), output_watts: None }
}

const fn ups(
    number: &'static [&'static str],
    span: i32,
    weight_kg: f64,
    depth_mm: f64,
    output: f64,
) -> Model {
    let output_watts = if output > 0. { Some(output) } else { None };
    Model { output_watts, ..model(number, "ups", span, 0., weight_kg, depth_mm) }
}

static MODELS: [Model; 34] = [
    model(&["930024t"], "sw-24", 1, 350., 5., 449.),
    model(&["930048p"], "sw-48", 1, 715., 6.6, 449.),
    model(&["9336cfx2", "n9k9336c", "nexus9336c"], "sw-spine", 1, 650., 9., 622.),
    model(&["7050sx348yc8", "7050sx348"], "sw-48", 1, 250., 7., 468.),
    model(&["ex430048t"], "sw-48", 1, 350., 5.5, 445.),
    model(&["uswpro48"], "sw-48", 1, 60., 5., 285.),
    model(&["6300m48g"], "sw-48", 1, 500., 6., 385.),
    model(&["gs724t"], "sw-24", 1, 30., 3., 169.),
    model(&["isr4331"], "router", 1, 100., 6., 438.),
    model(&["asr1001x"], "router", 1, 250., 12., 462.),
    model(&["mx204"], "router", 1, 400., 9., 519.),
    model(&["ccr200416g"], "router", 1, 60., 3., 210.),
    model(&["pa3220"], "firewall", 1, 150., 9., 522.),
    model(&["fortigate100f", "fg100f"], "firewall", 1, 40., 4., 254.),
    model(&["firepower1140", "fpr1140"], "firewall", 1, 100., 6., 269.),
    model(&["netgate6100"], "firewall", 1, 35., 3., 254.),
    model(&["bigipi2800", "f5i2800"], "lb", 1, 300., 11., 572.),
    model(&["980040", "c980040"], "wlc", 1, 250., 8., 495.),
    model(&["9800l"], "wlc", 1, 87., 1.8, 230.),
    model(&["r650"], "server-1u", 1, 700., 18., 758.),
    model(&["r750"], "server-2u", 2, 1100., 28., 758.),
    model(&["dl360gen11", "dl360g11"], "server-1u", 1, 800., 18., 753.),
    model(&["dl380gen11", "dl380g11"], "server-2u", 2, 1200., 28., 727.),
    model(&["1029u"], "server-1u", 1, 750., 18., 724.),
    model(&["sr650"], "server-2u", 2, 1100., 27., 764.),
    model(&["5019d"], "server-short", 1, 0., 3.6, 249.),
    model(&["rs3621xs"], "storage", 2, 350., 16., 724.),
    model(&["me5024"], "storage", 2, 580., 30., 548.),
    model(&["fas2750"], "storage", 2, 450., 24., 483.),
    model(&["rs422"], "nas-1u", 1, 38., 4.4, 328.),
    // Sold with either of two outputs, so none is assumed.
    ups(&["srt2200"], 2, 23., 584., 0.),
    ups(&["5px3000"], 2, 28., 648., 2700.),
    ups(&["or1500lcdrm1u", "or1500"], 1, 13., 389., 900.),
    ups(&["or600erm1u", "or600"], 1, 7.8, 235., 360.),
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
    use crate::{catalogue::gear, testing::*};

    #[test]
    fn every_model_is_a_kind_of_gear_we_have() {
        for m in &MODELS {
            assert!(gear(m.gear).is_some(), "{m:?}");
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
}
