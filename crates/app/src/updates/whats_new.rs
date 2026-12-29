//! What is new, shown once over the library after an update.

use gpui_kit::{
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_update::notes::Block;

use super::{News, draw_news, news_since, of};
use crate::{
    home::pieces::{icon_button, mark_tile, mono, segment, segments},
    motion::Mark,
    overlay::{self, Dismissed},
    tour::{self, Tour},
};

pub enum WhatsNewEvent {
    /// Every version there has been.
    Everything,
    /// The tour of what this version brought.
    ShowMe(&'static Tour),
}

pub struct WhatsNew {
    version: SharedString,
    before: Option<SharedString>,
    /// What came, and what was put right, by version.
    parts: [Vec<News>; 2],
    /// How many smaller things are left out here.
    more: usize,
    at: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<Dismissed> for WhatsNew {}
impl EventEmitter<WhatsNewEvent> for WhatsNew {}

impl Focusable for WhatsNew {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl WhatsNew {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let updates = of(cx);
        let updates = updates.read(cx);
        let news = news_since(updates.before(), updates.version());
        let mut parts = [Vec::new(), Vec::new()];
        let mut more = 0;
        for version in &news {
            let (short, left) = version.in_short();
            more += left;
            for (all, part) in parts.iter_mut().zip(short.parts()) {
                if !part.blocks.is_empty() {
                    all.push(part);
                }
            }
        }
        Self {
            version: updates.version().to_string().into(),
            before: updates.before().map(|v| v.to_string().into()),
            at: usize::from(parts[0].is_empty()),
            parts,
            more,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.iter().all(Vec::is_empty)
    }

    pub(super) fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.at != at && !self.parts[at].is_empty() {
            self.at = at;
            self.scroll.set_offset(Point::default());
            cx.notify();
        }
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if self.parts.iter().any(Vec::is_empty) {
            return None;
        }
        let mark = Mark::new("mark");
        let tab = |at: usize, id: &'static str, name: &str, cx: &mut Context<Self>| {
            let items = self.parts[at].iter().flat_map(|n| &n.blocks);
            let count = items.filter(|b| matches!(b, Block::Item(_))).count();
            segment(id, format!("{name}, {count}"), self.at == at, &mark, cx)
                .px_3()
                .child(name.to_owned())
                .child(div().opacity(0.6).child(count.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| this.choose(at, cx)))
        };
        Some(segments(&mark, cx).id("whats-new-tabs").child(tab(0, "whats-new-new", "New", cx)).child(tab(
            1,
            "whats-new-fixed",
            "Fixed",
            cx,
        )))
    }
}

impl Render for WhatsNew {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let was = match &self.before {
            Some(before) => format!("You had {before}. Your projects are as you left them."),
            None => "Your projects are as you left them.".into(),
        };
        let head = div()
            .flex_none()
            .pl_6()
            .pr_4()
            .py_5()
            .flex()
            .items_center()
            .gap_4()
            .border_b_1()
            .border_color(border)
            .child(mark_tile(44., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("whats-new-title")
                            .role(gpui_kit::Role::Heading)
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("What's new in {}", self.version)),
                    )
                    .child(mono(was).mt_0p5().text_color(muted)),
            )
            .children(self.render_tabs(cx))
            .child(
                icon_button("whats-new-close", Icon::Close, "Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let shown = &self.parts[self.at];
        let several = shown.len() > 1 || shown.first().is_some_and(|n| n.version != self.version);
        let notes = div().px_6().pt_4().pb_6().flex().flex_col().gap_5().children(shown.iter().map(|news| {
            div()
                .when(several, |el| {
                    el.child(
                        div()
                            .pb_1p5()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(news.version.clone()),
                    )
                })
                .child(draw_news(news, cx))
        }));
        let more = match self.more {
            0 => None,
            1 => Some("One smaller thing is under All versions.".to_owned()),
            n => Some(format!("{n} smaller things are under All versions.")),
        };
        let notes = notes.children(more.map(|more| div().text_sm().text_color(muted).child(more)));
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("whats-new-notes")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(notes),
            )
            .vertical_scrollbar(&self.scroll);
        let foot = div()
            .flex_none()
            .px_6()
            .py_4()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .border_t_1()
            .border_color(border)
            .child(
                Button::new("whats-new-all")
                    .ghost()
                    .label("All versions")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(WhatsNewEvent::Everything))),
            )
            .children(tour::for_version(&self.version).map(|tour| {
                Button::new("whats-new-show")
                    .debug_selector(|| "whats-new-show".into())
                    .primary()
                    .label("Show me")
                    .tooltip("Try the new things on a small sample. It takes a minute")
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(WhatsNewEvent::ShowMe(tour))))
            }))
            .child(
                Button::new("whats-new-done")
                    .outline()
                    .label("Continue")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let card = overlay::card("whats-new", "What's new", cx)
            .w(px(680.))
            .h(px(620.))
            .flex()
            .flex_col()
            .child(head)
            .child(body)
            .child(foot);
        overlay::veil("whats-new-veil", card, &self.focus, cx)
    }
}
