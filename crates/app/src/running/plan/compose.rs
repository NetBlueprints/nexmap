//! A Docker Compose file, looked at before anything of it is taken in.

use std::{collections::HashSet, path::PathBuf};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{InputEvent, Textarea, TextareaState},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
pub use nexmap_import::looks_like_compose;
use nexmap_import::{Compose, ComposePort, read_compose};
use nexmap_model::{Document, Id, Protocol, Target};
use nexmap_running::plan::{Design, Is, Key, can_carry};

use super::screen::symbol;
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{
        Session,
        fields::{Pick, choice},
    },
    home::pieces::{icon_button, quiet},
    overlay::{self, Dismissed},
    theme::{MONO, Signal},
    transfer::guard,
    ui::eyebrow,
};

/// The services that were added.
pub struct ComposeAdded(pub Vec<Id>);

/// Asks for the text of a file or the file itself, shows what is in it, and adds what is
/// ticked. Nothing is kept of what was not.
pub struct ComposeView {
    session: Entity<Session>,
    text: Entity<TextareaState>,
    /// What came of the last look, or why nothing did.
    found: Option<Result<Compose, SharedString>>,
    file: Option<SharedString>,
    chosen: HashSet<usize>,
    /// What they are to run on.
    on: Option<Target>,
    places: Vec<(Target, SharedString)>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    looking: Task<()>,
    _events: Subscription,
}

impl EventEmitter<Dismissed> for ComposeView {}
impl EventEmitter<ComposeAdded> for ComposeView {}

impl Focusable for ComposeView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Everything a service could run on, with where that is, engines for containers first.
fn places(document: &Document) -> Vec<(Target, SharedString)> {
    let design = Design::new(document);
    let mut out: Vec<(bool, Target, SharedString)> = Vec::new();
    for (i, thing) in design.things.iter().enumerate() {
        let holds = matches!(thing.is, Is::Host | Is::Machine(_)) && can_carry(&thing.key);
        if !holds || thing.folded.is_some() || matches!(thing.key, Key::Nowhere | Key::Internet) {
            continue;
        }
        let own = thing.system.map_or(&thing.key, |s| &design.things[s].key);
        let Some(target) = own.target() else { continue };
        let mut names: Vec<String> =
            design.above(i).iter().rev().map(|i| design.things[*i].name.to_string()).collect();
        names.push(thing.name.to_string());
        let engine = matches!(thing.slug, "docker" | "podman" | "kubernetes" | "k3s");
        out.push((!engine, target, names.join(" › ").into()));
    }
    out.sort_by_key(|(plain, ..)| *plain);
    out.into_iter().map(|(_, target, name)| (target, name)).collect()
}

fn key_of(target: &Target) -> String {
    format!("{}:{}", target.kind.as_str(), target.id.as_ref().map_or("", Id::as_str))
}

fn port_words(port: &ComposePort) -> String {
    let udp = if port.protocol == Protocol::Udp { "/udp" } else { "" };
    match (port.outside, port.inside) {
        (Some((first, last)), _) if first != last => format!("{first}-{last}{udp}"),
        (Some((first, _)), _) => format!("{first}{udp}"),
        (None, Some(inside)) => format!("{inside}{udp} inside"),
        _ => String::new(),
    }
}

