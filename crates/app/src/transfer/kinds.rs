//! Which kinds of things are left out of a file, for every export that asks. Cameras are one
//! click, and the rest is under "More kinds".

use gpui_kit::{
    component::{Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::Device;
use nexmap_rack::kinds::{among, cameras};

use super::{
    bits::{field, quiet, toggle},
    export::ExportWindow,
    formats::Kind,
    save::count,
};

impl Kind {
    /// Whether it asks which kinds of things to leave out. They are gone from the design before
    /// anything is made of it, see [`super::formats::make`].
    pub fn leaves_kinds(self) -> bool {
        matches!(self, Self::SafeCopy | Self::Floor)
    }
}

impl ExportWindow {
    /// The choice of kinds among the things that this export would have.
    pub(super) fn kinds_option(
        &self,
        would_have: impl Fn(&Device) -> bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let own: Vec<&Device> = self.design.devices.iter().filter(|d| would_have(d)).collect();
        let kinds = among(own.iter().copied());
        if kinds.is_empty() {
            return None;
        }
        let left = self.choices.left_out();
        // What was chosen elsewhere is never out of sight.
        let first = |kind: &str| kind == cameras() || left.contains(kind);
        let (near, more): (Vec<_>, Vec<_>) =
            kinds.into_iter().partition(|(kind, _)| self.all_kinds || first(kind));
        let gone: usize = near.iter().filter(|(kind, _)| left.contains(kind)).map(|(_, n)| n).sum();
        let switch = |(kind, n): (String, usize)| {
            let name = if kind == cameras() { "Cameras" } else { kind.as_str() };
            let name = format!("{name} ({n})");
            let on = left.contains(&kind);
            let choose = Self::pick(cx, move |c, leave: bool| {
                if leave {
                    c.left_out_mut().insert(kind.clone())
                } else {
                    c.left_out_mut().remove(&kind)
                };
            });
            toggle(format!("leave-{}", name.split(" (").next().unwrap_or_default()), name, on, cx, choose)
        };
        let (rest, label) = (more.len(), if near.is_empty() { "Choose kinds" } else { "More kinds" });
        let own = div()
            .debug_selector(|| "export-kinds".into())
            .flex()
            .flex_col()
            .gap_1p5()
            .children(near.into_iter().map(switch))
            .when(rest > 0, |el| {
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
            .when(gone > 0, |el| {
                let words = count(gone, "device is left out, with its", "devices are left out, with their");
                let words = match self.choices.kind {
                    Kind::Floor => count(gone, "device is left out.", "devices are left out."),
                    _ => format!("{words} links, cables and places."),
                };
                el.child(div().debug_selector(|| "kinds-left-out".into()).child(quiet(words, cx)))
            });
        Some(field("Leave out", own, cx).into_any_element())
    }
}
