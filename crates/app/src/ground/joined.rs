//! What a chosen device is joined to today, in words. Only what the design knows.

use std::rc::Rc;

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::joined::{How, Joined, joined};
use nexmap_model::{Device, DeviceType, Id};

use super::view::Floors;
use crate::{
    assets::icon,
    home::pieces::{quiet, tip},
    ui::eyebrow,
};

/// Rows that stand there before somebody asks for all of them.
const FEW: usize = 3;

/// It is worked out once for a device, and again when the design changes.
pub(super) struct Known {
    of: Id,
    revision: Option<u64>,
    all: Rc<Vec<Joined>>,
    /// Somebody asked for all of them.
    open: bool,
}

/// How it is known, in a word, and as a sentence with the way it goes.
fn words(one: &Joined) -> (&'static str, String) {
    let from = one.own.as_deref().map(|own| format!("From {own} to ")).unwrap_or_else(|| "To ".into());
    let over = if one.over.is_empty() { String::new() } else { format!(" over {}", one.over.join(" and ")) };
    let to = &one.to;
    match one.how {
        How::Cable => ("Cable", format!("{from}{to}{over}, by cable.")),
        How::Halfway => ("Ends here", format!("{from}{to}{over}. Nobody said where it goes on from there.")),
        How::Air => ("Wi-Fi", format!("{from}{to}, by Wi-Fi.")),
        How::Line if one.from_panel => (
            "Partly drawn",
            format!(
                "{from}{to}{over}. The way on from the panel is drawn on the diagram, and no cable is recorded for it yet."
            ),
        ),
        How::Line if !one.over.is_empty() => (
            "Partly drawn",
            format!(
                "{from}{to}{over}. The way to the panel is drawn on the diagram, and no cable is recorded for it yet."
            ),
        ),
        How::Line if one.port => {
            ("On the diagram", format!("{from}{to}. It is drawn on the diagram, and no cable is known yet."))
        }
        // The row under it says so.
        How::Line => ("", format!("To {to}. It is drawn on the diagram, and nobody said at which port.")),
        How::Seen => ("Seen", format!("{from}{to}. It was seen in the network, and nobody drew it.")),
        How::Power => ("Power", format!("{from}{to}{over}, for power.")),
    }
}

impl Floors {
    pub(super) fn joined_to(&mut self, device: &Device, cx: &mut Context<Self>) -> Div {
        let fresh = self.joined.as_ref().is_some_and(|k| k.of == device.id && k.revision == self.revision);
        if !fresh {
            let open = self.joined.as_ref().is_some_and(|k| k.of == device.id && k.open);
            let all = Rc::new(joined(&self.doc, device));
            self.joined = Some(Known { of: device.id.clone(), revision: self.revision, all, open });
        }
        let Some(known) = &self.joined else { return div() };
        let (all, open) = (known.all.clone(), known.open);
        // Who is on the Wi-Fi of an access point says nothing about its own cable.
        let gives = device.device_type == DeviceType::AccessPoint;
        let sure = all.iter().any(|one| match one.how {
            How::Cable | How::Halfway => true,
            How::Air => !gives,
            _ => false,
        });
        // The row says itself which piece is cabled and which is not.
        let halfway = all.iter().any(|one| one.how == How::Line && !one.over.is_empty());
        let shown = if open { all.len() } else { FEW.min(all.len()) };
        let rest = all.len() - shown;
        let rows: Vec<_> =
            all.iter().take(shown).enumerate().map(|(i, one)| self.joined_row(i, one, cx)).collect();
        let spark = cx.theme().link;
        div()
            .relative()
            .flex()
            .flex_col()
            .gap_1()
            .child(crate::tour::mark("tour-joined"))
            .child(eyebrow("Joined to", cx))
            .when(!sure && !halfway, |el| {
                el.child(quiet("No cable known yet", cx).debug_selector(|| "no-cable".into())).when(
                    self.to_connect().is_some_and(|id| id == device.id),
                    |el| {
                        el.child(
                            Button::new("spot-connect")
                                .debug_selector(|| "spot-connect".into())
                                .outline()
                                .small()
                                .icon(icon(Icon::Cable))
                                .label("Connect it to a port")
                                .tooltip("Begins a cable here and shows the racks, where you click its port. Back returns here.")
                                .on_click(cx.listener(|this, _, _, cx| this.connect(cx))),
                        )
                    },
                )
            })
            .child(
                div()
                    .id("joined")
                    .role(Role::List)
                    .aria_label("Joined to")
                    .flex()
                    .flex_col()
                    // The rows reach a little to each side, and nothing of them is cut off.
                    .mx(px(-6.))
                    .px(px(6.))
                    .max_h(px(168.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .when(rest > 0 || (open && all.len() > FEW), |el| {
                let words = if rest > 0 { format!("Show all {}", all.len()) } else { "Show fewer".into() };
                el.child(
                    div()
                        .id("joined-all")
                        .debug_selector(|| "joined-all".into())
                        .role(Role::Button)
                        .aria_label(words.clone())
                        .tab_index(0)
                        .text_xs()
                        .text_color(spark)
                        .cursor_pointer()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(transparent_black())
                        .focus_visible(|el| el.border_color(cx.theme().ring))
                        .child(words)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(known) = &mut this.joined {
                                known.open = !known.open;
                            }
                            cx.notify();
                        })),
                )
            })
    }

    fn joined_row(&self, i: usize, one: &Joined, cx: &mut Context<Self>) -> AnyElement {
        let (word, sentence) = words(one);
        let theme = cx.theme();
        let (hover, ring, muted) = (theme.accent, theme.ring, theme.muted_foreground);
        let glyph = match one.how {
            How::Cable | How::Halfway => Icon::Cable,
            How::Air => Icon::AccessPoint,
            How::Line | How::Seen => Icon::Topology,
            How::Power => Icon::Power,
        };
        let far = one.far.clone();
        let under = match one.how {
            How::Line if one.from_panel => {
                Some(format!("Over {}, no cable from it yet", one.over.join(" and ")))
            }
            How::Line if !one.over.is_empty() => {
                Some(format!("Over {}, no cable to it yet", one.over.join(" and ")))
            }
            How::Line if !one.port => Some("Drawn on the diagram, no port yet".to_owned()),
            _ => None,
        };
        div()
            .id(("joined", i))
            .relative()
            .child(crate::tour::mark(format!("joined-{i}")))
            .role(Role::ListItem)
            .aria_label(sentence.clone())
            .tab_index(0)
            .h(px(if under.is_some() { 38. } else { 24. }))
            .flex_none()
            .flex()
            .items_center()
            .gap_1p5()
            .px_1()
            .mx(px(-5.))
            .rounded(px(4.))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .focus_visible(move |el| el.border_color(ring))
            .tooltip(tip(format!("{sentence} Click to go there.")))
            .child(icon(glyph).size(px(13.)).text_color(muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_sm().child(one.to.clone()))
                    .children(under.map(|words| quiet(words, cx).text_xs().truncate())),
            )
            .child(div().flex_none().text_xs().text_color(muted).child(word))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.follow_joint(far.clone(), window, cx);
            }))
            .into_any_element()
    }

    /// What the chosen device is joined to, for tests.
    pub fn is_joined_to(&self) -> Vec<String> {
        self.joined.iter().flat_map(|k| k.all.iter().map(|one| one.to.clone())).collect()
    }
}