impl ComposeView {
    pub fn new(
        session: Entity<Session>,
        on: Option<Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let places = places(session.read(cx).document());
        let on = on
            .filter(|t| places.iter().any(|(p, _)| p == t))
            .or_else(|| places.first().map(|(target, _)| target.clone()));
        let text = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(
                "services:\n  photos:\n    image: ghcr.io/immich-app/immich-server\n    ports: [\"2283:2283\"]\n    depends_on: [database]",
            )
        });
        let events = cx.subscribe(&text, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.look(cx);
            }
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        Self {
            session,
            text,
            found: None,
            file: None,
            chosen: HashSet::new(),
            on,
            places,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            looking: Task::ready(()),
            _events: events,
        }
    }

    /// Takes over a text that was pasted elsewhere.
    pub fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |input, cx| input.set_value(text, window, cx));
        self.look(cx);
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        self.file = None;
        let text = self.text.read(cx).value().to_string();
        if text.trim().is_empty() {
            (self.found, self.looking) = (None, Task::ready(()));
            return cx.notify();
        }
        self.read(async move { Ok(text.into_bytes()) }, cx);
    }

    /// Reads a file somebody chose or dropped.
    pub fn read_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.read(async move { crate::transfer::read_bytes(&path) }, cx);
        self.file = Some(name.into());
        cx.notify();
    }

    fn read(
        &mut self,
        bytes: impl Future<Output = Result<Vec<u8>, String>> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let work = cx.background_spawn(async move {
            let bytes = bytes.await?;
            guard(|| read_compose(&bytes).map_err(|why| why.to_string()))
        });
        self.looking = cx.spawn(async move |this, cx| {
            let found: Result<Compose, SharedString> = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(compose) = &found {
                    this.chosen = (0..compose.services.len()).collect();
                }
                this.found = Some(found);
                cx.notify();
            });
        });
    }

    fn choose_file(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Read this file".into()),
        });
        cx.spawn(async move |this, cx| {
            let said = match chosen.await {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.into_iter().next() else { return };
                    let _ = this.update(cx, |this, cx| this.read_file(path, cx));
                    return;
                }
                Ok(Err(_)) => "Your system could not show its file window. Drop the file here, or paste it.",
                _ => return,
            };
            let _ = this.update(cx, |this, cx| {
                this.found = Some(Err(said.into()));
                cx.notify();
            });
        })
        .detach();
    }

    /// Adds what is ticked, as one step.
    pub fn add(&mut self, cx: &mut Context<Self>) {
        let Some(Ok(compose)) = &self.found else { return };
        let (compose, chosen, on) = (compose.clone(), self.chosen.clone(), self.on.clone());
        if chosen.is_empty() {
            return;
        }
        let mut made = Vec::new();
        let done = self.session.update(cx, |session, cx| {
            session.edit("Add from a Compose file", cx, |document| {
                made = compose.apply(document, &chosen, on.as_ref());
            })
        });
        if done {
            audio::play(Sound::Success, cx);
            cx.emit(ComposeAdded(made));
        } else {
            cx.emit(Dismissed);
        }
    }

    /// What was found, for tests: names, and why nothing was.
    pub fn seen(&self) -> Option<Result<Vec<String>, SharedString>> {
        let names = |c: &Compose| c.services.iter().map(|s| s.name.clone()).collect();
        self.found.as_ref().map(|found| found.as_ref().map(names).map_err(Clone::clone))
    }

    fn list(&self, compose: &Compose, cx: &mut Context<Self>) -> Div {
        let (muted, border) = (cx.theme().muted_foreground, cx.theme().border);
        let rows: Vec<_> = compose
            .services
            .iter()
            .enumerate()
            .map(|(i, service)| {
                let on = self.chosen.contains(&i);
                let (slug, group) = service.kind.map_or(("other", "other"), |k| (k.slug, k.group.slug()));
                let known = service.kind.map_or("Something of your own", |k| k.name);
                let ports: Vec<String> =
                    service.ports.iter().map(port_words).filter(|p| !p.is_empty()).collect();
                let needs: Vec<&str> = service
                    .needs
                    .iter()
                    .filter_map(|n| Some(compose.services.get(n.on)?.name.as_str()))
                    .collect();
                let mut about = vec![known.to_owned()];
                if !needs.is_empty() {
                    about.push(format!("needs {}", needs.join(", ")));
                }
                if !service.folders.is_empty() {
                    let n = service.folders.len();
                    about.push(format!("{n} {}", if n == 1 { "folder" } else { "folders" }));
                }
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .when(i > 0, |el| el.border_t_1())
                    .border_color(border)
                    .child(
                        Checkbox::new(("compose-take", i))
                            .checked(on)
                            .accessibility_label(format!("Add {}", service.name))
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                if *on {
                                    this.chosen.insert(i)
                                } else {
                                    this.chosen.remove(&i)
                                };
                                cx.notify();
                            })),
                    )
                    .child(symbol(slug, group, 22., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().truncate().child(service.name.clone()))
                            .child(div().text_xs().text_color(muted).truncate().child(about.join(" · "))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(150.))
                            .truncate()
                            .font_family(MONO)
                            .text_xs()
                            .text_color(muted)
                            .child(ports.join(", ")),
                    )
            })
            .collect();
        div().rounded(cx.theme().radius).border_1().border_color(border).children(rows)
    }
}

