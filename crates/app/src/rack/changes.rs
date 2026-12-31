//! What has changed in a rack design since an earlier version: the racks then and now,
//! and a list of the differences.

use std::rc::Rc;

use gpui_kit::{
    component::{ActiveTheme as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_model::{Document, Id, LocationKind};
use nexmap_plan::diff::{Change, DesignDiff, DiffKind, compare};

use super::{
    bits::tool,
    picture::{RackRow, cut_down},
};
use crate::{
    editor::{Session, copy_log, with_prices},
    home::pieces::{nothing, quiet},
    overlay::{self, Dismissed},
    theme::MONO,
    ui::{Tone, eyebrow},
};

/// The most differences that are listed.
const MOST: usize = 500;

/// Show this device, cable or rack.
pub struct ShowChange(pub Id);

pub struct Changes {
    name: SharedString,
    then: Rc<RackRow>,
    now: Rc<RackRow>,
    diff: Option<Rc<DesignDiff>>,
    session: Entity<Session>,
    /// Prices go into the change log.
    prices: bool,
    focus: FocusHandle,
    _thinking: Task<()>,
}

impl EventEmitter<Dismissed> for Changes {}
impl EventEmitter<ShowChange> for Changes {}

impl Focusable for Changes {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Changes {
    pub fn new(
        name: SharedString,
        before: Document,
        session: Entity<Session>,
        cx: &mut Context<Self>,
    ) -> Self {
        let after = session.read(cx).document().clone();
        let picture = |design: &Document| Rc::new(RackRow::new(&cut_down(design), false));
        let (then, now) = (picture(&before), picture(&after));
        let work = cx.background_spawn(async move { compare(&before, &after) });
        let thinking = cx.spawn(async move |this, cx| {
            let diff = work.await;
            let _ = this.update(cx, |this: &mut Self, cx| {
                this.diff = Some(Rc::new(diff));
                cx.notify();
            });
        });
        Self {
            name,
            then,
            now,
            diff: None,
            session,
            prices: false,
            focus: cx.focus_handle(),
            _thinking: thinking,
        }
    }

    fn list(&self, diff: &DesignDiff, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let (muted, border, hover, ring) =
            (theme.muted_foreground, theme.table_row_border, theme.accent, theme.ring);
        let mut rows = Vec::new();
        let mut kind = None;
        for (i, entry) in diff.entries.iter().take(MOST).enumerate() {
            if kind != Some(entry.kind) {
                kind = Some(entry.kind);
                let heading = div().px_5().pt_4().pb_1().child(eyebrow(entry.kind.heading(), cx));
                rows.push(heading.into_any_element());
            }
            let tone = match entry.change {
                Change::Removed => Tone::Bad,
                Change::Added => Tone::Good,
                Change::Changed => Tone::Warning,
            };
            let place = self.session.read(cx).document().locations.get(entry.id.as_str());
            let there = match entry.kind {
                DiffKind::Device | DiffKind::Cable | DiffKind::Rack => entry.change != Change::Removed,
                DiffKind::Location => place.is_some_and(|l| l.kind == LocationKind::Room),
                _ => false,
            };
            let target = there.then(|| entry.id.clone());
            let fields = entry.fields.iter().take(12).map(|f| {
                let shown = |t: &str| if t.is_empty() { "nothing".to_owned() } else { t.to_owned() };
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x_2()
                    .text_xs()
                    .child(div().text_color(muted).child(f.label.clone()))
                    .child(div().font_family(MONO).line_through().text_color(muted).child(shown(&f.before)))
                    .child(div().font_family(MONO).child(shown(&f.after)))
            });
            rows.push(
                div()
                    .id(i)
                    .debug_selector(|| format!("rack-change-{}", entry.name))
                    .px_5()
                    .py_2()
                    .border_1()
                    .border_color(transparent_black())
                    .border_b_1()
                    .border_color(border)
                    .when_some(target, |el, id| {
                        el.tab_index(0)
                            .role(Role::Button)
                            .aria_label(format!("{} {}", entry.change.label(), entry.name))
                            .cursor_pointer()
                            .hover(|el| el.bg(hover))
                            .focus_visible(|el| el.border_color(ring))
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ShowChange(id.clone()))))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(tone.colour(cx))
                                    .child(entry.change.label()),
                            ),
                    )
                    .children(fields)
                    .into_any_element(),
            );
        }
        let more = diff.entries.len().saturating_sub(MOST);
        if more > 0 {
            rows.push(div().px_5().py_3().child(quiet(format!("And {more} more."), cx)).into_any_element());
        }
        rows
    }
}

impl Render for Changes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let ground = cx.theme().muted.opacity(0.55);
        let diff = self.diff.clone();
        let same = diff.as_ref().is_some_and(|d| d.is_identical());
        let copy = diff.clone().filter(|_| !same);
        let summary = diff.as_ref().map(|d| d.summary());
        let picture = |label: &'static str, row: &Rc<RackRow>, cx: &App| {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .p_4()
                .child(eyebrow(label, cx))
                .child(div().flex_1().min_h_0().pt_2().child(row.clone().picture(12.)))
        };
        let body = match &diff {
            None => div().p_6().text_sm().child("Comparing.").into_any_element(),
            Some(_) if same => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(nothing(
                    Scene::NoHistory,
                    "Nothing has changed",
                    "The racks are just as they were then.",
                    cx,
                ))
                .into_any_element(),
            Some(diff) => {
                let list = self.list(diff, cx);
                div()
                    .size_full()
                    .flex()
                    .child(
                        div()
                            .w(relative(0.46))
                            .h_full()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .bg(ground)
                            .border_r_1()
                            .border_color(border)
                            .child(picture("Then", &self.then, cx))
                            .child(div().h(px(1.)).bg(border))
                            .child(picture("Now", &self.now, cx)),
                    )
                    .child(
                        div()
                            .id("rack-changes-list")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .pb_4()
                            .children(list),
                    )
                    .into_any_element()
            }
        };
        let tall = (f32::from(overlay::space(window, cx).height) - 32.).min(680.);
        let card = overlay::card("rack-changes", "What has changed", cx)
            .w(px(980.))
            .h(px(tall))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .pl_5()
                    .pr_4()
                    .py_3()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("What has changed"),
                            )
                            .child(
                                quiet(
                                    match summary {
                                        Some(words) if !same => format!("Since {}. {words}", self.name),
                                        _ => format!("Since {}", self.name),
                                    },
                                    cx,
                                )
                                .truncate(),
                            ),
                    )
                    .when_some(copy, |el, diff| {
                        el.children(with_prices(&diff, self.prices, cx, |this, on| this.prices = on)).child(
                            Button::new("rack-changes-copy")
                                .outline()
                                .label("Copy as a change log")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let words = copy_log(&diff, this.prices, cx);
                                    this.session.update(cx, |s, cx| s.remark(words, cx));
                                    cx.emit(Dismissed);
                                })),
                        )
                    })
                    .child(
                        tool("rack-changes-close", Icon::Close, "Close", false)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    ),
            )
            .child(div().flex_1().min_h_0().child(body));
        overlay::veil("rack-changes-veil", card, &self.focus, cx)
    }
}
