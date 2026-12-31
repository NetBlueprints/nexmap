//! What goes along in a file that tells everything, said before it is handed to somebody: notes,
//! cameras and floor plans are easily forgotten. Beside it is the way to a safe copy.

use gpui_kit::{
    component::{Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::{Block, Device, Document, Interface, Need, ObjectContent, Span};
use nexmap_rack::kinds::{cameras, kind_of};

use super::{
    bits::{field, remark},
    export::ExportWindow,
    formats::{Choices, Kind, Sealed},
    save::count,
};
use crate::ui::Tone;

/// Whether something that somebody noted is in this file, beside what the project says of itself. The documentation has the notes of the
/// project, of rooms and of services, and as a page the drawing and the Sheet with what they say. A
/// package has those of ports, racks and cables too, and its project file has them all, where it can be
/// opened.
fn has_notes(design: &Document, choices: &Choices) -> bool {
    let is = |text: &Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
    let in_needs = |needs: &[Need]| needs.iter().any(|n| is(&n.notes));
    let in_ports = |ports: &[Interface]| ports.iter().any(|p| is(&p.notes));
    let package = choices.kind == Kind::Package;
    let words =
        || design.locations.iter().any(|l| is(&l.notes)) || design.services.iter().any(|s| is(&s.notes));
    let drawn = || {
        design.devices.iter().any(|d| is(&d.notes))
            || design.vlans.iter().any(|v| is(&v.notes))
            || design.subnets.iter().any(|s| is(&s.notes))
            || design.objects.iter().any(|o| is_written(&o.content))
    };
    let listed = || {
        design.devices.iter().any(|d| in_ports(&d.interfaces))
            || design.racks.iter().any(|r| is(&r.notes))
            || design.rack_cables.iter().any(|c| is(&c.notes))
            || choices.buying && design.purchases.iter().any(|p| is(&p.note))
    };
    let inside = |d: &Device| {
        is(&d.description_html)
            || d.hardware.iter().any(|h| is(&h.notes))
            || d.pools.iter().any(|p| is(&p.notes))
            || d.wifi.iter().any(|w| is(&w.notes))
    };
    let kept = || {
        design.devices.iter().any(inside)
            || design.services.iter().any(|s| in_needs(&s.needs))
            || design.people.iter().any(|p| is(&p.notes) || in_needs(&p.needs))
            || design.port_layouts.iter().any(|l| in_ports(&l.interfaces))
    };
    words()
        || (package || !choices.markdown) && drawn()
        || package && (listed() || kept() && !matches!(choices.sealed, Sealed::Protected(_)))
}

/// Whether the project says something of itself, which any of these files has.
fn is_described(design: &Document) -> bool {
    !design.project.description.trim().is_empty()
}

/// Whether it is a note on a drawing, and not a block that is made from the design.
fn is_written(content: &ObjectContent) -> bool {
    let ObjectContent::Text { blocks, role: None, .. } = content else { return false };
    let is = |spans: &Vec<Span>| spans.iter().any(|s| !s.text.trim().is_empty());
    blocks.iter().any(|block| match block {
        Block::Heading { spans, .. } | Block::Subheading { spans, .. } | Block::Paragraph { spans, .. } => {
            is(spans)
        }
        Block::Bullets { items, .. } | Block::Numbers { items, .. } => items.iter().any(is),
        Block::Code { text } => !text.trim().is_empty(),
    })
}

/// "Your notes, 2 cameras and the floor plans go along too, and anyone who has the file can see
/// them." Nothing where there is none of it.
fn goes_along(design: &Document, choices: &Choices) -> Option<String> {
    let watching = design.devices.iter().filter(|d| kind_of(d) == cameras()).count();
    let floors = choices.kind == Kind::Package && !design.floor_plans.is_empty();
    let all = [
        match (has_notes(design, choices), is_described(design)) {
            (true, _) => Some("your notes".to_owned()),
            (false, described) => described.then(|| "the description of the project".to_owned()),
        },
        (watching > 0).then(|| count(watching, "camera", "cameras")),
        floors.then(|| match design.floor_plans.len() {
            1 => "the floor plan".to_owned(),
            _ => "the floor plans".to_owned(),
        }),
    ];
    let all: Vec<String> = all.into_iter().flatten().collect();
    let (last, rest) = all.split_last()?;
    let single = rest.is_empty()
        && (watching == 1 || floors && design.floor_plans.len() == 1 || last.starts_with("the description"));
    let what = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
    let (go, them) = if single { ("goes", "it") } else { ("go", "them") };
    let what = what[..1].to_uppercase() + &what[1..];
    Some(format!("{what} {go} along too, and anyone who has the file can see {them}."))
}

impl ExportWindow {
    /// What goes along that nobody may think of.
    pub(super) fn along_option(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let c = &self.choices;
        if !matches!(c.kind, Kind::Package | Kind::Documentation) {
            return None;
        }
        // A project with a password goes along as it was saved, so nothing can be cut out of its pages.
        let whole = c.kind == Kind::Package && matches!(c.sealed, Sealed::Protected(_)) && self.has_pages();
        let said = goes_along(&self.design, c);
        if said.is_none() && !whole {
            return None;
        }
        let own = div()
            .flex()
            .flex_col()
            .items_start()
            .gap_1p5()
            .when_some(said, |el, words| {
                el.child(
                    div()
                        .debug_selector(|| "goes-along".into())
                        .w_full()
                        .child(remark(Tone::Warning, words, cx)),
                )
            })
            .when(whole, |el| {
                let words = "Whoever has the password sees the whole pages of your floor plans, also what you cropped away, such as names and addresses.";
                el.child(
                    div()
                        .debug_selector(|| "package-whole-pages".into())
                        .w_full()
                        .child(remark(Tone::Warning, words, cx)),
                )
            })
            .child(
                Button::new("package-safe-copy")
                    .debug_selector(|| "package-safe-copy".into())
                    .outline()
                    .small()
                    .label("Make a safe copy instead")
                    .on_click(cx.listener(|this, _, _, cx| this.choose(Kind::SafeCopy, cx))),
            );
        Some(field("What goes along", own, cx).into_any_element())
    }

    /// Whether what goes along is said, so that it need not be said again in general.
    pub(super) fn says_along(&self) -> bool {
        goes_along(&self.design, &self.choices).is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    };

    use nexmap_model::{Device, DeviceType, FloorPlan, to_json};
    use serde_json::Value;

    use super::{super::truth::words, Choices, Document, Kind, Sealed, goes_along, has_notes, is_described};
    use crate::transfer::formats::make;

    fn of(kind: Kind, sealed: Sealed) -> Choices {
        Choices { kind, sealed, scale: 1, ..Default::default() }
    }

    /// Gives each note a word of its own, by which kind of thing has it.
    fn mark(value: &mut Value, of: &str, said: &mut BTreeMap<String, String>) {
        match value {
            Value::Array(all) => all.iter_mut().for_each(|v| mark(v, of, said)),
            Value::Object(map) => {
                for (key, v) in map.iter_mut() {
                    let is_note =
                        matches!(key.as_str(), "notes" | "note" | "description" | "descriptionHtml")
                            || key == "text" && of.ends_with("spans");
                    match v {
                        Value::String(text) if is_note => {
                            *text = format!("qnote{}x", said.len());
                            said.insert(text.clone(), format!("{of}.{key}"));
                        }
                        Value::String(_) => {}
                        v => mark(v, &format!("{of}/{key}"), said),
                    }
                }
            }
            _ => {}
        }
    }

    /// Keeps the notes of one kind of thing, and takes all others away.
    fn only(value: &mut Value, of: &str, kept: &str) {
        match value {
            Value::Array(all) => all.iter_mut().for_each(|v| only(v, of, kept)),
            Value::Object(map) => {
                for (key, v) in map.iter_mut() {
                    match v {
                        Value::String(text) if text.starts_with("qnote") => {
                            if format!("{of}.{key}") != kept {
                                text.clear();
                            }
                        }
                        v => only(v, &format!("{of}/{key}"), kept),
                    }
                }
            }
            _ => {}
        }
    }

    /// The window says that notes go along exactly where the file has some, whichever they are.
    #[test]
    fn notes_are_told_of_where_the_file_has_them() {
        let full = super::super::names_off::with_every_note();
        let mut json: Value = serde_json::from_str(&to_json(&full).unwrap()).unwrap();
        json["objects"].as_array_mut().unwrap().retain(|o| o.get("role").is_none_or(Value::is_null));
        let mut said = BTreeMap::new();
        mark(&mut json, "", &mut said);
        let kinds: BTreeSet<&String> = said.values().collect();
        let sealed = Sealed::Protected(Arc::new(b"sealed".to_vec()));
        for choices in [
            of(Kind::Documentation, Sealed::Plain),
            Choices { markdown: true, ..of(Kind::Documentation, Sealed::Plain) },
            of(Kind::Package, Sealed::Plain),
            Choices { buying: true, ..of(Kind::Package, Sealed::Plain) },
            of(Kind::Package, sealed.clone()),
            Choices { buying: true, ..of(Kind::Package, sealed) },
        ] {
            let design: Document = serde_json::from_value(json.clone()).unwrap();
            let file = words(&make(&design, &choices).unwrap().bytes);
            for own in &kinds {
                let mut one = json.clone();
                only(&mut one, "", own);
                let one: Document = serde_json::from_value(one).unwrap();
                let is_in = said.iter().any(|(word, of)| of == *own && file.contains(word.as_str()));
                // The Sheet says those of networks where there is room for them.
                let may_be = ["/vlans.notes", "/subnets.notes"].contains(&own.as_str()) && !choices.markdown;
                let kind = (choices.kind, choices.markdown, choices.buying, &choices.sealed);
                assert_eq!(
                    has_notes(&one, &choices) || is_described(&one),
                    is_in || may_be,
                    "{kind:?} {own}"
                );
            }
        }
    }

    #[test]
    fn what_goes_along_is_said_with_what_the_design_has() {
        let mut d = Document::new("Finch Lane");
        let (package, papers) = (of(Kind::Package, Sealed::Plain), of(Kind::Documentation, Sealed::Plain));
        assert_eq!((goes_along(&d, &package), goes_along(&d, &papers)), (None, None));
        d.project.description = "Moved in 2024".into();
        let said = "The description of the project goes along too, and anyone who has the file can see it.";
        assert_eq!(goes_along(&d, &papers).as_deref(), Some(said));
        d.project.description.clear();
        let camera = || Device::new(DeviceType::Camera, 0., 0., "l".into());
        d.devices.insert(camera());
        let said = "1 camera goes along too, and anyone who has the file can see it.";
        assert_eq!(goes_along(&d, &package).as_deref(), Some(said));
        d.floor_plans.insert(FloorPlan::new(None, 100., 80.));
        assert_eq!(goes_along(&d, &papers).as_deref(), Some(said), "it has no floors");
        d.devices.insert(Device { notes: Some("Alarm code in the safe".into()), ..camera() });
        d.floor_plans.insert(FloorPlan::new(None, 100., 80.));
        let said = "Your notes, 2 cameras and the floor plans go along too, and anyone who has the file can see them.";
        assert_eq!(goes_along(&d, &package).as_deref(), Some(said));
        let said = "Your notes and 2 cameras go along too, and anyone who has the file can see them.";
        assert_eq!(goes_along(&d, &papers).as_deref(), Some(said));
        let papers = Choices { markdown: true, ..papers };
        let said = "2 cameras go along too, and anyone who has the file can see them.";
        assert_eq!(goes_along(&d, &papers).as_deref(), Some(said));
    }
}
