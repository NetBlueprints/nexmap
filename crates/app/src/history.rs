//! A project's earlier versions, while it is open: look at one, compare it, bring it
//! back, or keep the design as it is now.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::{Error, Version, VersionReason};
use nexmap_model::{Document, Id};
use nexmap_plan::diff::{Change, DesignDiff, compare_in};

use crate::{
    assets::icon,
    audio::{self, Sound},
    home::{
        clock::Clock,
        data::{count, day, in_words},
        pieces::{icon_button, key, mono, nothing, quiet},
    },
    overlay::{self, Dismissed},
    project::Project,
    store::{Changed, Store},
    theme::Signal,
    transfer::{self, Shown},
    ui::{Held, Tone, badge, eyebrow},
};

/// Differences listed beside the picture before the rest are only counted.
const LISTED: usize = 60;

/// What this asks of the shell.
pub enum HistoryEvent {
    /// Show on the diagram how the design differs from this one.
    Compare {
        name: SharedString,
        earlier: Box<Document>,
    },
    /// Compare with a design in a file instead.
    CompareFile,
    /// A version is in place, with these words to say so.
    Restored(SharedString),
    Said(SharedString),
}

/// A version that has been read.
struct Looked {
    design: Document,
    shown: Option<Shown>,
    /// From it to the design as it is now.
    diff: Rc<DesignDiff>,
    /// The two are equal in everything, even what the list of differences leaves out.
    same: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Asking {
    #[default]
    Nothing,
    Name,
    Delete,
}

pub struct History {
    project: Entity<Project>,
    versions: Option<Vec<Version>>,
    chosen: Option<Id>,
    looked: Option<Result<Looked, SharedString>>,
    asking: Asking,
    trouble: Option<SharedString>,
    /// The name for the design as it is now.
    name: Entity<InputState>,
    /// The name for the version that is chosen.
    rename: Entity<InputState>,
    /// What the field for another name held when it was opened.
    shown: Held,
    clock: Clock,
    focus: FocusHandle,
    list: FocusHandle,
    scroll: ScrollHandle,
    reading: Task<()>,
    _events: Vec<Subscription>,
}

impl EventEmitter<Dismissed> for History {}
impl EventEmitter<HistoryEvent> for History {}

impl Focusable for History {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

/// What to call a version: its name, or why it was kept.
fn title(version: &Version) -> SharedString {
    version.name.clone().map_or_else(|| version.reason.label().into(), Into::into)
}

impl History {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name it, such as Agreed with the client"));
        let rename = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let mut events = vec![
            cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.keep(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&rename, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.give_name(window, cx);
                }
            }),
        ];
        if let Some(store) = Store::global(cx) {
            events.push(cx.subscribe(&store, |this, _, _: &Changed, cx| this.read(cx)));
        }
        cx.on_release(|this, cx| {
            this.forget(cx);
            crate::memory::give_back(cx);
        })
        .detach();
        let mut this = Self {
            project,
            versions: None,
            chosen: None,
            looked: None,
            asking: Asking::Nothing,
            trouble: None,
            name,
            rename,
            shown: Held::default(),
            clock: Clock::read(),
            focus: cx.focus_handle(),
            list: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            reading: Task::ready(()),
            _events: events,
        };
        this.read(cx);
        this
    }

    /// Reads the list again, and keeps to the version that was chosen.
    fn read(&mut self, cx: &mut Context<Self>) {
        let versions = self.project.read(cx).versions(cx);
        cx.spawn(async move |this, cx| {
            let versions = versions.await;
            let _ = this.update(cx, |this, cx| {
                match versions {
                    Ok(versions) => {
                        let gone = this.chosen.as_ref().is_none_or(|c| versions.iter().all(|v| v.id != *c));
                        let first = versions.iter().find(|v| !v.locked).map(|v| v.id.clone());
                        this.versions = Some(versions);
                        if gone {
                            this.choose(first, cx);
                        }
                    }
                    Err(error) => {
                        this.versions.get_or_insert_default();
                        this.trouble = Some(error.to_string().into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn versions(&self) -> &[Version] {
        self.versions.as_deref().unwrap_or_default()
    }

    fn version(&self) -> Option<&Version> {
        let chosen = self.chosen.as_ref()?;
        self.versions().iter().find(|v| v.id == *chosen)
    }

    /// Lets go of the picture that was decoded. It would be kept for good.
    fn forget(&mut self, cx: &mut App) {
        if let Some(Ok(Looked { shown: Some(shown), .. })) = &self.looked {
            shown.image.clone().remove_asset(cx);
        }
    }

    /// Whether the chosen version has been read and can be used.
    pub fn is_ready(&self) -> bool {
        matches!(self.looked, Some(Ok(_)))
    }

    /// Looks at a version: draws it, and finds how it differs from the design now.
    pub fn choose(&mut self, version: Option<Id>, cx: &mut Context<Self>) {
        self.forget(cx);
        (self.looked, self.asking, self.trouble) = (None, Asking::Nothing, None);
        self.chosen.clone_from(&version);
        cx.notify();
        let Some(version) = version else { return };
        let project = self.project.read(cx);
        let (read, now) = (project.version(version, cx), project.session.read(cx).document().clone());
        let unit = crate::settings::length_unit(cx);
        self.reading = cx.spawn(async move |this, cx| {
            let looked = match read.await {
                Err(error) => Err(error.to_string().into()),
                Ok(design) => {
                    let work = move || {
                        let (diff, same) = (compare_in(&design, &now, unit), design == now);
                        // One that cannot be drawn can still be brought back.
                        let shown = transfer::preview(&design).ok().flatten();
                        Ok((design, shown, diff, same))
                    };
                    let looked = cx.background_spawn(async move { transfer::guard(work) }).await;
                    // Shared only from here on, as this stays on one thread.
                    looked.map(|(design, shown, diff, same)| Looked {
                        design,
                        shown,
                        diff: Rc::new(diff),
                        same,
                    })
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.forget(cx);
                this.looked = Some(looked);
                cx.notify();
            });
        });
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let versions = self.versions();
        let here = versions.iter().position(|v| Some(&v.id) == self.chosen.as_ref()).unwrap_or(0);
        let to = here.saturating_add_signed(by).min(versions.len().saturating_sub(1));
        if let Some(next) = versions.get(to).map(|v| v.id.clone())
            && Some(&next) != self.chosen.as_ref()
        {
            self.scroll.scroll_to_item(to);
            self.choose(Some(next), cx);
        }
    }

    /// Waits for a change to the versions, and says why if it did not work.
    fn after(
        &mut self,
        work: Task<Result<(), Error>>,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.trouble = None;
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => done(this, cx),
                    Err(error) => {
                        audio::play(Sound::Error, cx);
                        this.trouble = Some(error.to_string().into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Keeps the design as it is now, under the name typed.
    fn keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.trouble = Some("Give the version a name first.".into());
            self.name.update(cx, |input, cx| input.focus(window, cx));
            return cx.notify();
        }
        let kept = self.project.update(cx, |project, cx| project.keep_version(name, cx));
        self.name.update(cx, |input, cx| input.set_value("", window, cx));
        self.after(
            kept,
            |this, cx| {
                audio::play(Sound::Save, cx);
                // The newest comes first, and is the one just kept.
                this.chosen = None;
                this.read(cx);
            },
            cx,
        );
    }

    fn ask_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.version().and_then(|v| v.name.clone()).unwrap_or_default();
        self.asking = Asking::Name;
        self.rename.update(cx, |input, cx| {
            input.set_value(now, window, cx);
            input.focus(window, cx);
        });
        self.shown = Held::in_field(&self.rename, cx);
        cx.notify();
    }

    fn give_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.rename.read(cx).value().trim().to_string();
        let Some(version) = self.chosen.clone().filter(|_| !name.is_empty()) else { return };
        if self.shown.typed(&self.rename, cx).is_none() {
            self.asking = Asking::Nothing;
            self.list.focus(window, cx);
            return cx.notify();
        }
        let named = self.project.update(cx, |project, cx| project.name_version(version, name, cx));
        self.list.focus(window, cx);
        self.after(named, |this, _| this.asking = Asking::Nothing, cx);
    }

    /// Deletes the chosen version, once the person has been warned.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(version) = self.chosen.clone().filter(|_| self.asking == Asking::Delete) else { return };
        let gone = self.project.update(cx, |project, cx| project.delete_version(version, cx));
        self.list.focus(window, cx);
        self.after(
            gone,
            |this, cx| {
                this.asking = Asking::Nothing;
                audio::play(Sound::Delete, cx);
            },
            cx,
        );
    }

    /// Puts the chosen version in place.
    pub fn restore(&mut self, cx: &mut Context<Self>) {
        let (Some(Ok(looked)), Some(version)) = (&self.looked, self.version()) else { return };
        let (earlier, name) = (looked.design.clone(), title(version));
        if self.project.update(cx, |project, cx| project.restore(earlier, cx)) {
            let words = format!(
                "{name} is in place. The design from before it is in the versions too, and Undo takes this back."
            );
            cx.emit(HistoryEvent::Restored(words.into()));
        } else {
            self.trouble = Some(
                "Nothing was changed. Either the design is this already, or an enforced rule forbids it."
                    .into(),
            );
            audio::play(Sound::Error, cx);
            cx.notify();
        }
    }

    fn compare(&mut self, cx: &mut Context<Self>) {
        let (Some(Ok(looked)), Some(version)) = (&self.looked, self.version()) else { return };
        let name = format!("{} · {}", title(version), self.when(version)).into();
        cx.emit(HistoryEvent::Compare { name, earlier: Box::new(looked.design.clone()) });
    }

    /// Asks where a copy of the chosen version should go, and writes it there.
    fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(Ok(looked)), Some(version)) = (&self.looked, self.version()) else { return };
        let design = looked.design.clone();
        let stem = format!("{} {}", design.project.name, title(version));
        let name = nexmap_export::file_name(&stem, "nexmap");
        let asked = cx.prompt_for_new_path(&transfer::first_folder(), Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let asked = asked.await;
            let _ = this.update(cx, |this, cx| match asked {
                Ok(Ok(Some(path))) => {
                    let (path, renamed) = transfer::with_ending(path, "design.nexmap");
                    let words = format!("Saved {}.", transfer::whole_place_of(&path));
                    // The system asked about the name it returned, and about no other.
                    let saved =
                        this.project.update(cx, |project, cx| project.save_copy(design, path, !renamed, cx));
                    this.after(
                        saved,
                        move |_, cx| {
                            audio::play(Sound::Save, cx);
                            cx.emit(HistoryEvent::Said(words.into()));
                        },
                        cx,
                    );
                }
                Ok(Err(error)) => {
                    this.trouble = Some(transfer::no_dialog(&error).into());
                    cx.notify();
                }
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    fn when(&self, version: &Version) -> String {
        let at = version.created_at;
        format!("{}, {}", day(self.clock.date(at), self.clock.today), self.clock.time(at))
    }

    // ---------- drawing ----------

    fn render_row(&self, i: usize, version: &Version, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let here = Some(&version.id) == self.chosen.as_ref();
        let named = version.name.is_some();
        let ring = here && self.list.is_focused(window) && window.last_input_was_keyboard();
        let spark = Signal::of(cx).spark;
        let id = version.id.clone();
        let words = format!("{}, {}", title(version), self.when(version));
        div()
            .id(key("history", &version.id))
            .debug_selector(move || format!("history-{i}"))
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(words)
            .aria_selected(here)
            .flex_none()
            .px_3()
            .py_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme.radius)
            .border_1()
            .border_color(if ring { theme.ring } else { transparent_black() })
            .cursor_pointer()
            .map(|el| if here { el.bg(theme.muted) } else { el.hover(|s| s.bg(theme.muted.opacity(0.5))) })
            .child(
                icon(if named { Icon::Star } else { Icon::History })
                    .size(px(14.))
                    .flex_none()
                    .text_color(if named { spark } else { theme.muted_foreground }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(title(version)))
                    .child(mono(self.when(version)).text_color(theme.muted_foreground)),
            )
            .when(version.locked, |el| el.child(badge(Tone::Neutral, "Earlier password", cx)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.list.focus(window, cx);
                this.choose(Some(id.clone()), cx);
            }))
            .into_any_element()
    }

    fn render_differences(&self, looked: &Looked, cx: &App) -> Div {
        let theme = cx.theme();
        let diff = &looked.diff;
        let rows = diff.entries.iter().take(LISTED).map(|entry| {
            // Told as the restore would do it, from the design now to this version.
            let (tone, word) = match entry.change {
                Change::Added => (Tone::Bad, "Would go"),
                Change::Removed => (Tone::Good, "Comes back"),
                Change::Changed => (Tone::Warning, "Changes"),
            };
            div()
                .flex()
                .gap_3()
                .py_1()
                .border_t_1()
                .border_color(theme.table_row_border)
                .text_xs()
                .child(div().w(px(78.)).flex_none().text_color(tone.colour(cx)).child(word))
                .child(div().flex_1().min_w_0().truncate().child(entry.name.clone()))
        });
        let more = diff.entries.len().saturating_sub(LISTED);
        div()
            .flex()
            .flex_col()
            .child(div().pb_1().child(eyebrow("If you restore it", cx)))
            .map(|el| {
                if looked.same {
                    el.child(quiet("Your design is just like this now.", cx))
                } else if diff.is_identical() && diff.moved == 0 {
                    el.child(quiet("Only details differ, such as the project's name or its views.", cx))
                } else {
                    el.children(rows)
                }
            })
            .when(more > 0, |el| el.child(quiet(format!("And {}.", count(more, "other")), cx).pt_1()))
            .when(diff.moved > 0, |el| {
                el.child(quiet(format!("{} would move back.", count(diff.moved, "device")), cx).pt_1())
            })
    }

    fn render_chosen(&self, version: &Version, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let small = window.viewport_size().height < px(700.);
        let counts = version.counts.map(in_words);
        let why = (version.name.is_some() && version.reason != VersionReason::Named)
            .then(|| version.reason.label());
        let about = [Some(self.when(version)), counts, why.map(str::to_owned)];
        let about: Vec<String> = about.into_iter().flatten().collect();
        let head = if self.asking == Asking::Name {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().child(Input::new(&self.rename).small().aria_label("Name")))
                .child(
                    Button::new("history-name")
                        .primary()
                        .small()
                        .label("Keep the name")
                        .on_click(cx.listener(|this, _, window, cx| this.give_name(window, cx))),
                )
                .child(Button::new("history-name-stop").ghost().small().label("Cancel").on_click(
                    cx.listener(|this, _, window, cx| {
                        this.asking = Asking::Nothing;
                        this.list.focus(window, cx);
                        cx.notify();
                    }),
                ))
        } else {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title(version)),
                )
                .child(
                    icon_button("history-rename", Icon::Edit, "Give it a name, which keeps it for good")
                        .on_click(cx.listener(|this, _, window, cx| this.ask_name(window, cx))),
                )
        };
        let frame = div()
            .id("history-preview")
            .debug_selector(|| "history-preview".into())
            .h(px(if small { 170. } else { 250. }))
            .flex_none()
            .w_full()
            .p_2()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border);
        let picture = match &self.looked {
            None => frame.child(quiet("Reading the version", cx)),
            Some(Err(why)) => frame.child(quiet(why.clone(), cx)),
            Some(Ok(Looked { shown: Some(shown), .. })) => frame
                .bg(gpui_kit::white())
                .role(gpui_kit::Role::Image)
                .aria_label(format!("The design as it was. {}", about.join(", ")))
                .child(img(shown.image.clone()).size_full().object_fit(ObjectFit::Contain)),
            Some(Ok(_)) => frame.child(quiet("Nothing was drawn yet.", cx)),
        };
        div()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().child(head).child(quiet(about.join("  ·  "), cx).mt_1()))
            .child(picture)
            .children(match &self.looked {
                Some(Ok(looked)) => Some(self.render_differences(looked, cx)),
                _ => None,
            })
    }

    fn render_actions(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let row = div()
            .flex_none()
            .px_5()
            .py_3()
            .flex()
            .items_center()
            .gap_2()
            .border_t_1()
            .border_color(theme.border);
        if self.asking == Asking::Delete {
            return row
                .child(
                    div()
                        .id("history-warning")
                        .role(gpui_kit::Role::Alert)
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .child("Delete this version? It cannot be brought back. Your design stays as it is."),
                )
                .child(Button::new("history-keep").outline().small().label("Keep it").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.asking = Asking::Nothing;
                        this.list.focus(window, cx);
                        cx.notify();
                    },
                )))
                .child(
                    Button::new("history-delete-now")
                        .debug_selector(|| "history-delete-now".into())
                        .danger()
                        .small()
                        .label("Delete for good")
                        .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                );
        }
        let ready = self.is_ready();
        let same = matches!(&self.looked, Some(Ok(looked)) if looked.same);
        row.child(
            Button::new("history-delete")
                .debug_selector(|| "history-delete".into())
                .ghost()
                .small()
                .icon(icon(Icon::Trash).size(px(14.)))
                .label("Delete")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.asking = Asking::Delete;
                    cx.notify();
                })),
        )
        .child(div().flex_1())
        .child(
            Button::new("history-copy")
                .outline()
                .small()
                .label("Save as a file\u{2026}")
                .disabled(!ready)
                .on_click(cx.listener(|this, _, window, cx| this.save_copy(window, cx))),
        )
        .child(
            Button::new("history-compare")
                .debug_selector(|| "history-compare".into())
                .outline()
                .small()
                .label("Compare")
                .tooltip("Shows what has changed since")
                .disabled(!ready)
                .on_click(cx.listener(|this, _, _, cx| this.compare(cx))),
        )
        .child(
            Button::new("history-restore")
                .debug_selector(|| "history-restore".into())
                .primary()
                .small()
                .label("Restore")
                .tooltip(if same {
                    "Your design is just like this now"
                } else {
                    "Puts this version in place. Undo takes it back"
                })
                .disabled(!ready || same)
                .on_click(cx.listener(|this, _, _, cx| this.restore(cx))),
        )
    }
}