impl Render for ComposeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let warning = Signal::of(cx).warning;
        let count = self.chosen.len();
        let (list, left, problem) = match &self.found {
            Some(Ok(compose)) => (Some(self.list(compose, cx)), compose.left_out.clone(), None),
            Some(Err(why)) => (None, Vec::new(), Some(why.clone())),
            None => (None, Vec::new(), None),
        };
        let ready = list.is_some() && count > 0;
        let picks: Vec<Pick> = std::iter::once(Pick::new("", "No machine yet"))
            .chain(self.places.iter().map(|(target, name)| Pick::new(key_of(target), name.clone())))
            .collect();
        let now = self.on.as_ref().map(key_of).unwrap_or_default();
        let view = cx.entity().downgrade();
        let place = choice("compose-on", "They run on", Some(now.into()), picks, cx, move |key, _, cx| {
            let _ = view.update(cx, |this, cx| {
                this.on = this.places.iter().map(|(t, _)| t).find(|t| key_of(t) == key.as_ref()).cloned();
                cx.notify();
            });
        });
        let head = div()
            .flex_none()
            .h(px(56.))
            .pl_5()
            .pr_3()
            .flex()
            .items_center()
            .gap_3()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("compose-title")
                            .role(Role::Heading)
                            .aria_label("Services from a Compose file")
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Services from a Compose file"),
                    )
                    .child(
                        quiet("Passwords, keys and settings in it are not read, and never kept.", cx)
                            .truncate(),
                    ),
            )
            .child(
                icon_button("compose-close", Icon::Close, "Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let body = div()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(div().flex_1().child(eyebrow(
                                match &self.file {
                                    Some(name) => format!("From {name}"),
                                    None => "Paste it here, or drop the file".into(),
                                },
                                cx,
                            )))
                            .child(
                                Button::new("compose-file")
                                    .outline()
                                    .xsmall()
                                    .icon(icon(Icon::FolderOpen))
                                    .label("Choose a file")
                                    .on_click(cx.listener(|this, _, _, cx| this.choose_file(cx))),
                            ),
                    )
                    .when(self.file.is_none(), |el| {
                        el.child(
                            Textarea::new(&self.text)
                                .h(px(if list.is_some() { 120. } else { 190. }))
                                .font_family(MONO)
                                .text_xs()
                                .aria_label("The text of the Compose file"),
                        )
                    }),
            )
            .children(problem.map(|why| {
                div()
                    .id("compose-problem")
                    .role(Role::Alert)
                    .aria_label(why.clone())
                    .flex()
                    .gap_2()
                    .text_sm()
                    .child(icon(Icon::Warning).size(px(15.)).flex_none().text_color(warning))
                    .child(div().flex_1().min_w_0().child(why))
            }))
            .when(list.is_some(), |el| el.child(place))
            .children(list)
            .when(!left.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(eyebrow("Left out", cx))
                        .children(left.into_iter().take(12).map(|line| quiet(line, cx))),
                )
            });
        let card = overlay::card("compose", "Services from a Compose file", cx)
            .w(px(580.))
            .flex()
            .flex_col()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                cx.stop_propagation();
                if let Some(path) = paths.paths().first() {
                    this.read_file(path.clone(), cx);
                }
            }))
            .child(head)
            .child(
                div()
                    .relative()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("compose-body")
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(body),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .child(
                div()
                    .flex_none()
                    .px_5()
                    .py_3()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .border_t_1()
                    .border_color(border)
                    .child(
                        Button::new("compose-cancel")
                            .label("Cancel")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    )
                    .child(
                        Button::new("compose-add")
                            .debug_selector(|| "compose-add".into())
                            .primary()
                            .disabled(!ready)
                            .label(match count {
                                _ if !ready => "Add services".to_owned(),
                                1 => "Add 1 service".into(),
                                n => format!("Add {n} services"),
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.add(cx))),
                    ),
            );
        overlay::veil("compose-veil", card, &self.focus, cx)
    }
}
