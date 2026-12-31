//! What changed between two versions of the design.

use std::{collections::HashMap, rc::Rc};

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, button::Button, checkbox::Checkbox},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Scene;
use nexmap_model::{Document, Id};
use nexmap_plan::diff::{Change, DesignDiff, compare_in};

use super::{Panel, PanelEvent, Tab, bar, nothing};
use crate::{
    theme::MONO,
    ui::{Tone, eyebrow},
};

pub struct State {
    /// The earlier design, and what to call it.
    before: Document,
    name: SharedString,
    diff: Option<Rc<DesignDiff>>,
    /// The revision being compared, or last compared.
    revision: Option<u64>,
    working: Option<Task<()>>,
    /// Rings were put on the canvas and have to come off again.
    drawn: bool,
    /// Prices go into the change log.
    prices: bool,
}

impl State {
    pub fn new(opened: Document) -> Self {
        Self {
            before: opened,
            name: "when it was opened".into(),
            diff: None,
            revision: None,
            working: None,
            drawn: false,
            prices: false,
        }
    }
}

/// The switch for prices, where the list of changes tells of some. It is off until somebody sets it,
/// as a change log is written for others.
pub(crate) fn with_prices<V: 'static>(
    diff: &DesignDiff,
    on: bool,
    cx: &Context<V>,
    set: impl Fn(&mut V, bool) + 'static,
) -> Option<Checkbox> {
    diff.tells_prices().then(|| {
        Checkbox::new("log-prices")
            .debug_selector(|| "log-prices".into())
            .checked(on)
            .label("With prices")
            .on_change(cx.listener(move |view, on: &bool, _, cx| {
                set(view, *on);
                cx.notify();
            }))
    })
}

/// Copies the list of changes, and gives back what to say of it.
pub(crate) fn copy_log(diff: &DesignDiff, prices: bool, cx: &mut App) -> &'static str {
    let leaves_out = !prices && diff.tells_prices();
    let text = if leaves_out { diff.without_prices().to_markdown(None) } else { diff.to_markdown(None) };
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    match leaves_out {
        true => "The change log is on the clipboard, without prices.",
        false => "The change log is on the clipboard.",
    }
}

fn tone_of(change: Change) -> Tone {
    match change {
        Change::Removed => Tone::Bad,
        Change::Added => Tone::Good,
        Change::Changed => Tone::Warning,
    }
}

impl Panel {
    pub fn compare_with(&mut self, name: SharedString, before: Document, cx: &mut Context<Self>) {
        (self.compare.before, self.compare.name) = (before, name);
        (self.compare.diff, self.compare.revision) = (None, None);
        self.open(Tab::Compare, cx);
    }

    /// Compares again off the interface thread, for the newest revision only.
    pub(super) fn refresh_compare(&mut self, cx: &mut Context<Self>) {
        if !self.is_open(Tab::Compare) {
            self.show_changes(cx);
            return;
        }
        let editor = self.session.read(cx).editor();
        let revision = editor.revision();
        if self.compare.working.is_some() || self.compare.revision == Some(revision) {
            self.show_changes(cx);
            return;
        }
        self.compare.revision = Some(revision);
        let (before, after) = (self.compare.before.clone(), editor.document().clone());
        let unit = crate::settings::length_unit(cx);
        let work = cx.background_spawn(async move { compare_in(&before, &after, unit) });
        self.compare.working = Some(cx.spawn(async move |this, cx| {
            let diff = work.await;
            let _ = this.update(cx, |this, cx| {
                this.compare.working = None;
                this.compare.diff = Some(Rc::new(diff));
                // An edit made meanwhile starts it again.
                this.refresh_compare(cx);
                cx.notify();
            });
        }));
    }

    /// Rings what was added or changed on the canvas, while the panel is open.
    fn show_changes(&mut self, cx: &mut Context<Self>) {
        let on = self.is_open(Tab::Compare);
        if !on && !self.compare.drawn {
            return;
        }
        self.compare.drawn = on;
        let rings = self.compare.diff.as_ref().filter(|_| on).map(|diff| {
            let colours: HashMap<Id, Hsla> = diff
                .entries
                .iter()
                .filter_map(|e| Some((e.on_canvas()?.clone(), tone_of(e.change).colour(cx))))
                .collect();
            Rc::new(colours)
        });
        self.canvas.update(cx, |canvas, cx| {
            canvas.changed = rings;
            cx.notify();
        });
    }