impl Render for History {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let narrow = window.viewport_size().width < px(1000.);
        let rows: Vec<AnyElement> = self
            .versions()
            .iter()
            .enumerate()
            .map(|(i, version)| self.render_row(i, version, window, cx))
            .collect();
        let empty = self.versions.as_ref().is_some_and(Vec::is_empty);
        let blank = self.name.read(cx).value().trim().is_empty();
        let left = div()
            .w(px(if narrow { 270. } else { 320. }))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(border)
            .child(
                div()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .border_b_1()
                    .border_color(border)
                    .child(eyebrow("Keep the design as it is now", cx))
                    .child(Input::new(&self.name).small().aria_label("Name for this version"))
                    .child(
                        Button::new("history-save")
                            .debug_selector(|| "history-save".into())
                            .map(|b| if blank { b.outline() } else { b.primary() })
                            .small()
                            .label("Save a version")
                            .on_click(cx.listener(|this, _, window, cx| this.keep(window, cx))),
                    )
                    .children(self.trouble.clone().map(|why| {
                        div()
                            .id("history-trouble")
                            .role(gpui_kit::Role::Alert)
                            .aria_label(why.clone())
                            .text_xs()
                            .text_color(Tone::Bad.colour(cx))
                            .child(why)
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("history-list")
                            .role(gpui_kit::Role::ListBox)
                            .aria_label("Versions, the newest first. Arrow keys move.")
                            .track_focus(&self.list)
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .p_2()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                let by = match event.keystroke.key.as_str() {
                                    "up" => -1,
                                    "down" => 1,
                                    "home" => isize::MIN,
                                    "end" => isize::MAX,
                                    _ => return,
                                };
                                this.step(by, cx);
                                cx.stop_propagation();
                            }))
                            .children(rows),
                    )
                    .vertical_scrollbar(&self.scroll),
            );
        let right = div().flex_1().min_w_0().h_full().flex().flex_col();
        let right = match self.version() {
            Some(version) => {
                let chosen = self.render_chosen(version, window, cx);
                right
                    .child(div().flex_1().min_h_0().child(
                        div().id("history-chosen").size_full().overflow_y_scroll().child(chosen),
                    ))
                    .child(self.render_actions(cx))
            }
            None if empty => right.justify_center().child(nothing(
                Scene::NoHistory,
                "No versions yet",
                "One is kept as you work, and before an import, NexText, a template or automatic fixes. Name one yourself to keep it for good.",
                cx,
            )),
            None => right,
        };
        let card = overlay::card("history", "Version history", cx)
            .w(px(1040.))
            .h(px(680.))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(57.))
                    .flex_none()
                    .pl_5()
                    .pr_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Version history"),
                    )
                    .child(
                        Button::new("history-file")
                            .outline()
                            .small()
                            .label("Compare with a file\u{2026}")
                            .tooltip("Such as a colleague's copy. The file is only read")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(HistoryEvent::CompareFile))),
                    )
                    .child(
                        icon_button("history-close", Icon::Close, "Close")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    ),
            )
            .child(div().flex_1().min_h_0().flex().child(left).child(right));
        overlay::veil("history-veil", card, &self.focus, cx)
    }
}

