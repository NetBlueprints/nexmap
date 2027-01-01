//! The whole design typed as a list, with what was understood of each line beside it.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{self as keys_of, InputEvent, Position, Textarea, TextareaState},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_import::{find_services, looks_like_compose};
use nexmap_library::VersionReason;
use nexmap_model::{Care, DeviceType, Secret, blanked, hidden, secrets};
use nexmap_running::typed::{self, Told, What};

use super::plan::symbol;
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{Session, device_icon},
    home::pieces::{icon_button, quiet},
    overlay::{self, Dismissed},
    secrets::{self as said, Row},
    theme::{MONO, Signal},
    transfer::guard,
    ui::{eyebrow, key_cap},
};

/// Something was added.
pub struct TypedIn;

/// It turned out to be something that has a window of its own.
pub enum Elsewhere {
    Compose(String),
    /// A table of services, copied from a spreadsheet.
    Table(String),
}

/// What was typed and not added, by the design it is for. It is never written to a file, as
/// nobody has looked it over yet.
#[derive(Default)]
struct Unfinished(HashMap<EntityId, String>);

impl Global for Unfinished {}

/// Whether there is a list for this design that has not been added.
pub fn is_unfinished(session: &Entity<Session>, cx: &App) -> bool {
    cx.try_global::<Unfinished>().is_some_and(|u| u.0.contains_key(&session.entity_id()))
}

pub fn forget_unfinished(session: &Entity<Session>, cx: &mut App) {
    cx.default_global::<Unfinished>().0.remove(&session.entity_id());
}

pub struct TypedView {
    session: Entity<Session>,
    text: Entity<TextareaState>,
    told: Vec<Told>,
    /// Adding it would change something.
    changes: bool,
    /// How long the text was, to know when a line has just been ended.
    length: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
    looking: Task<()>,
    /// The line that somebody is writing, of which nothing is said until they stop.
    writing: Option<usize>,
    pausing: Task<()>,
    /// Tab goes on to the next button, as Escape was pressed.
    leaves: bool,
    /// Lines that look like passwords. They are not taken, unless somebody says so.
    secrets: Vec<Row>,
    /// The lines that are taken all the same, by what stands in them.
    kept: HashSet<String>,
    /// The lines whose needs are added to those that are there, by what stands in them.
    beside: HashSet<String>,
    /// It was here from the last time.
    again: bool,
    _events: Subscription,
}

impl EventEmitter<Dismissed> for TypedView {}
impl EventEmitter<TypedIn> for TypedView {}
impl EventEmitter<Elsewhere> for TypedView {}

impl Focusable for TypedView {
    /// One can begin to type as soon as it is there.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.text.read(cx).focus_handle(cx)
    }
}

const EXAMPLE: &str = "\
HOME 20 10.0.20.0/24: reaches internet
Internet > gate > core
gate 10.0.10.1: firewall, OPNsense 26.7
core: switch, 8x 2.5G, 2x SFP+ 10G
  den 10.0.20.15: workstation, 32 GB
  ridge 10.0.10.20: server, Proxmox
    Caddy: open, 443/tcp
    Immich: needs pictures, open through Caddy
  cellar: NAS, 4x 12 TB disks
    pictures: NFS";

const STEP: &str = "  ";

/// The list without what looks like a password, each line where it was, and what that is.
fn looked_through(text: &str, kept: &HashSet<String>) -> (String, Vec<Row>) {
    let found = secrets(text, Care::Strict);
    let lines: Vec<&str> = if found.is_empty() { Vec::new() } else { text.split('\n').collect() };
    let key = |own: &Secret| lines.get(own.line).copied().unwrap_or_default().trim().to_owned();
    let rows = found.iter().map(|own| {
        let key = key(own);
        let keep = kept.contains(&key);
        Row { words: format!("Line {}, {}", own.line + 1, own.begins).into(), key, keep }
    });
    let rows = rows.collect();
    let out: Vec<Secret> = found.iter().filter(|own| !kept.contains(&key(own))).cloned().collect();
    (blanked(text, &out), rows)
}

/// Where these lines are.
fn places(text: &str, of: &HashSet<String>) -> HashSet<usize> {
    let all = text.split('\n').enumerate();
    if of.is_empty() {
        HashSet::new()
    } else {
        all.filter(|(_, l)| of.contains(l.trim())).map(|(at, _)| at).collect()
    }
}

