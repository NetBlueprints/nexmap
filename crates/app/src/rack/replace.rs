//! Other gear in the place of a device that is there. What does not fit is named before anything
//! changes.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::{Id, Lifecycle};
use nexmap_rack::{
    catalogue::Gear,
    replace::{Replaced, choices, gives_poe, nearest, replace},
};

use super::{
    bits::{key, row},
    dialogs::Dialog,
    view::RackDesigner,
};
use crate::{
    audio::{self, Sound},
    ui::{Tone, eyebrow},
};

pub struct ReplaceForm {
    device: Id,
    all: Vec<&'static Gear>,
    at: Option<usize>,
    /// What the chosen one would do, or why it does not go in.
    does: Option<Result<Replaced, String>>,
    scroll: ScrollHandle,
}

impl RackDesigner {
    /// Whether there is gear of its kind in the library to put in its place.
    pub(super) fn can_replace(&self, device: &Id) -> bool {
        self.floor.device(device).is_some_and(|d| !choices(d, false).is_empty())
    }

    /// Opens the list of what can stand in the place of a device. With `powers` it starts on the
    /// switch with PoE that keeps the most.
    pub fn open_replace(&mut self, device: &Id, powers: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(own) = self.floor.device(device) else { return };
        let all = choices(own, powers);
        let giving: Vec<_> = all.iter().filter(|gear| gives_poe(gear)).copied().collect();
        let first = powers.then(|| nearest(self.document(), device, &giving)).flatten();
        let at = first.and_then(|gear| all.iter().position(|g| g.key == gear.key));
        let form =
            ReplaceForm { device: device.clone(), all, at: None, does: None, scroll: ScrollHandle::new() };
        self.open_dialog(Dialog::Replace(form), window, cx);
        if let Some(at) = at {
            self.choose_replacement(at, cx);
        }
    }

    fn choose_replacement(&mut self, at: usize, cx: &mut Context<Self>) {
        let mut tried = self.document().clone();
        if let Some(Dialog::Replace(form)) = &mut self.dialog
            && let Some(gear) = form.all.get(at)
        {
            form.at = Some(at);
            form.does = Some(replace(&mut tried, &form.device, gear).map_err(|why| why.to_string()));
            form.scroll.scroll_to_item(at);
            cx.notify();
        }
    }

    /// Goes up or down the list with the keyboard.
    pub(super) fn step_replacement(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(Dialog::Replace(form)) = &self.dialog else { return };
        let last = form.all.len().saturating_sub(1);
        let to = match form.at {
            None => 0,
            Some(at) if down => (at + 1).min(last),
            Some(at) => at.saturating_sub(1),
        };
        self.choose_replacement(to, cx);
    }

    /// Chooses by the name in the library. Used by tests and pictures.
    pub fn choose_replacement_named(&mut self, label: &str, cx: &mut Context<Self>) {
        let Some(Dialog::Replace(form)) = &self.dialog else { return };
        if let Some(at) = form.all.iter().position(|g| g.label == label) {
            self.choose_replacement(at, cx);
        }
    }

    /// What is chosen, and what it is said to do. Used by tests.
    pub fn replacement(&self) -> Option<(&'static str, String)> {
        let Some(Dialog::Replace(form)) = &self.dialog else { return None };
        Some((form.all.get(form.at?)?.label, words(form.does.as_ref()?).0))
    }

    pub(super) fn confirm_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Replace(form)) = &self.dialog else { return };
        let (Some(gear), Some(Ok(_))) = (form.at.and_then(|at| form.all.get(at).copied()), &form.does) else {
            return;
        };
        let device = form.device.clone();
        let name = self.floor.device(&device).map(|d| d.name.clone()).unwrap_or_default();
        self.close_dialog(window, cx);
        let done = self.attempt("Replace", cx, |d| replace(d, &device, gear));
        if let Some(done) = done {
            audio::play(Sound::Place, cx);
            let lost = match done.cables.len() {
                0 => String::new(),
                1 => " 1 cable had no port and is out.".into(),
                n => format!(" {n} cables had no port and are out."),
            };
            self.say_done(format!("{name} is a {} now.{lost}", gear.label), cx);
        }
    }

    pub(super) fn replace_words(&self, form: &ReplaceForm) -> String {
        let own = self.floor.device(&form.device);
        let name = own.map(|d| d.name.clone()).unwrap_or_default();
        let status = match own.and_then(|d| d.status.as_ref()) {
            Some(Lifecycle::Planned) => "It stays planned.",
            _ => "Its status stays too: set it to Planned if the new one is still to come.",
        };
        format!(
            "Other gear in the place of {name}, with its name, cables, links, VLANs and notes. {status} The make, model, serial and asset tag go."
        )
    }

    pub(super) fn render_replace(&self, form: &ReplaceForm, tall: f32, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let list = form.all.iter().enumerate().map(|(at, gear)| {
            let on = form.at == Some(at);
            row(key("rack-replace", gear.key), gear.label, on, cx)
                .debug_selector(|| format!("rack-replace-{}", gear.key))
                .py_1p5()
                .on_click(cx.listener(move |this, _, _, cx| this.choose_replacement(at, cx)))
                .child(div().flex_1().min_w_0().truncate().text_sm().child(gear.label))
                .child(div().flex_none().text_xs().text_color(muted).child(gear.summary()))
        });
        let list: Vec<_> = list.collect();
        let said = form.does.as_ref().map(|does| {
            let (words, tone) = words(does);
            div()
                .debug_selector(|| "rack-replace-does".into())
                .flex()
                .gap_2()
                .text_sm()
                .child(div().mt(px(6.)).size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                .child(div().flex_1().min_w_0().child(words))
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .id("rack-replace-list")
                    .flex()
                    .flex_col()
                    .max_h(px(tall))
                    .overflow_y_scroll()
                    .track_scroll(&form.scroll)
                    .children(list),
            )
            .child(eyebrow("What happens", cx))
            .children(said)
            .when(form.does.is_none(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("Choose one, and you see here what fits and what does not."),
                )
            })
    }

    pub(super) fn replace_action(form: &ReplaceForm, cx: &mut Context<Self>) -> Button {
        Button::new("rack-replace-go")
            .debug_selector(|| "rack-replace-go".into())
            .primary()
            .label("Replace")
            .disabled(!matches!(form.does, Some(Ok(_))))
            .on_click(cx.listener(|this, _, window, cx| this.confirm_replace(window, cx)))
    }
}

fn words(does: &Result<Replaced, String>) -> (String, Tone) {
    let done = match does {
        Err(why) => return (why.clone(), Tone::Bad),
        Ok(done) => done,
    };
    let mut out = done.what_is_lost();
    if done.is_whole() {
        out.push("Everything that is connected or written down has a place.".into());
    }
    if let [(before, after), rest @ ..] = done.renamed.as_slice() {
        let more = if rest.is_empty() { String::new() } else { format!(" and {} more", rest.len()) };
        let port = if rest.is_empty() { "A port gets" } else { "Ports get" };
        out.push(format!("{port} another name: {before} is {after}{more}."));
    }
    (out.join(" "), if done.is_whole() { Tone::Good } else { Tone::Warning })
}
