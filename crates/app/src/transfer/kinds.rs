//! Which kinds of things are in a file, for every export that asks. A switch that is on means that
//! it is in the file, as everywhere in the export window. Cameras are one click, and where there
//! are many kinds the rest is under "More kinds".

use gpui_kit::{
    component::{Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::Device;
use nexmap_rack::kinds::{among, cameras};

use super::{
    bits::{quiet, remark, toggle},
    export::ExportWindow,
    formats::Kind,
    save::count,
};
use crate::ui::Tone;

/// So many kinds are all in sight.
const FEW: usize = 6;

impl Kind {
    /// Whether it asks which kinds of things to leave out. They are gone from the design before
    /// anything is made of it, see [`super::formats::make`].
    pub fn leaves_kinds(self) -> bool {
        matches!(self, Self::SafeCopy | Self::Floor)
    }
}

impl ExportWindow {
    /// A switch for each kind among the things that this export can have, and after them `beside`,
    /// which belongs to the same list.
    pub(super) fn kinds_option(
        &self,
        can_have: impl Fn(&Device) -> bool,
        beside: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let kinds = among(self.design.devices.iter().filter(|d| can_have(d)));
        if kinds.is_empty() {
            return beside;
        }
        let left = self.choices.left_out();
        let gone: usize = kinds.iter().filter(|(kind, _)| left.contains(kind)).map(|(_, n)| n).sum();
        // What was switched off elsewhere is never out of sight, nor what is still on beside it.
        let all = self.all_kinds
            || kinds.len() <= FEW
            || kinds.iter().any(|(kind, _)| kind != cameras() && left.contains(kind));
        let (near, more): (Vec<_>, Vec<_>) =
            kinds.into_iter().partition(|(kind, _)| all || kind == cameras());
        // The cameras that go along, and where their switch is.
        let at = near.iter().position(|(kind, _)| kind == cameras()).unwrap_or_default();
        let watching = near.get(at).filter(|(kind, _)| kind == cameras() && !left.contains(kind));
        let watching = watching.map_or(0, |(_, n)| *n);
        let switch = |(kind, n): (String, usize)| {
            let name = if kind == cameras() { "Cameras" } else { kind.as_str() }.to_owned();
            let on = !left.contains(&kind);
            let choose = Self::pick(cx, move |c, show: bool| {
                if show {
                    c.left_out_mut().remove(&kind)
                } else {
                    c.left_out_mut().insert(kind.clone())
                };
            });
            toggle(format!("show-{name}"), format!("{name} ({n})"), on, cx, choose)
        };
        let label = if near.is_empty() { "Choose kinds" } else { "More kinds" };
        // Whoever makes a safe copy because of the cameras is not to think that it leaves them out by itself.
        let stay = (self.choices.kind == Kind::SafeCopy).then_some(watching).filter(|n| *n > 0).map(|n| {
            div().debug_selector(|| "cameras-stay".into()).child(remark(
                Tone::Warning,
                count(n, "camera is still in it.", "cameras are still in it."),
                cx,
            ))
        });
        let mut switches: Vec<AnyElement> =
            near.into_iter().map(|own| switch(own).into_any_element()).collect();
        if let Some(stay) = stay {
            // Right under its own switch.
            switches.insert(at + 1, stay.into_any_element());
        }
        let own = div()
            .debug_selector(|| "export-kinds".into())
            .flex()
            .flex_col()
            .gap_1p5()
            .children(switches)
            .when(!more.is_empty(), |el| {
                el.child(
                    div().flex().child(
                        Button::new("export-more-kinds")
                            .debug_selector(|| "export-more-kinds".into())
                            .outline()
                            .xsmall()
                            .label(label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.all_kinds = true;
                                cx.notify();
                            })),
                    ),
                )
            })
            .children(beside)
            .when(gone > 0, |el| {
                let words = count(gone, "device is left out, with its", "devices are left out, with their");
                let words = match self.choices.kind {
                    Kind::Floor => count(gone, "device is left out.", "devices are left out."),
                    _ => format!("{words} links, cables and places."),
                };
                el.child(div().debug_selector(|| "kinds-left-out".into()).child(quiet(words, cx)))
            });
        Some(own.into_any_element())
    }
}