/// Pictures of the history over a project of its own, with invented versions.
#[cfg(feature = "frames")]
pub fn shots() -> Vec<crate::frames::Shot> {
    use crate::{editor::Workbench, frames::Shot};
    use nexmap_library::{Library, NewProject, Places};
    use nexmap_plan::templates;

    struct Scene {
        under: AnyView,
        over: Entity<History>,
    }
    impl Render for Scene {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.under.clone()).child(self.over.clone())
        }
    }
    fn project(cx: &mut App) -> Option<Entity<Project>> {
        let root = std::env::temp_dir().join(format!("nexmap-frames-{}-{}", std::process::id(), Id::new()));
        let places = Places { data: root.join("data"), library: root.join("designs") };
        let (mut library, _) = Library::open(places.clone()).ok()?;
        let mut opened =
            library.create_project(templates::build("small-office")?, &NewProject::default()).ok()?;
        let mut design = opened.document.clone();
        design.project.name = "Harbour office".into();
        let steps = [
            (VersionReason::Opened, None, "campus"),
            (VersionReason::Named, Some("Agreed with the client"), "cctv"),
            (VersionReason::BeforeImport, None, "dmz"),
            (VersionReason::Auto, None, "home"),
            (VersionReason::Named, Some("Before the site survey"), "home-lab"),
            (VersionReason::BeforeFixes, None, "hotel-wifi"),
        ];
        for (reason, name, more) in steps {
            library.add_version(&opened.project, &design, reason, name).ok()?;
            templates::insert(&mut design, more, nexmap_model::Point { x: 900., y: 0. });
            design.project.description.push('.');
        }
        opened.document = design;
        drop(library);
        let store = Store::init(places, cx).ok()?;
        Some(Project::new(opened, store, cx))
    }
    let open = |chosen: usize, asking: Asking, empty: bool| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            cx.set_reduce_motion(true);
            let Some(project) = project(cx) else { return cx.new(|_| gpui_kit::Empty).into() };
            let session = project.read(cx).session.clone();
            let under = cx.new(|cx| Workbench::new(session, window, cx));
            let over = cx.new(|cx| History::new(project.clone(), window, cx));
            let versions = project.read(cx).versions(cx);
            let view = over.clone();
            window
                .spawn(cx, async move |cx| {
                    let Ok(versions) = versions.await else { return };
                    let _ = cx.update(|window, cx| {
                        view.update(cx, |view, cx| {
                            if empty {
                                view.versions = Some(Vec::new());
                                return view.choose(None, cx);
                            }
                            view.choose(versions.get(chosen).map(|v| v.id.clone()), cx);
                            view.asking = asking;
                            if asking == Asking::Name {
                                view.ask_name(window, cx);
                            }
                        })
                    });
                })
                .detach();
            cx.new(|_| Scene { under: under.into(), over }).into()
        }
    };
    let mut shots = Vec::new();
    shots.extend(Shot::both("history", 1440., 900., open(1, Asking::Nothing, false)));
    shots.extend(Shot::both("history-delete", 1440., 900., open(4, Asking::Delete, false)));
    shots.extend(Shot::both("history-empty", 1440., 900., open(0, Asking::Nothing, true)));
    shots.extend(Shot::both("history-small", 880., 600., open(1, Asking::Name, false)));
    shots
}
