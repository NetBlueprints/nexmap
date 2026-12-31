//! Help on screen: the shortcut sheet, the glossary, and About.

use std::ops::Range;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};

use super::{GLOSSARY, GUIDE, Package, packages};
use crate::{
    assets::icon,
    home::pieces::{mark_tile, mono, nothing, quiet, scrolls},
    overlay::{self, Dismissed},
    palette::commands::{Command, Scope},
    settings::keymap,
    theme::MONO,
    ui::{Tone, badge, eyebrow, key_cap},
    updates::{all_news, draw_news},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpPage {
    Shortcuts,
    Glossary,
    News,
    About,
    Licences,
}

impl HelpPage {
    pub(crate) const ALL: [(Self, Icon, &'static str); 5] = [
        (Self::Shortcuts, Icon::Keyboard, "Keyboard shortcuts"),
        (Self::Glossary, Icon::Docs, "Glossary"),
        (Self::News, Icon::Star, "What's new"),
        (Self::About, Icon::Info, "About NexMap"),
        (Self::Licences, Icon::File, "Licences"),
    ];

    fn label(self) -> &'static str {
        Self::ALL.iter().find(|(page, ..)| *page == self).map_or("", |(.., label)| label)
    }
}

pub struct Help {
    page: HelpPage,
    search: Entity<InputState>,
    /// The package whose licence is open.
    open: Option<&'static Package>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    list: UniformListScrollHandle,
    _typing: Subscription,
}

impl EventEmitter<Dismissed> for Help {}

impl Focusable for Help {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

/// What the pointer does, which no shortcut list would say.
pub(crate) const BY_HAND: [(&str, &str); 9] = [
    ("Scroll, or drag with two fingers", "Move the view"),
    ("Space and drag, or drag with the right button", "Move the view"),
    ("Ctrl or Command and scroll, or pinch", "Zoom"),
    ("Double-click it", "Change a name, also of a room or a rack"),
    ("Click with the right button", "Open the menu of what is there"),
    ("Shift and drag from an empty place, in the racks", "Choose racks in a box"),
    ("Double-click an empty place", "Add a device"),
    ("Alt while dragging", "Place freely, off the grid"),
    ("Drag it by the middle", "Bend a link"),
];

impl Help {
    pub fn new(page: HelpPage, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search help"));
        let typing = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.open = None;
                this.scroll.set_offset(Point::default());
                this.list.scroll_to_item(0, ScrollStrategy::Top);
                // About has nothing to look through, and the words are most likely wanted.
                if this.page == HelpPage::About && !this.search.read(cx).value().is_empty() {
                    this.page = HelpPage::Glossary;
                }
                cx.notify();
            }
        });
        crate::settings::observe(cx, |_, _| {});
        Self {
            page,
            search,
            open: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            list: UniformListScrollHandle::new(),
            _typing: typing,
        }
    }

    pub fn page(&self) -> HelpPage {
        self.page
    }

    pub fn show(&mut self, page: HelpPage, cx: &mut Context<Self>) {
        (self.page, self.open) = (page, None);
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// Opens the licence of a package, by its name.
    pub fn open_licence(&mut self, name: &str, cx: &mut Context<Self>) {
        self.show(HelpPage::Licences, cx);
        self.open = packages().iter().find(|p| p.name == name);
    }

    fn words(&self, cx: &App) -> Vec<String> {
        self.search.read(cx).value().to_lowercase().split_whitespace().map(str::to_owned).collect()
    }

    fn render_shortcuts(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words(cx);
        let hit = |text: String| {
            let text = text.to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        };
        let line = |keys: Vec<AnyElement>, title: SharedString, cx: &App| {
            div()
                .min_h(px(30.))
                .py_1()
                .flex()
                .items_center()
                .gap_3()
                .border_b_1()
                .border_color(cx.theme().table_row_border)
                .child(div().flex_1().min_w_0().child(title))
                .children(keys)
        };
        let mut blocks: Vec<AnyElement> = Vec::new();
        for scope in Scope::ALL {
            let rows: Vec<_> = Command::offered(cx)
                .filter(|c| c.scope == scope && hit(format!("{} {} {}", c.title, c.also, scope.label())))
                .filter_map(|c| {
                    let keys = keymap::keys_for(&*(c.action)(), cx);
                    let keys: Vec<_> =
                        keys.iter().take(2).map(|k| key_cap(k, cx).into_any_element()).collect();
                    (!keys.is_empty()).then(|| line(keys, c.title.into(), cx))
                })
                .collect();
            if rows.is_empty() {
                continue;
            }
            blocks.push(
                div()
                    .pt_5()
                    .child(div().pb_1p5().child(eyebrow(scope.label(), cx)))
                    .child(
                        // Two columns, each read from the top down.
                        div().flex().gap_8().map(|el| {
                            let half = if narrow { rows.len() } else { rows.len().div_ceil(2) };
                            let mut rows = rows.into_iter();
                            let first: Vec<_> = rows.by_ref().take(half).collect();
                            el.child(div().flex_1().min_w_0().children(first))
                                .when(!narrow, |el| el.child(div().flex_1().min_w_0().children(rows)))
                        }),
                    )
                    .into_any_element(),
            );
        }
        let by_hand: Vec<_> = BY_HAND
            .iter()
            .filter(|(how, what)| hit(format!("{how} {what} mouse pointer")))
            .map(|(how, what)| line(vec![quiet(*how, cx).into_any_element()], (*what).into(), cx))
            .collect();
        if !by_hand.is_empty() {
            blocks.push(
                div()
                    .pt_5()
                    .child(div().pb_1p5().child(eyebrow("Mouse and touchpad", cx)))
                    .children(by_hand)
                    .into_any_element(),
            );
        }
        if blocks.is_empty() {
            return none("No shortcut by that name", cx);
        }
        div().px_6().pb_6().children(blocks).into_any_element()
    }

    fn render_glossary(&self, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words(cx);
        let mut found: Vec<_> = GLOSSARY
            .iter()
            .filter_map(|w| {
                let (word, meaning) = (w.word.to_lowercase(), w.meaning.to_lowercase());
                let all = |text: &str| words.iter().all(|w| text.contains(w.as_str()));
                all(&format!("{word} {meaning}")).then(|| (!all(&word), w))
            })
            .collect();
        // The word itself comes before others that mention it.
        found.sort_by_key(|(mentions, _)| *mentions);
        if found.is_empty() {
            return none("That word is not here", cx);
        }
        div()
            .px_6()
            .py_2()
            .children(found.into_iter().map(|(_, word)| {
                div()
                    .py_3()
                    .flex()
                    .gap_5()
                    .border_b_1()
                    .border_color(cx.theme().table_row_border)
                    .child(div().w(px(150.)).flex_none().font_weight(FontWeight::MEDIUM).child(word.word))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_height(relative(1.5))
                            .text_color(cx.theme().foreground.opacity(0.85))
                            .child(word.meaning),
                    )
            }))
            .into_any_element()
    }

    fn render_news(&self, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words(cx);
        let here = env!("CARGO_PKG_VERSION");
        let found: Vec<_> = all_news().iter().filter(|news| news.mentions(&words)).collect();
        if found.is_empty() {
            return none("No version speaks of that", cx);
        }
        let border = cx.theme().border;
        div()
            .px_6()
            .pb_6()
            .children(found.into_iter().enumerate().map(|(i, news)| {
                div()
                    .py_5()
                    .when(i > 0, |el| el.border_t_1().border_color(border))
                    .child(
                        div()
                            .pb_2()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(news.version.clone()),
                            )
                            .when(news.version == here, |el| {
                                el.child(badge(Tone::Info, "You have this", cx))
                            }),
                    )
                    .child(draw_news(news, cx))
            }))
            .into_any_element()
    }

    fn render_about(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let good = Tone::Good.colour(cx);
        let fact = |glyph: Icon, title: &'static str, text: &'static str| {
            div()
                .flex()
                .gap_3()
                .py_3p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(icon(glyph).size(px(16.)).mt(px(2.)).flex_none().text_color(muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::MEDIUM).child(title))
                        .child(quiet(text, cx).mt_0p5().line_height(relative(1.5))),
                )
        };
        let from_store = crate::updates::existing(cx).is_some_and(|u| u.read(cx).is_from_store());
        let system = format!("{} · {}", std::env::consts::OS, std::env::consts::ARCH);
        div()
            .p_6()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .pb_6()
                    .child(mark_tile(56., cx))
                    .child(
                        div()
                            .flex_1()
                            .child(div().text_size(px(24.)).font_weight(FontWeight::SEMIBOLD).child("NexMap"))
                            .child(
                                div().text_color(muted).child("Draw your network. See it think."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(mono(format!("Version {}", env!("CARGO_PKG_VERSION"))))
                            .child(mono(system).text_color(muted)),
                    ),
            )
            .child(
                div()
                    .mb_5()
                    .px_4()
                    .py_3p5()
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(good.opacity(0.35))
                    .child(div().size(px(8.)).flex_none().rounded_full().bg(good))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div().font_weight(FontWeight::MEDIUM).child("What you draw stays on this computer"),
                            )
                            .child(
                                quiet(
                                    if from_store {
                                        "There is no account, no cloud and no telemetry. NexMap connects to nothing. The Microsoft Store brings new versions, often later than the download page."
                                    } else {
                                        "There is no account, no cloud and no telemetry. NexMap connects to one place only, GitHub, to look for new versions, and only if you say so."
                                    },
                                    cx,
                                )
                                .mt_0p5()
                                .line_height(relative(1.5)),
                            ),
                    ),
            )
            .child(fact(
                Icon::File,
                "Your projects are files",
                "Each one is a .nexmap file in your library folder. Copy, move and back them up as you like. Protected ones are encrypted with your password.",
            ))
            .child(fact(
                Icon::Docs,
                "Free and open",
                "NexMap is under the MIT licence: use it, change it and share it, for work too.",
            ))
            .child(fact(
                Icon::Info,
                "Names of products",
                "They are here only to say what something is, and belong to their owners. None of them supports NexMap.",
            ))
            .child(
                fact(
                    Icon::Container,
                    "Built from",
                    "Open-source packages, each under its own licence. The typefaces are Geist and Geist Mono.",
                )
                .items_center()
                .child(
                    Button::new("see-licences")
                        .outline()
                        .small()
                        .label(format!("{} licences", packages().len()))
                        .on_click(cx.listener(|this, _, _, cx| this.show(HelpPage::Licences, cx))),
                ),
            )
            .into_any_element()
    }

    fn render_licences(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let words = self.words(cx);
        let found: Vec<&'static Package> = packages()
            .iter()
            .filter(|p| {
                let text = format!("{} {} {}", p.name, p.licence, p.authors).to_lowercase();
                words.iter().all(|w| text.contains(w.as_str()))
            })
            .collect();
        if found.is_empty() {
            return none("No package by that name", cx);
        }
        let list = uniform_list(
            "licences",
            found.len(),
            cx.processor(move |_: &mut Self, range: Range<usize>, _, cx| {
                let (muted, ring) = (cx.theme().muted_foreground, cx.theme().ring);
                range
                    .filter_map(|i| found.get(i).map(|p| (i, *p)))
                    .map(|(i, package)| {
                        div()
                            .id(i)
                            .role(gpui_kit::Role::Button)
                            .aria_label(format!("{} {}, {}", package.name, package.version, package.licence))
                            .tab_index(0)
                            .w_full()
                            .h(px(34.))
                            .px_6()
                            .flex()
                            .items_center()
                            .gap_3()
                            .border_1()
                            .border_color(ring.opacity(0.))
                            .cursor_pointer()
                            .hover(|el| el.bg(cx.theme().muted))
                            .focus_visible(|el| el.border_color(ring))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(package.name),
                            )
                            .child(mono(package.version).w(px(90.)).flex_none().truncate().text_color(muted))
                            .child(quiet(package.licence, cx).w(px(200.)).flex_none().truncate())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open = Some(package);
                                this.scroll.set_offset(Point::default());
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect()
            }),
        );
        scrolls(list, &self.list).into_any_element()
    }
}

