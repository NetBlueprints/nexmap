//! What the notes of a device plainly say, offered for the fields it has for that. Nothing is
//! taken until somebody presses Keep.

use gpui_kit::{
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::Id;
use nexmap_running::typed::{self, Offer};

use super::session::Session;
use crate::{home::pieces::quiet, ui::eyebrow};

fn keep(session: &Entity<Session>, id: &Id, offers: &[Offer], cx: &mut App) {
    session.update(cx, |session, cx| {
        session.finish_typing(cx);
        session.edit("From the notes", cx, |document| {
            offers.iter().for_each(|offer| typed::accept(document, id, offer));
        });
    });
}

/// `None` where the notes say nothing that has a field of its own.
pub fn offers(session: &Entity<Session>, id: &Id, cx: &App) -> Option<AnyElement> {
    let all = typed::offers(session.read(cx).document().devices.get(id.as_str())?);
    if all.is_empty() {
        return None;
    }
    let many = all.len() > 1;
    let rows: Vec<Div> = all
        .iter()
        .enumerate()
        .map(|(n, offer)| {
            let (session, id, own) = (session.clone(), id.clone(), offer.clone());
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().truncate().child(offer.value.clone()))
                        .child(quiet(offer.field, cx)),
                )
                .child(
                    Button::new(("offer-keep", n))
                        .outline()
                        .xsmall()
                        .label("Keep")
                        .accessibility_label(format!("Keep {} as {}", offer.value, offer.field))
                        .on_click(move |_, _, cx| keep(&session, &id, std::slice::from_ref(&own), cx)),
                )
        })
        .collect();
    let (session, id) = (session.clone(), id.clone());
    let head = div().flex().items_center().child(div().flex_1().child(eyebrow("In the notes", cx))).when(
        many,
        |el| {
            el.child(
                Button::new("offer-keep-all")
                    .debug_selector(|| "offer-keep-all".into())
                    .ghost()
                    .xsmall()
                    .label("Keep all")
                    .on_click(move |_, _, cx| keep(&session, &id, &all, cx)),
            )
        },
    );
    Some(div().id("offers").flex().flex_col().gap_1p5().child(head).children(rows).into_any_element())
}
