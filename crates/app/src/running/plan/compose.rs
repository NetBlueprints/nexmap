//! A Docker Compose file, looked at before anything of it is taken in.

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::PathBuf,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{self as keys_of, InputEvent, Textarea, TextareaState},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
pub use nexmap_import::looks_like_compose;
use nexmap_import::{Compose, ComposePort, Mounted, There, read_compose};
use nexmap_model::{DeviceType, Document, Id, Protocol, Target, far_words, hidden};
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
    /// What they are to run on, once that is clear or somebody has said it.
    on: Option<Option<Target>>,
    /// Somebody has said it, so the file does not change it.
    is_said: bool,
    places: Vec<Place>,
    /// Which of them are in the design already, for the machine that is chosen.
    there: Vec<There>,
    /// Places such as `/mnt/nas` that somebody has said are on the file server.
    elsewhere: HashSet<String>,
    /// It was pasted into the list of what there is.
    is_moved: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    looking: Task<()>,
    _events: Subscription,
}

impl EventEmitter<Dismissed> for ComposeView {}
impl EventEmitter<ComposeAdded> for ComposeView {}

impl Focusable for ComposeView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.text.read(cx).focus_handle(cx)
    }
}

/// A number for a text, the same however its lines end.
pub fn mark_of(text: &str) -> Option<u64> {
    let mut own = DefaultHasher::new();
    text.trim().lines().for_each(|line| line.trim_end().hash(&mut own));
    (!text.trim().is_empty()).then(|| own.finish())
}

/// Something that a service could run on.
struct Place {
    target: Target,
    name: SharedString,
    /// The machine it is on in the end, and whether that is one for running things.
    machine: SharedString,
    device: Option<Id>,
    is_server: bool,
    /// It is there to run containers, such as Docker.
    is_engine: bool,
}