    pub(super) fn comparison(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, border, hover, ring) = (theme.muted_foreground, theme.border, theme.accent, theme.ring);
        let diff = self.compare.diff.clone();
        let copy = diff.clone().filter(|d| !d.is_identical());
        let header = bar(cx)
            .child(div().text_sm().child(format!("Now, against {}", self.compare.name)))
            .child(div().flex_1())
            .when_some(copy, |el, diff| {
                el.children(with_prices(&diff, self.compare.prices, cx, |this, on| this.compare.prices = on))
                    .child(
                        Button::new("copy-changes").outline().small().label("Copy as a change log").on_click(
                            cx.listener(move |this, _, _, cx| {
                                let words = copy_log(&diff, this.compare.prices, cx);
                                this.session.update(cx, |s, cx| s.remark(words, cx));
                            }),
                        ),
                    )
            })
            .child(Button::new("from-now").outline().small().label("Compare from here on").on_click(
                cx.listener(|this, _, _, cx| {
                    let now = this.session.read(cx).document().clone();
                    this.compare_with("a moment you chose".into(), now, cx);
                }),
            ))
            .child(
                Button::new("choose-version")
                    .outline()
                    .small()
                    .label("Choose a version")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::ChooseVersion))),
            );
        let body = match diff {
            None => div().p_4().text_sm().text_color(muted).child("Comparing.").into_any_element(),
            Some(diff) if diff.is_identical() => nothing(
                Scene::NoHistory,
                "Nothing has changed",
                format!("The design is just as it was {}. Changes are listed here as you make them.", {
                    let name = &self.compare.name;
                    if name.starts_with("when") { name.to_string() } else { format!("in {name}") }
                }),
                None,
                cx,
            ),
            Some(diff) => {
                let mut rows: Vec<AnyElement> = Vec::new();
                let mut kind = None;
                for (i, entry) in diff.entries.iter().take(500).enumerate() {
                    if kind != Some(entry.kind) {
                        kind = Some(entry.kind);
                        rows.push(
                            div()
                                .px_4()
                                .pt_3()
                                .pb_1()
                                .child(eyebrow(entry.kind.heading(), cx))
                                .into_any_element(),
                        );
                    }
                    let tone = tone_of(entry.change);
                    let target = entry.on_canvas().cloned();
                    let fields = entry.fields.iter().take(12).map(|f| {
                        let shown = |t: &str| if t.is_empty() { "nothing".to_owned() } else { t.to_owned() };
                        div()
                            .flex()
                            .gap_2()
                            .text_xs()
                            .child(div().text_color(muted).child(f.label.clone()))
                            .child(
                                div()
                                    .font_family(MONO)
                                    .line_through()
                                    .text_color(muted)
                                    .child(shown(&f.before)),
                            )
                            .child(div().font_family(MONO).child(shown(&f.after)))
                    });
                    rows.push(
                        div()
                            .id(i)
                            .flex()
                            .items_start()
                            .gap_3()
                            .px_4()
                            .py_1p5()
                            .border_b_1()
                            .border_color(border.opacity(0.6))
                            .when_some(target, |el, id| {
                                el.tab_index(0)
                                    .role(Role::Button)
                                    .aria_label(format!("{} {}", entry.change.label(), entry.name))
                                    .cursor_pointer()
                                    .hover(|el| el.bg(hover))
                                    .focus_visible(|el| el.border_1().border_color(ring))
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.reveal(vec![id.clone()], cx)),
                                    )
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .gap_1p5()
                                    .w(px(84.))
                                    .h(px(20.))
                                    .text_xs()
                                    .text_color(tone.colour(cx))
                                    .child(div().size(px(6.)).rounded_full().bg(tone.colour(cx)))
                                    .child(entry.change.label()),
                            )
                            .child(
                                div().flex_none().w(px(200.)).truncate().text_sm().child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_wrap()
                                    .gap_x_4()
                                    .gap_y_0p5()
                                    .pt(px(2.))
                                    .children(fields),
                            )
                            .into_any_element(),
                    );
                }
                div()
                    .id("changes")
                    .size_full()
                    .overflow_y_scroll()
                    .child(div().px_4().pt_2().text_xs().text_color(muted).child(diff.summary()))
                    .children(rows)
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}