impl TypedView {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| TextareaState::new(window, cx).placeholder(EXAMPLE));
        let events = cx.subscribe_in(&text, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                (this.leaves, this.again) = (false, false);
                if this.goes_elsewhere(cx) {
                    return;
                }
                this.go_on(window, cx);
                this.pause(cx);
                this.look(cx);
            }
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        let mut this = Self {
            session,
            text,
            told: Vec::new(),
            changes: false,
            length: 0,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            looking: Task::ready(()),
            writing: None,
            pausing: Task::ready(()),
            leaves: false,
            secrets: Vec::new(),
            kept: HashSet::new(),
            beside: HashSet::new(),
            again: false,
            _events: events,
        };
        let before = cx.try_global::<Unfinished>().and_then(|u| u.0.get(&this.session.entity_id()).cloned());
        if let Some(text) = before {
            this.set_text(&text, window, cx);
            this.again = true;
        }
        this
    }

    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        self.length = text.len();
        self.look(cx);
    }

    /// Something to change is easier than an empty page.
    fn begin_with(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_text(text, window, cx);
        self.text.update(cx, |t, cx| t.focus(window, cx));
    }

    pub fn text(&self, cx: &App) -> String {
        self.text.read(cx).value().to_string()
    }

    pub fn told(&self) -> &[Told] {
        &self.told
    }

    /// A Compose file and a table are read by what knows how, which keeps no passwords.
    fn goes_elsewhere(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self.text.read(cx).value().to_string();
        if looks_like_compose(&text) {
            // Not even for the next time.
            forget_unfinished(&self.session, cx);
            cx.emit(Elsewhere::Compose(text));
            return true;
        }
        let Some(at) = find_services(&text) else { return false };
        let (typed, table) = text.split_at(at);
        forget_unfinished(&self.session, cx);
        // What was typed above it is still there the next time.
        if !typed.trim().is_empty() {
            cx.default_global::<Unfinished>().0.insert(self.session.entity_id(), typed.to_owned());
        }
        cx.emit(Elsewhere::Table(table.to_owned()));
        true
    }

    /// Half a word is no mistake.
    fn pause(&mut self, cx: &mut Context<Self>) {
        self.writing = self.text.read_with(cx, |t, _| {
            let value = t.value();
            Some(value.get(..t.cursor())?.matches('\n').count())
        });
        self.pausing = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1100)).await;
            let _ = this.update(cx, |this, cx| {
                this.writing = None;
                cx.notify();
            });
        });
    }

    /// A new line begins as far in as the one before it.
    fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (value, at) = self.text.read_with(cx, |t, _| (t.value(), t.cursor()));
        let ended = value.len() == self.length + 1 && value.get(..at).is_some_and(|t| t.ends_with('\n'));
        self.length = value.len();
        if !ended {
            return;
        }
        let before = value[..at - 1].rsplit('\n').next().unwrap_or_default();
        let inset: String = before.chars().take_while(|c| *c == ' ').collect();
        if !inset.is_empty() {
            self.length += inset.len();
            self.text.update(cx, |t, cx| t.insert(inset, window, cx));
        }
    }

    /// Tab moves a line in, and Shift takes it out again. Where nothing is left to take, and
    /// once Escape was pressed, it goes on to the next button, as everywhere.
    fn tab(&mut self, out: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (value, at) = self.text.read_with(cx, |t, _| (t.value(), t.cursor()));
        let Some(before) = value.get(..at) else { return false };
        let start = before.rfind('\n').map_or(0, |i| i + 1);
        let in_front = before[start..].chars().all(|c| c == ' ');
        if self.leaves || out && !(in_front && value[start..].starts_with(STEP)) {
            return false;
        }
        if !out && in_front {
            self.text.update(cx, |t, cx| t.insert(STEP, window, cx));
            return true;
        }
        if !out {
            let line = before.matches('\n').count() as u32;
            let column = (at - start + STEP.len()) as u32;
            let text = format!("{}{STEP}{}", &value[..start], &value[start..]);
            self.length = text.len();
            self.text.update(cx, |t, cx| {
                t.set_value(text, window, cx);
                t.set_cursor_position(Position::new(line, column), window, cx);
            });
            self.look(cx);
            return true;
        }
        let line = before.matches('\n').count() as u32;
        let column = (at - start).saturating_sub(STEP.len()) as u32;
        let text = format!("{}{}", &value[..start], &value[start + STEP.len()..]);
        self.length = text.len();
        self.text.update(cx, |t, cx| {
            t.set_value(text, window, cx);
            t.set_cursor_position(Position::new(line, column), window, cx);
        });
        self.look(cx);
        true
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let text = self.text.read(cx).value().to_string();
        if text.trim().is_empty() {
            forget_unfinished(&self.session, cx);
            (self.told, self.looking) = (Vec::new(), Task::ready(()));
            self.secrets = Vec::new();
            return cx.notify();
        }
        cx.default_global::<Unfinished>().0.insert(self.session.entity_id(), text.clone());
        let mut document = self.session.read(cx).document().clone();
        // Not for each letter of somebody who types fast.
        let wait = cx.background_executor().timer(Duration::from_millis(90));
        let kept = self.kept.clone();
        let beside = places(&text, &self.beside);
        let work = cx.background_spawn(async move {
            wait.await;
            guard(|| {
                let before = document.clone();
                let (clean, rows) = looked_through(&text, &kept);
                let mut told = typed::enter_beside(&mut document, &clean, &beside);
                // A line that is kept comes in as it is, and is shown without it.
                for own in &mut told {
                    own.name = hidden(&own.name);
                    let words = own.said.iter_mut().chain(&mut own.unclear).chain(&mut own.kept);
                    words.for_each(|w| *w = hidden(w));
                    own.changed.iter_mut().for_each(|(was, now)| (*was, *now) = (hidden(was), hidden(now)));
                }
                Ok::<_, String>((told, document != before, rows))
            })
        });
        self.looking = cx.spawn(async move |this, cx| {
            let told: Result<(Vec<Told>, bool, Vec<Row>), SharedString> = work.await;
            let _ = this.update(cx, |this, cx| {
                (this.told, this.changes, this.secrets) = told.unwrap_or_default();
                cx.notify();
            });
        });
    }

    /// Takes a line that looks like a password, or leaves it out again.
    pub fn keep_secret(&mut self, line: &str, keep: bool, cx: &mut Context<Self>) {
        if keep {
            self.kept.insert(line.to_owned());
        } else {
            self.kept.remove(line);
        }
        audio::play(Sound::Toggle, cx);
        self.look(cx);
    }

    /// Adds what a line needs to what was needed before, or puts it in the place of that.
    pub fn add_beside(&mut self, line: usize, beside: bool, cx: &mut Context<Self>) {
        let text = self.text.read(cx).value().to_string();
        let own = text.split('\n').nth(line).unwrap_or_default().trim().to_owned();
        if beside {
            self.beside.insert(own);
        } else {
            self.beside.remove(&own);
        }
        audio::play(Sound::Toggle, cx);
        self.look(cx);
    }

    /// What is left out, and may be kept.
    pub fn withheld(&self) -> &[Row] {
        &self.secrets
    }

    /// Puts all of it into the design, as one step.
    pub fn add(&mut self, cx: &mut Context<Self>) {
        let text = self.text.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let beside = places(&text, &self.beside);
        let (text, _) = looked_through(&text, &self.kept);
        let done = self.session.update(cx, |session, cx| {
            session.edit_large(VersionReason::BeforeImport, "Type in a list", cx, |document| {
                let blank = document.devices.is_empty();
                let was = document.clone();
                drop(typed::enter_beside(document, &text, &beside));
                if blank {
                    nexmap_plan::layout::auto_layout(document, None);
                }
                nexmap_engine::planned::stay_planned(&was, document);
            })
        });
        forget_unfinished(&self.session, cx);
        if done {
            audio::play(Sound::Success, cx);
            cx.emit(TypedIn);
        } else {
            cx.emit(Dismissed);
        }
    }

    /// What a line needed before, what it needs now, and the other way to take it.
    fn changed(line: usize, was: &str, now: &str, beside: bool, cx: &Context<Self>) -> Div {
        let (words, other) = match beside {
            true => (format!("{was} stays, and {now} is added"), "Change it instead"),
            false => (format!("Was: {was}. Now: {now}"), "Add instead"),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_2()
            .text_xs()
            .line_height(px(16.))
            .child(div().min_w_0().child(words))
            .child(
                Button::new(("typing-beside", line))
                    .debug_selector(move || format!("typing-beside-{line}"))
                    .outline()
                    .xsmall()
                    .label(other)
                    .on_click(cx.listener(move |this, _, _, cx| this.add_beside(line, !beside, cx))),
            )
    }

    fn line(told: &Told, writing: bool, beside: bool, cx: &Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let warning = Signal::of(cx).warning;
        let shown: AnyElement = match &told.what {
            What::Device(kind) => icon(device_icon(kind)).size(px(18.)).into_any_element(),
            What::Service(slug) => {
                let known = nexmap_services::find(slug);
                symbol(known.map_or("other", |k| k.slug), known.map_or("other", |k| k.group.slug()), 18., cx)
                    .into_any_element()
            }
            What::Network => icon(Icon::Vlan).size(px(16.)).text_color(muted).into_any_element(),
            What::Chain => icon(Icon::Connect).size(px(16.)).text_color(muted).into_any_element(),
            What::Known => icon(Icon::Power).size(px(16.)).text_color(muted).into_any_element(),
            What::Beside => icon(Icon::Note).size(px(16.)).text_color(muted).into_any_element(),
            What::Todo => icon(Icon::Tasks).size(px(16.)).text_color(muted).into_any_element(),
        };
        let said = told.said.join(" · ");
        div()
            .flex()
            .gap_2()
            .py(px(3.))
            .pl(px(told.depth.min(8) as f32 * 16.))
            .child(
                div().w(px(28.)).h(px(26.)).flex_none().flex().items_center().justify_center().child(shown),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .items_baseline()
                            .child(div().text_sm().min_w_0().truncate().child(told.name.clone()))
                            .when(!told.is_new && told.what != What::Beside, |el| {
                                el.child(div().flex_none().text_xs().text_color(muted).child("there already"))
                            }),
                    )
                    .when(!said.is_empty(), |el| {
                        el.child(div().text_xs().line_height(px(16.)).text_color(muted).child(said))
                    })
                    .children(
                        told.changed.iter().map(|(was, now)| Self::changed(told.line, was, now, beside, cx)),
                    )
                    .children(told.unclear.clone().filter(|_| !writing).map(|why| {
                        div()
                            .flex()
                            .gap_1p5()
                            .text_xs()
                            .line_height(px(16.))
                            .child(
                                icon(Icon::Warning).size(px(13.)).flex_none().mt(px(1.5)).text_color(warning),
                            )
                            .child(why)
                    }))
                    .children(told.kept.iter().filter(|_| !writing).map(|words| {
                        div()
                            .flex()
                            .gap_1p5()
                            .text_xs()
                            .line_height(px(16.))
                            .text_color(muted)
                            .child(icon(Icon::Note).size(px(13.)).flex_none().mt(px(1.5)))
                            .child(words.clone())
                    })),
            )
    }
}

