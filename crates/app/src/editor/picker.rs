//! A search box over a list, for choosing one thing by typing part of its name.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState, MoveDown, MoveUp},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;

use super::library::{fit, meant};
use crate::{assets::icon, theme::MONO};

pub struct Choice {
    pub key: SharedString,
    pub icon: Option<Icon>,
    pub title: SharedString,
    /// A quieter second part, such as an address.
    pub detail: SharedString,
    /// Words that find it besides the title and detail, in lower case.
    pub also: String,
    /// Offered only once something is typed, so that it does not crowd the rest.
    pub deep: bool,
}

pub enum PickerEvent {
    Picked(SharedString),
    Dismissed,
}

pub struct Picker {
    input: Entity<InputState>,
    choices: Vec<Choice>,
    found: Vec<usize>,
    at: usize,
    empty: SharedString,
    label: SharedString,
    /// Rows shown before the list scrolls.
    rows: usize,
    scroll: UniformListScrollHandle,
    _typing: Subscription,
}

impl EventEmitter<PickerEvent> for Picker {}

impl Focusable for Picker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

const ROW: Pixels = px(34.);

/// Which choices fit what was typed, in small letters, the best first.
pub(super) fn found(choices: &[Choice], typed: &str) -> Vec<usize> {
    let words: Vec<&str> = typed.split_whitespace().collect();
    let mut found: Vec<((usize, u8), usize)> = choices
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let title = c.title.to_lowercase();
            let detail = c.detail.to_lowercase();
            let hit = |w: &&str| title.contains(*w) || detail.contains(*w) || c.also.contains(*w);
            let offered = !(c.deep && words.is_empty());
            // What is called just that comes first.
            (offered && words.iter().all(hit)).then(|| {
                let typed = typed.trim();
                ((meant(&c.key, typed), fit(&c.title, &c.also, typed)), i)
            })
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, i)| i).collect()
}

impl Picker {
    pub fn new(
        choices: Vec<Choice>,
        placeholder: &'static str,
        empty: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let typing = cx.subscribe(&input, |this, _, event, cx| match event {
            InputEvent::Change => this.search(cx),
            InputEvent::PressEnter { .. } => this.pick(this.at, cx),
            _ => {}
        });
        let mut this = Self {
            input,
            choices,
            found: Vec::new(),
            at: 0,
            empty: empty.into(),
            label: placeholder.into(),
            rows: 8,
            scroll: UniformListScrollHandle::new(),
            _typing: typing,
        };
        this.search(cx);
        this
    }

    /// Opens on what is chosen now, so that it is in sight.
    pub fn starting_at(mut self, key: &str) -> Self {
        let at = self.found.iter().position(|i| self.choices.get(*i).is_some_and(|c| c.key == key));
        if let Some(at) = at {
            self.at = at;
            self.scroll.scroll_to_item(at, ScrollStrategy::Center);
        }
        self
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).value().to_lowercase();
        self.found = found(&self.choices, &typed);
        self.at = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(last) = self.found.len().checked_sub(1) {
            self.at = self.at.saturating_add_signed(by).min(last);
            self.scroll.scroll_to_item(self.at, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn pick(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(choice) = self.found.get(at).and_then(|i| self.choices.get(*i)) {
            cx.emit(PickerEvent::Picked(choice.key.clone()));
        }
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border, hover) = (theme.muted_foreground, theme.border, theme.accent);
        let height = ROW * self.found.len().clamp(1, self.rows) as f32;
        div()
            .id("picker")
            .occlude()
            .flex()
            .flex_col()
            .w(px(300.))
            .bg(theme.popover)
            .border_1()
            .border_color(border)
            .rounded(theme.radius_lg)
            .shadow_lg()
            .overflow_hidden()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step(1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|_, _: &gpui_kit::component::input::Escape, _, cx| {
                cx.emit(PickerEvent::Dismissed);
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismissed)))
            .child(
                div().px_1().py_1().border_b_1().border_color(border).child(
                    Input::new(&self.input)
                        .appearance(false)
                        .small()
                        .aria_label(self.label.clone())
                        .prefix(icon(Icon::Search).small().text_color(muted)),
                ),
            )
            .when(self.found.is_empty(), |el| {
                el.child(div().px_3().py_3().text_sm().text_color(muted).child(self.empty.clone()))
            })
            .when(!self.found.is_empty(), |el| {
                el.child(
                    uniform_list(
                        "choices",
                        self.found.len(),
                        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                            range
                                .filter_map(|row| {
                                    let choice = this.choices.get(*this.found.get(row)?)?;
                                    let here = row == this.at;
                                    Some(
                                        div()
                                            .id(row)
                                            .h(ROW)
                                            .w_full()
                                            .px_3()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .text_sm()
                                            .role(Role::ListBoxOption)
                                            .aria_label(choice.title.clone())
                                            .aria_selected(here)
                                            .when(here, |el| el.bg(hover))
                                            .hover(|el| el.bg(hover))
                                            .children(choice.icon.map(|i| icon(i).small().text_color(muted)))
                                            .child(div().truncate().child(choice.title.clone()))
                                            .child(
                                                div()
                                                    .ml_auto()
                                                    .flex_none()
                                                    .max_w(px(120.))
                                                    .truncate()
                                                    .font_family(MONO)
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(choice.detail.clone()),
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| this.pick(row, cx))),
                                    )
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&self.scroll)
                    .h(height),
                )
            })
    }
}