/// Everything a service could run on, with where that is, engines for containers first.
/// What passes the network on comes last, as next to nobody runs containers there.
fn places(document: &Document) -> Vec<Place> {
    let design = Design::new(document);
    let mut out: Vec<((bool, bool), Place)> = Vec::new();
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
        let machine = &design.things[design.machine(i)];
        let device = machine.key.device().and_then(|id| document.devices.get(id.as_str()));
        let is_server = device.is_some_and(|d| {
            use DeviceType::{EndUser, Laptop, Nas, Server, Storage, Vm};
            matches!(d.device_type, Server | Nas | Storage | Vm | EndUser | Laptop)
        });
        let place = Place {
            target,
            name: names.join(" › ").into(),
            machine: machine.name.to_string().into(),
            device: device.map(|d| d.id.clone()),
            is_server,
            is_engine: engine,
        };
        out.push(((!is_server, !engine), place));
    }
    out.sort_by_key(|(rank, _)| *rank);
    out.into_iter().map(|(_, place)| place).collect()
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
        let on = on.filter(|t| places.iter().any(|p| p.target == *t));
        let (is_said, on) = (on.is_some(), on.map(Some));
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
        Self {
            session,
            text,
            found: None,
            file: None,
            chosen: HashSet::new(),
            on,
            is_said,
            places,
            there: Vec::new(),
            elsewhere: HashSet::new(),
            is_moved: false,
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

    /// What was pasted or came along, to know it again. Nothing of it is kept but a number.
    pub fn mark(&self, cx: &App) -> Option<u64> {
        mark_of(&self.text.read(cx).value()).filter(|_| self.file.is_none())
    }

    /// Says that this is where it went, for who pasted it elsewhere.
    pub fn moved(&mut self) {
        self.is_moved = true;
    }

    /// The machine that the file names, or the only one there is for such things, or the only
    /// one with Docker. Among several somebody has to say it.
    fn guess(&self, compose: &Compose, document: &Document) -> Option<Option<Target>> {
        let servers: Vec<&Place> = self.places.iter().filter(|p| p.is_server).collect();
        let named = servers.iter().find(|p| compose.names_machine(&p.machine));
        let mut machines: Vec<&SharedString> = servers.iter().map(|p| &p.machine).collect();
        machines.dedup();
        machines.sort();
        machines.dedup();
        let engines: Vec<&&Place> = servers.iter().filter(|p| p.is_engine).collect();
        // Where all of it is already.
        let holds = |p: &&&Place| {
            let there = compose.there(document, Some(&p.target));
            !there.is_empty() && there.iter().all(|t| matches!(t, There::Same(_)))
        };
        let known = servers.iter().find(holds);
        match (named.or(known), machines.len()) {
            (Some(place), _) => Some(Some(place.target.clone())),
            (_, 1) => Some(Some(servers[0].target.clone())),
            _ if engines.len() == 1 => Some(Some(engines[0].target.clone())),
            (_, 0) if self.places.is_empty() => Some(None),
            _ => None,
        }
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

    fn dropped(&mut self, paths: &ExternalPaths, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if let Some(path) = paths.paths().first() {
            self.read_file(path.clone(), cx);
        }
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
                this.elsewhere.clear();
                if let Ok(compose) = &found {
                    if !this.is_said {
                        this.on = this.guess(compose, this.session.read(cx).document());
                    }
                    (this.there, this.chosen) = (Vec::new(), HashSet::new());
                }
                this.found = Some(found);
                this.compare(cx);
                cx.notify();
            });
        });
    }

    /// Looks which of them are on the chosen machine already. What somebody ticked stays, where this
    /// says the same as before.
    fn compare(&mut self, cx: &App) {
        let Some(Ok(compose)) = &self.found else { return };
        let on = self.on.as_ref().and_then(Option::as_ref);
        let there = compose.there(self.session.read(cx).document(), on);
        for (i, now) in there.iter().enumerate().filter(|(i, now)| self.there.get(*i) != Some(*now)) {
            match now {
                There::New | There::Perhaps { another: true, .. } => self.chosen.insert(i),
                There::Same(_) | There::Perhaps { .. } => self.chosen.remove(&i),
            };
        }
        self.there = there;
    }

    /// The one of the design that a service of the file is, as it is ticked now.
    fn known(&self, i: usize) -> Option<&Id> {
        match self.there.get(i)? {
            There::Same(id) => Some(id),
            There::Perhaps { id, .. } if !self.chosen.contains(&i) => Some(id),
            _ => None,
        }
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
        let Some(on) = self.on.clone() else { return };
        let (compose, chosen) = (compose.clone(), self.chosen.clone());
        if chosen.is_empty() && (0..self.there.len()).all(|i| self.known(i).is_none()) {
            return;
        }
        let mut elsewhere = self.mounted(&compose, cx);
        elsewhere.retain(|m| self.elsewhere.contains(&m.place));
        let mut made = Vec::new();
        let done = self.session.update(cx, |session, cx| {
            session.edit("Add from a Compose file", cx, |document| {
                made = compose.apply_with(document, &chosen, on.as_ref(), &elsewhere);
            })
        });
        if done {
            audio::play(Sound::Success, cx);
            cx.emit(ComposeAdded(made));
        } else {
            cx.emit(Dismissed);
        }
    }

    /// Folders that may be on the file server, of what is ticked or there already.
    fn mounted(&self, compose: &Compose, cx: &App) -> Vec<Mounted> {
        let on = self.on.as_ref().and_then(Option::as_ref);
        let on = on.and_then(|on| self.places.iter().find(|p| p.target == *on)?.device.as_ref());
        let of = |i: usize| self.chosen.contains(&i) || self.known(i).is_some();
        compose.mounted(self.session.read(cx).document(), &of, on)
    }

    /// Asks about each of those, and takes nothing for granted.
    fn questions(&self, compose: &Compose, cx: &mut Context<Self>) -> Vec<Checkbox> {
        let ask = |(i, mounted): (usize, Mounted)| {
            let name = |i: usize| compose.services.get(i).map(|s| hidden(&s.name)).unwrap_or_default();
            let who = match mounted.used.as_slice() {
                [(one, _)] => format!("{} uses", name(*one)),
                [(one, _), (two, _)] => format!("{} and {} use", name(*one), name(*two)),
                all => format!("{} services use", all.len()),
            };
            let device = self.session.read(cx).document().devices.get(mounted.device.as_str());
            let device = device.map(|d| hidden(d.name.trim())).filter(|n| !n.is_empty());
            let words = format!(
                "{who} {}. Is that on {}?",
                hidden(&mounted.place),
                device.unwrap_or_else(|| "the file server".into())
            );
            Checkbox::new(("compose-elsewhere", i))
                .debug_selector(move || format!("compose-elsewhere-{i}"))
                .checked(self.elsewhere.contains(&mounted.place))
                .accessibility_label(words.clone())
                .label(words)
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    if *on {
                        this.elsewhere.insert(mounted.place.clone())
                    } else {
                        this.elsewhere.remove(&mounted.place)
                    };
                    cx.notify();
                }))
        };
        self.mounted(compose, cx).into_iter().take(12).enumerate().map(ask).collect()
    }

    /// How many are ticked to be added, for tests.
    pub fn new_ones(&self) -> usize {
        self.chosen.len()
    }

    /// What they would run on, for tests. `None` while somebody has to say it.
    pub fn place(&self) -> Option<Option<&Target>> {
        self.on.as_ref().map(Option::as_ref)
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
                let is_there = matches!(self.there.get(i), Some(There::Same(_)));
                let perhaps = matches!(self.there.get(i), Some(There::Perhaps { .. }));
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
                if is_there {
                    about.insert(0, "There already".into());
                }
                let doubt = perhaps.then_some(match on {
                    true => "One of this name is there. This is added as another one.",
                    false => {
                        "One of this name is there, and is taken for this. Tick it if this is another one."
                    }
                });
                let far: Vec<&str> =
                    service.far.iter().map(|f| f.share.as_str()).filter(|s| !s.is_empty()).collect();
                if !far.is_empty() {
                    about.push(format!("uses {}", far.join(", ")));
                }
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
                            .checked(on || is_there)
                            .disabled(is_there)
                            .accessibility_label(match doubt {
                                Some(words) => format!("Add {}. {words}", hidden(&service.name)),
                                None => format!("Add {}", hidden(&service.name)),
                            })
                            .debug_selector(move || format!("compose-take-{i}"))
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
                            .child(div().text_sm().truncate().child(hidden(&service.name)))
                            .child(div().text_xs().text_color(muted).truncate().child(about.join(" · ")))
                            .children(doubt.map(|words| div().text_xs().child(words))),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The field goes when a file is read, and the keyboard must not go with it.
        if self.file.is_some() && self.text.read(cx).focus_handle(cx).is_focused(window) {
            cx.defer_in(window, |this, window, cx| this.focus.focus(window, cx));
        }
        let border = cx.theme().border;
        let warning = Signal::of(cx).warning;
        let count = self.chosen.len();
        let (list, left, problem) = match &self.found {
            Some(Ok(compose)) => (Some(self.list(compose, cx)), compose.left_out.clone(), None),
            Some(Err(why)) => (None, Vec::new(), Some(why.clone())),
            None => (None, Vec::new(), None),
        };
        let questions = match &self.found {
            Some(Ok(compose)) => self.questions(compose, cx),
            _ => Vec::new(),
        };
        let there = self.there.iter().filter(|t| matches!(t, There::Same(_))).count();
        let known: Vec<Option<Id>> = (0..self.there.len()).map(|i| self.known(i).cloned()).collect();
        let ready = list.is_some() && (count > 0 || known.iter().any(Option::is_some)) && self.on.is_some();
        let mut told: Vec<String> = Vec::new();
        if let Some(Ok(compose)) = &self.found {
            if self.is_moved {
                told.push("This is a Compose file, so it is read here.".into());
            }
            if there > 0 {
                let all = if there == compose.services.len() { "All" } else { "" };
                told.push(match (all, there) {
                    ("All", 1) => "This is there already.".into(),
                    ("All", n) => format!("All {n} of these are there already. Nothing is doubled."),
                    (_, 1) => "1 of these is there already.".into(),
                    (_, n) => format!("{n} of these are there already."),
                });
            }
            let otherwise = compose.otherwise(self.session.read(cx).document(), &known);
            told.extend(otherwise.into_iter().take(6).map(|words| hidden(&words)));
            for (host, n) in compose.far_missing(self.session.read(cx).document()) {
                told.push(format!(
                    "{} Without it, what stops is said too low. Add the machine with that address, and they are joined.",
                    far_words(&host, n)
                ));
            }
        }
        let picks: Vec<Pick> = std::iter::once(Pick::new("", "No machine yet"))
            .chain(self.places.iter().map(|p| Pick::new(key_of(&p.target), p.name.clone())))
            .collect();
        let now = self.on.as_ref().map(|on| on.as_ref().map(key_of).unwrap_or_default());
        let asks = self.on.is_none();
        let view = cx.entity().downgrade();
        let place = choice(
            "compose-on",
            if asks { "Which machine do they run on?" } else { "They run on" },
            Some(now.unwrap_or_else(|| "Choose one".into()).into()),
            picks,
            cx,
            move |key, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.on = Some(
                        this.places.iter().map(|p| &p.target).find(|t| key_of(t) == key.as_ref()).cloned(),
                    );
                    this.is_said = true;
                    this.elsewhere.clear();
                    this.compare(cx);
                    cx.notify();
                });
            },
        );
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
                            div()
                                .debug_selector(|| "compose-text".into())
                                .relative()
                                // A file is pasted here and not written, so Tab goes on.
                                .capture_action(cx.listener(|_, _: &keys_of::IndentInline, window, cx| {
                                    cx.stop_propagation();
                                    window.focus_next(cx);
                                }))
                                .capture_action(cx.listener(|_, _: &keys_of::OutdentInline, window, cx| {
                                    cx.stop_propagation();
                                    window.focus_prev(cx);
                                }))
                                .child(
                                    Textarea::new(&self.text)
                                        .h(px(if list.is_some() { 120. } else { 190. }))
                                        .font_family(MONO)
                                        .text_xs()
                                        .aria_label("The text of the Compose file"),
                                )
                                // The field has a use of its own for the mouse, so a file that is
                                // held over it lands on this.
                                .when(cx.has_active_drag(), |el| {
                                    el.child(
                                        div()
                                            .debug_selector(|| "compose-drop".into())
                                            .absolute()
                                            .inset_0()
                                            .occlude()
                                            .drag_over::<ExternalPaths>(|el, _, _, cx| {
                                                el.border_1().border_color(cx.theme().ring)
                                            })
                                            .on_drop(cx.listener(Self::dropped)),
                                    )
                                }),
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
            .children(told.into_iter().enumerate().map(|(i, words)| {
                div()
                    .id(("compose-told", i))
                    .role(Role::Note)
                    .aria_label(words.clone())
                    .flex()
                    .gap_2()
                    .text_sm()
                    .child(icon(Icon::Info).size(px(15.)).flex_none().mt(px(2.)))
                    .child(div().flex_1().min_w_0().child(words))
            }))
            .when(list.is_some(), |el| el.child(place))
            // Above the list, which may be longer than the window.
            .children(questions)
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
            .on_drop(cx.listener(Self::dropped))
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
                                0 => "Add what is missing".into(),
                                1 => "Add 1 service".into(),
                                n => format!("Add {n} services"),
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.add(cx))),
                    ),
            );
        overlay::veil("compose-veil", card, &self.focus, cx)
    }
}