/// What a search shows when it finds nothing.
fn none(title: &'static str, cx: &App) -> AnyElement {
    nothing(Scene::NoMatches, title, "Try another word for it.", cx).into_any_element()
}

impl Render for Help {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(960.);
        let page = self.page;
        let nav = HelpPage::ALL.map(|(to, glyph, label)| {
            overlay::nav_item(format!("help-{label}"), glyph, label, to == page, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.show(to, cx)))
                .into_any_element()
        });
        // Last and apart, because it leaves the app.
        let guide = div()
            .mt_auto()
            .child(
                div().flex().child(
                    Button::new("help-guide")
                        .ghost()
                        .small()
                        .icon(icon(Icon::External))
                        .label("Read the guide")
                        .accessibility_label("Read the guide. It opens in your browser")
                        .on_click(|_, _, cx| cx.open_url(GUIDE)),
                ),
            )
            .child(quiet("Opens in your browser.", cx).px_2().pt_1())
            .into_any_element();
        let (title, actions, body): (SharedString, _, _) = match (page, self.open) {
            (HelpPage::Licences, Some(package)) => {
                let back = Button::new("licence-back")
                    .ghost()
                    .small()
                    .icon(icon(Icon::ArrowLeft))
                    .label("All licences")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open = None;
                        cx.notify();
                    }))
                    .into_any_element();
                let text = div()
                    .p_6()
                    .font_family(MONO)
                    .text_xs()
                    .line_height(relative(1.6))
                    .child(package.text())
                    .into_any_element();
                (package.name.into(), Some(back), text)
            }
            (HelpPage::Licences, None) => {
                // This one scrolls by itself, because it is long.
                let list = self.render_licences(cx);
                let list =
                    div().h(px(581.)).max_h(window.viewport_size().height * 0.92 - px(60.)).child(list);
                (page.label().into(), None, list.into_any_element())
            }
            (HelpPage::Shortcuts, _) => {
                let change = Button::new("change-shortcuts")
                    .ghost()
                    .small()
                    .label("Change in Settings")
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(crate::keys::OpenSettings), cx);
                    })
                    .into_any_element();
                (page.label().into(), Some(change), self.render_shortcuts(narrow, cx))
            }
            (HelpPage::Glossary, _) => (page.label().into(), None, self.render_glossary(cx)),
            (HelpPage::News, _) => {
                let check = Button::new("news-check")
                    .ghost()
                    .small()
                    .label("Check for updates")
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(crate::keys::CheckForUpdates), cx);
                    })
                    .into_any_element();
                (page.label().into(), Some(check), self.render_news(cx))
            }
            (HelpPage::About, _) => {
                let report = Button::new("about-report")
                    .ghost()
                    .small()
                    .label("Report a problem")
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(crate::keys::ReportProblem), cx);
                    })
                    .into_any_element();
                (page.label().into(), Some(report), self.render_about(cx))
            }
        };
        overlay::Panel {
            name: "help",
            label: "Help",
            title,
            search: Some(self.search.clone()),
            nav: nav.into_iter().chain([guide]).collect(),
            actions,
            body,
            focus: self.focus.clone(),
            scroll: self.scroll.clone(),
        }
        .render(cx)
    }
}