impl Render for TypedView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let new = self.told.iter().filter(|t| t.is_new).count();
        let unclear =
            self.told.iter().filter(|t| t.unclear.is_some() && self.writing != Some(t.line)).count();
        let ready = !self.told.is_empty();
        let wide = f32::from(window.viewport_size().width) >= 760.;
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
                            .id("typing-title")
                            .role(Role::Heading)
                            .aria_label("Type in what there is")
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Type in what there is"),
                    )
                    .child(
                        quiet(
                            "A line for each thing, and further in for what hangs on it or runs on it.",
                            cx,
                        )
                        .truncate(),
                    ),
            )
            .child(
                icon_button("typing-close", Icon::Close, "Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let written = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .p_4()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "enter" && key.modifiers.secondary(cx) {
                    cx.stop_propagation();
                    this.add(cx);
                } else if key.key == "tab" && key.modifiers.control {
                    window.prevent_default();
                    cx.stop_propagation();
                    if key.modifiers.shift { window.focus_prev(cx) } else { window.focus_next(cx) }
                }
            }))
            .capture_action(cx.listener(|this, _: &keys_of::IndentInline, window, cx| {
                cx.stop_propagation();
                if !this.tab(false, window, cx) {
                    window.focus_next(cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &keys_of::OutdentInline, window, cx| {
                cx.stop_propagation();
                if !this.tab(true, window, cx) {
                    window.focus_prev(cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &overlay::Close, _, cx| {
                // The first time it lets go of Tab, and the second it closes.
                if !this.leaves && !this.text.read(cx).value().trim().is_empty() {
                    this.leaves = true;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                Textarea::new(&self.text)
                    .h(px(if wide { 420. } else { 200. }))
                    .font_family(MONO)
                    .text_xs()
                    .aria_label(
                        "The list. Tab moves a line in. Escape, and then Tab goes to the next button.",
                    ),
            );
        let beside = places(&self.text.read(cx).value(), &self.beside);
        let row = |t: &Told| Self::line(t, self.writing == Some(t.line), beside.contains(&t.line), cx);
        let rows: Vec<Div> = self.told.iter().take(400).map(row).collect();
        let is_there = !self.session.read(cx).document().devices.is_empty();
        let begin = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("typing-example")
                    .debug_selector(|| "typing-example".into())
                    .outline()
                    .small()
                    .label("Try the example")
                    .on_click(cx.listener(|this, _, window, cx| this.begin_with(EXAMPLE, window, cx))),
            )
            .when(is_there, |el| {
                el.child(
                    Button::new("typing-there")
                        .debug_selector(|| "typing-there".into())
                        .outline()
                        .small()
                        .label("Begin with what is there")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let list = typed::write(this.session.read(cx).document());
                            this.begin_with(&list, window, cx);
                        })),
                )
            });
        let how = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(begin)
            .child(quiet("Type, or paste a list or a table that you have. Bullets, tabs, commas and capitals do no harm.", cx))
            .children(
                [
                    ("After a colon", "Whatever is known, with commas: what it is, its address, 16 GB, 4x 12 TB disks, 8x 2.5G."),
                    ("Further in", "Under a switch, what is plugged into it. Under a server, what runs on it. Under a UPS, what it feeds."),
                    ("A > B > C", "Joined one to the next."),
                    ("A network", "A name, its VLAN and its range. Then “reaches” and other networks, or the internet."),
                    ("A service", "“needs” another one, “needs 2 of a, b, c”, or “works better with” it. “open” or “inside”, “open through” a proxy."),
                ]
                .map(|(what, words)| {
                    div()
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(what))
                        .child(quiet(words, cx))
                }),
            );
        let seen = div()
            .id("typing-told")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .p_4()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(wide, |el| el.border_l_1())
            .when(!wide, |el| el.border_t_1())
            .border_color(border)
            .when(!self.secrets.is_empty(), |el| {
                let this = cx.entity().downgrade();
                let list = said::list(&self.secrets, cx, move |line, keep, _, cx| {
                    let line = line.to_owned();
                    let _ = this.update(cx, |this, cx| this.keep_secret(&line, keep, cx));
                });
                el.child(div().pb_3().child(list))
            })
            .child(eyebrow(if ready { "What that is" } else { "How it is read" }, cx))
            .child(div().pt_2().when(ready, |el| el.children(rows)).when(!ready, |el| el.child(how)));
        let still = |t: &&Told| self.writing != Some(t.line);
        let first = self.told.iter().filter(still).find_map(|t| Some((t.line + 1, t.unclear.clone()?)));
        let kept = self.told.iter().filter(|t| !t.kept.is_empty()).count();
        // A recipe, a letter, or names that say nothing.
        let is_strange = self.told.len() > 2
            && self.told.iter().all(|t| t.what == What::Device(DeviceType::Generic) && t.unclear.is_some());
        let words = match (ready, first) {
            _ if is_strange => {
                "Nothing in this looks like a network yet. Each line would be a device that nobody knows."
                    .to_owned()
            }
            (false, _) => {
                "Nothing is added before you say so. Tab moves a line in. Esc and then Tab leaves the field."
                    .to_owned()
            }
            _ if self.leaves => {
                "Tab goes to the next button now, and Esc closes. What you typed stays for the next time."
                    .into()
            }
            _ if self.again => "This is what you typed last time. It is not added yet.".into(),
            (_, None) if new == 0 && !self.changes => "All of this is there already.".into(),
            (_, None) if new == 0 => {
                "All of them are there already, and get what you wrote about them.".into()
            }
            (_, None) if kept == 1 => "Understood. 1 line has words that are kept as they are.".into(),
            (_, None) if kept > 1 => {
                format!("Understood. {kept} lines have words that are kept as they are.")
            }
            (_, None) => "Everything is understood.".into(),
            (_, Some((line, why))) if unclear == 1 => format!("Line {line}: {why}"),
            (_, Some((line, why))) => format!("Line {line}: {why} And {} more.", unclear - 1),
        };
        let card = overlay::card("typing", "Type in what there is", cx)
            .w(px(if wide { 980. } else { 560. }))
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .flex()
                    .when(!wide, |el| el.flex_col())
                    .min_h_0()
                    .h(px(if wide { 460. } else { 420. }))
                    .child(written)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .child(seen)
                            .vertical_scrollbar(&self.scroll),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .px_5()
                    .py_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_t_1()
                    .border_color(border)
                    .child(
                        quiet(words.clone(), cx)
                            .id("typing-words")
                            .role(Role::Status)
                            .aria_label(words)
                            .flex_1(),
                    )
                    .children(
                        Keystroke::parse_with_os("secondary-enter", cx.platform_info().os)
                            .ok()
                            .map(|k| key_cap(&k, cx)),
                    )
                    .child(
                        Button::new("typing-add")
                            .debug_selector(|| "typing-add".into())
                            .primary()
                            .disabled(!ready || new == 0 && !self.changes)
                            .label(match new {
                                0 if self.changes => "Change them".to_owned(),
                                0 => "Add".to_owned(),
                                1 => "Add 1 new thing".into(),
                                n => format!("Add {n} new things"),
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.add(cx))),
                    ),
            );
        overlay::veil("typing-veil", card, &self.focus, cx)
    }
}
