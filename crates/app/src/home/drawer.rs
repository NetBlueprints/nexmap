//! One project's details, beside the list it came from.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
        input::{self as keys_of, Input, InputEvent, InputState, Textarea, TextareaState},
        menu::DropdownMenu as _,
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::{
    Activity, ActivityKind, Error, Milestone, Priority, Project, Task, TaskState, Version, VersionReason,
};
use nexmap_model::{Id, Logos};

use super::{
    MoveTaskDown, MoveTaskUp,
    change::Said,
    clock::Clock,
    data::{Kind, ago, day, due_words, grouped, in_words, only_unsaved, overdue},
    dialog::{Answer, Ask, field},
    menu::{self, item},
    next::{self, Next},
    pieces::{
        dot, focus_ring, framed, ghost, icon_button, key, mono, nothing, priority_tone, progress, quiet,
        status_badge, tag_colour, tick, tip,
    },
    view::{DragLabel, Home, HomeEvent},
};
use crate::{
    assets::icon,
    logo,
    motion::{Beat, Mark, MarkLook, MotionExt as _, dims},
    notes, secrets,
    store::{Changed, Store},
    theme::Signal,
    ui::{Held, Tone, badge, eyebrow, tab_leaves},
    watch,
};

/// Notes are kept this long after the last key, and whenever the field is left.
const PAUSE: Duration = Duration::from_millis(1500);
const WIDTH: f32 = 512.;
const RECENT: usize = 60;
/// Things to do next that are named here.
const NEXT: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    About,
    Tasks,
    Versions,
    Activity,
}

/// What has to be read for the drawer alone.
#[derive(Clone, Default)]
struct Details {
    tasks: Vec<Task>,
    /// The names of the devices that tasks are about.
    about: HashMap<Id, String>,
    milestones: Vec<Milestone>,
    versions: Vec<Version>,
    activity: Vec<Activity>,
}

enum State {
    Waiting,
    Ready(Details),
    Failed(SharedString),
}

/// A task on its way to another place in the list.
struct DraggedTask(Id, SharedString);

pub struct Drawer {
    home: WeakEntity<Home>,
    /// As the library screen last had it, in case the project goes away.
    project: Arc<Project>,
    pub tab: Tab,
    pub before: Option<FocusHandle>,
    state: State,
    /// What is next for this project, and for all as it was then: another says that the
    /// library has been read again.
    next: (Vec<next::Line>, Option<Arc<Next>>),
    /// The project's logo. `None` until its file has been read.
    logos: Option<Logos>,
    client: Entity<InputState>,
    notes: Entity<TextareaState>,
    /// What those two held after they were filled or kept.
    shown: [Held; 2],
    new_task: Entity<InputState>,
    new_milestone: Entity<InputState>,
    /// A task whose name is being changed.
    renaming: Option<(Task, Entity<InputState>, Held, Subscription)>,
    /// Notes typed and not yet kept.
    typed: bool,
    pausing: Pause,
    focus: FocusHandle,
    scroll: ScrollHandle,
    #[cfg(feature = "frames")]
    pretend: Option<(Vec<Version>, Vec<Activity>)>,
    #[cfg(feature = "frames")]
    pretend_logo: Option<Logos>,
    _events: Vec<Subscription>,
}

type Pause = gpui_kit::Task<()>;

impl Drawer {
    pub fn new(
        project: Arc<Project>,
        tab: Tab,
        home: WeakEntity<Home>,
        before: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let client = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(if project.locked { "Locked" } else { "Nobody yet" })
                .default_value(project.client.clone().unwrap_or_default())
        });
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Anything worth remembering")
                .default_value(project.notes.clone().unwrap_or_default())
        });
        let new_task = cx.new(|cx| InputState::new(window, cx).placeholder("Add a task, then press Enter"));
        let new_milestone =
            cx.new(|cx| InputState::new(window, cx).placeholder("Add a milestone, then press Enter"));
        let mut events = vec![
            cx.subscribe(&client, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Focus) {
                    secrets::came_to(&this.client.read(cx).value(), cx);
                }
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    secrets::left_field(&this.client.read(cx).value(), cx);
                    this.keep_words(cx);
                }
            }),
            cx.subscribe(&notes, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Focus => secrets::came_to(&this.notes.read(cx).value(), cx),
                InputEvent::Blur => {
                    secrets::left_field(&this.notes.read(cx).value(), cx);
                    this.keep_words(cx);
                }
                InputEvent::Change => {
                    this.typed = true;
                    this.pausing = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(PAUSE).await;
                        let _ = this.update(cx, |this, cx| this.keep_words(cx));
                    });
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe_in(&new_task, window, |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let title = input.read(cx).value().trim().to_owned();
                    if !title.is_empty() {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                        secrets::left_field(&title, cx);
                        let id = this.project.id.clone();
                        this.tell(window, cx, move |home, _, cx| home.add_task(id, title, cx));
                    }
                }
            }),
            cx.subscribe_in(&new_milestone, window, |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let title = input.read(cx).value().trim().to_owned();
                    if !title.is_empty() {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                        this.add_milestone(title, window, cx);
                    }
                }
            }),
        ];
        if let Some(store) = Store::global(cx) {
            events.push(cx.subscribe(&store, |this, _, _: &Changed, cx| {
                this.read(cx);
                this.read_logo(cx);
            }));
        }
        if let Some(home) = home.upgrade() {
            events.push(cx.observe(&home, |_, _, cx| cx.notify()));
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            home,
            project,
            tab,
            before,
            state: State::Waiting,
            next: (Vec::new(), None),
            logos: None,
            shown: [Held::in_field(&client, cx), Held::new(notes.read(cx).value())],
            client,
            notes,
            new_task,
            new_milestone,
            renaming: None,
            typed: false,
            pausing: Pause::ready(()),
            focus,
            scroll: ScrollHandle::new(),
            #[cfg(feature = "frames")]
            pretend: None,
            #[cfg(feature = "frames")]
            pretend_logo: None,
            _events: events,
        };
        this.read(cx);
        this.read_logo(cx);
        this
    }

    /// Reads the logo out of the project's file. A protected one keeps it to itself.
    fn read_logo(&mut self, cx: &mut Context<Self>) {
        if self.project.protected || self.project.missing {
            return;
        }
        let path = self.project.path.clone();
        let read = cx.background_spawn(async move { logo::of_file(&path) });
        cx.spawn(async move |this, cx| {
            let logos = read.await;
            let _ = this.update(cx, |this, cx| {
                #[cfg(feature = "frames")]
                let logos = this.pretend_logo.clone().unwrap_or(logos);
                this.logos = Some(logos);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows this logo whatever the file says.
    #[cfg(feature = "frames")]
    pub fn pretend_logo(&mut self, logos: Logos) {
        self.pretend_logo = Some(logos);
    }

    /// Shows this history whatever the library says.
    #[cfg(feature = "frames")]
    pub fn pretend(&mut self, versions: Vec<Version>, activity: Vec<Activity>) {
        self.pretend = Some((versions, activity));
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        // What is in a protected project cannot be read until it is opened.
        if self.project.locked {
            let id = self.project.id.clone();
            return self.fetch(
                move |l| Ok(Details { activity: l.activity(Some(&id), RECENT)?, ..Default::default() }),
                cx,
            );
        }
        let id = self.project.id.clone();
        self.fetch(
            move |l| {
                Ok(Details {
                    tasks: l.tasks(&id)?,
                    about: l.task_objects(&id)?,
                    milestones: l.milestones(&id)?,
                    versions: l.versions(&id)?,
                    activity: l.activity(Some(&id), RECENT)?,
                })
            },
            cx,
        );
    }

    fn fetch(
        &mut self,
        work: impl FnOnce(&mut nexmap_library::Library) -> Result<Details, Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = Store::global(cx) else {
            self.state = State::Failed("The project library is not open.".into());
            return;
        };
        let read = store.read(cx).read(cx, work);
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                #[cfg(feature = "frames")]
                let read = read.map(|mut details| {
                    if let Some((versions, activity)) = this.pretend.clone() {
                        (details.versions, details.activity) = (versions, activity);
                    }
                    details
                });
                this.state = match read {
                    Ok(details) => State::Ready(details),
                    Err(error) => State::Failed(error.to_string().into()),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs something on the library screen, once this drawer has been let go.
    fn tell(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Home, &mut Window, &mut Context<Home>) + 'static,
    ) {
        let home = self.home.clone();
        window.defer(cx, move |window, cx| {
            let _ = home.update(cx, |home, cx| act(home, window, cx));
        });
    }

    /// Stores what stands in the fields, before the library is left.
    pub fn keep_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_renaming(window, cx);
        self.keep_words(cx);
    }

    /// Keeps the client and notes, if they have changed.
    pub fn keep_words(&mut self, cx: &mut Context<Self>) {
        self.typed = false;
        self.pausing = Pause::ready(());
        if self.project.locked {
            return;
        }
        let words = |text: SharedString| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
        let now = [self.client.read(cx).value(), self.notes.read(cx).value()];
        let [client, notes] = [0, 1].map(|i| self.shown[i].changed(now[i].clone()).map(words));
        self.shown = now.map(Held::new);
        let (home, id) = (self.home.clone(), self.project.id.clone());
        cx.defer(move |cx| {
            let _ = home.update(cx, |home, cx| {
                let Some(project) = home.data.project(&id).cloned() else { return };
                if let Some(client) = client.filter(|client| project.client != *client) {
                    let to = client.clone();
                    home.set_detail(
                        id.clone(),
                        "Client changed",
                        |p| p.client.clone_from(&client),
                        move |d| d.client.clone_from(&to),
                        cx,
                    );
                }
                if let Some(notes) = notes.filter(|notes| project.notes != *notes) {
                    let to = notes.clone();
                    home.set_detail(
                        id,
                        "Notes changed",
                        |p| p.notes.clone_from(&notes),
                        move |d| d.notes.clone_from(&to),
                        cx,
                    );
                }
            });
        });
        cx.notify();
    }

    fn details(&self) -> Option<&Details> {
        match &self.state {
            State::Ready(details) => Some(details),
            _ => None,
        }
    }

    // ---------- tasks and milestones ----------

    fn add_milestone(&self, title: String, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.id.clone();
        let new = Milestone { id: Id::new(), project, title, due: None, done_at: None };
        self.tell(window, cx, move |home, _, cx| {
            let made = new.clone();
            home.quietly(
                "Milestone added",
                move |l| l.restore_milestone(&new),
                move |l| l.delete_milestone(&made.project, &made.id),
                cx,
            );
        });
    }

    fn change_milestone(
        &self,
        before: Milestone,
        after: Milestone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tell(window, cx, move |home, _, cx| {
            home.quietly(
                "Milestone changed",
                move |l| l.update_milestone(&after),
                move |l| l.update_milestone(&before),
                cx,
            );
        });
    }

    fn remove_milestone(&self, gone: Milestone, window: &mut Window, cx: &mut Context<Self>) {
        self.tell(window, cx, move |home, _, cx| {
            let id = gone.id.clone();
            let project = gone.project.clone();
            home.quietly(
                "Milestone removed",
                move |l| l.delete_milestone(&project, &id),
                move |l| l.restore_milestone(&gone),
                cx,
            );
        });
    }

    /// The order the tasks are in now.
    fn order(&self) -> Vec<Id> {
        self.details().map(|d| d.tasks.iter().map(|t| t.id.clone()).collect()).unwrap_or_default()
    }

    /// Puts a task just before another.
    fn place_task(&mut self, moved: &Id, before: &Id, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.order();
        let (Some(from), Some(to)) =
            (old.iter().position(|t| t == moved), old.iter().position(|t| t == before))
        else {
            return;
        };
        self.shift(old, from, to, window, cx);
    }

    fn nudge(&mut self, task: &Id, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.order();
        let Some(from) = old.iter().position(|t| t == task) else { return };
        let to = from as isize + by;
        if (0..old.len() as isize).contains(&to) {
            self.shift(old, from, to as usize, window, cx);
        }
    }

    fn shift(&mut self, old: Vec<Id>, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        let mut new = old.clone();
        let task = new.remove(from);
        new.insert(to, task);
        // Shown at once; the library's answer follows.
        if let State::Ready(details) = &mut self.state {
            let moved = details.tasks.remove(from);
            details.tasks.insert(to, moved);
        }
        let id = self.project.id.clone();
        self.tell(window, cx, move |home, _, cx| home.order_tasks(id, old, new, cx));
        cx.notify();
    }

    fn finish_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((task, input, shown, _)) = self.renaming.take() else { return };
        let title = shown.typed(&input, cx).map_or_else(|| task.title.clone(), |t| t.trim().to_owned());
        if !title.is_empty() && title != task.title {
            secrets::left_field(&title, cx);
            let after = Task { title, ..task.clone() };
            self.tell(window, cx, move |home, _, cx| {
                home.save_task(Said::quietly("Task renamed"), task, after, cx);
            });
        }
        cx.notify();
    }

    /// Leaves a task its old name, if somebody is changing it.
    pub fn stop_renaming(&mut self, cx: &mut Context<Self>) -> bool {
        let stopped = self.renaming.take().is_some();
        if stopped {
            cx.notify();
        }
        stopped
    }

    fn rename_task(&mut self, task: Task, window: &mut Window, cx: &mut Context<Self>) {
        secrets::came_to(&task.title, cx);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(task.title.clone()));
        let shown = Held::in_field(&input, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.finish_renaming(window, cx);
            }
        });
        self.renaming = Some((task, input, shown, events));
        cx.notify();
    }

    fn name_version(&self, version: &Version, window: &mut Window, cx: &mut Context<Self>) {
        let (id, version) = (self.project.id.clone(), version.clone());
        self.tell(window, cx, move |home, window, cx| {
            let ask = Ask {
                title: "Name this version".into(),
                hint: "A named version is kept until you delete it. Others thin out as they age.".into(),
                label: "Name",
                value: version.name.clone().unwrap_or_default(),
                verb: "Keep it",
                password: false,
            };
            home.ask(ask, window, cx, move |home, Answer { text, .. }, cx| {
                let (one, two) = ((id.clone(), version.id.clone()), (id.clone(), version.id.clone()));
                let old = version.name.clone();
                home.quietly(
                    "Version named",
                    move |l| l.name_version(&one.0, &one.1, Some(&text)),
                    move |l| l.name_version(&two.0, &two.1, old.as_deref()),
                    cx,
                );
            });
        });
    }

    /// Asks first: a version that is deleted cannot be brought back.
    fn delete_version(&self, version: &Version, window: &mut Window, cx: &mut Context<Self>) {
        let (project, version) = (self.project.id.clone(), version.clone());
        self.tell(window, cx, move |home, window, cx| {
            home.confirm_delete_version(project, version, window, cx)
        });
    }

    // ---------- drawing ----------

    fn render_head(&self, project: &Project, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = project.id.clone();
        let (pin, home) = (id.clone(), self.home.clone());
        let pinned = project.pinned;
        div()
            .h(px(80.))
            .flex_none()
            .px_6()
            .flex()
            .items_center()
            .gap_3()
            .child(framed(if project.protected { Icon::Lock } else { Icon::Topology }, 42., None, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(project.name.clone()),
                    )
                    .child(
                        div()
                            .id("path")
                            .child(
                                mono(project.path.display().to_string())
                                    .text_ellipsis_start()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .tooltip(tip(project.path.display().to_string())),
                    ),
            )
            .child(
                icon_button("drawer-pin", Icon::Pin, if pinned { "Unpin" } else { "Pin" })
                    .when(pinned, |b| b.text_color(Signal::of(cx).spark))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let ids = vec![pin.clone()];
                        this.tell(window, cx, move |home, _, cx| home.toggle_pin(ids, cx));
                    })),
            )
            .child(
                icon_button("drawer-more", Icon::More, "More")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                        menu::projects(menu, vec![id.clone()], &home, window, cx)
                    }),
            )
            .child(icon_button("drawer-close", Icon::Close, "Close").on_click(cx.listener(
                |this, _, window, cx| this.tell(window, cx, |home, window, cx| home.close_drawer(window, cx)),
            )))
    }

    fn render_tabs(&self, project: &Project, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let versions = self.details().map_or(0, |d| d.versions.len());
        let tabs = [
            ("tab-about", "About", Tab::About, 0),
            ("tab-tasks", "Tasks", Tab::Tasks, project.open_tasks as usize),
            ("tab-versions", "Versions", Tab::Versions, versions),
            ("tab-activity", "Activity", Tab::Activity, 0),
        ];
        let mark = Mark::new("mark");
        div()
            .id("tabs")
            .role(gpui_kit::Role::TabList)
            .aria_label("Parts of the project")
            .flex_none()
            .px_6()
            .flex()
            .gap_5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(mark.under(MarkLook::line(cx.theme().foreground)))
            .children(tabs.map(|(id, label, tab, n)| {
                let here = self.tab == tab;
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .role(gpui_kit::Role::Tab)
                    .aria_label(label)
                    .aria_selected(here)
                    .tab_index(0)
                    .relative()
                    .h(px(36.))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .border_1()
                    .border_color(cx.theme().popover)
                    .focus_visible(|s| focus_ring(s, cx))
                    .font_weight(if here { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                    .text_color(if here { cx.theme().foreground } else { cx.theme().muted_foreground })
                    .hover(|s| s.text_color(cx.theme().foreground))
                    .child(label)
                    .when(n > 0, |el| el.child(mono(grouped(n)).text_color(cx.theme().muted_foreground)))
                    .children(here.then(|| mark.here(id).left_0().right_0().bottom(px(-1.)).h(px(2.))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = tab;
                        this.scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }))
            }))
    }

    /// Something about the project that has to be dealt with first.
    fn notice(&self, tone: Tone, glyph: Icon, words: &'static str, action: Option<Button>, cx: &App) -> Div {
        let colour = tone.colour(cx);
        div()
            .px_3()
            .py_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(colour.opacity(0.35))
            .bg(colour.opacity(0.07))
            .child(icon(glyph).size(px(16.)).text_color(colour))
            .child(div().flex_1().min_w_0().text_xs().child(words))
            .children(action.map(|b| b.h(px(28.))))
    }

    /// What is next for this project alone. Nothing where there is nothing to say, as there is
    /// the rest of the page.
    fn render_next(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let home = self.home.upgrade()?;
        let all = home.read(cx).data.next.clone();
        if !self.next.1.as_ref().is_some_and(|before| Arc::ptr_eq(before, &all)) {
            let home = home.read(cx);
            self.next = (next::of_one(&home.data, &self.project.id, &home.clock), Some(all));
        }
        // What was just done or put away goes at once.
        let data = home.read(cx).data.clone();
        let lines = self.next.0.iter().filter(|line| next::is_still(line, &data));
        let lines: Vec<_> = lines.take(NEXT).cloned().collect();
        if lines.is_empty() {
            return None;
        }
        let lines = next::lines(&lines, next::Place::Details, &self.home, cx);
        Some(div().flex().flex_col().child(eyebrow("Next", cx)).child(div().id("next").children(lines)))
    }

    /// The logo, and the way to change it.
    fn render_logo(&mut self, project: &Project, window: &mut Window, cx: &mut Context<Self>) -> Div {
        // Its file is not opened from here, and unsaved work would come back without the logo.
        let why = if project.missing {
            Some("Its file is missing.")
        } else if project.protected {
            Some("Open the project to see or change its logo. It stays behind the password.")
        } else if project.has_draft {
            Some("There is unsaved work here. Open the project to change its logo.")
        } else {
            None
        };
        let logos = self.logos.clone().unwrap_or_default();
        let on = cx.theme().popover;
        let small = logo::look(&logos, on, (150., 30.), window, cx);
        let (id, name) = (project.id.clone(), SharedString::from(project.name.clone()));
        let verb = if logos.is_empty() { "Add a logo" } else { "Change" };
        let ready = self.logos.is_some() && why.is_none();
        let given = logos.clone();
        let button = Button::new("drawer-logo")
            .outline()
            .h(px(28.))
            .label(verb)
            .accessibility_label(if logos.is_empty() { "Add a logo" } else { "Change the logo" })
            .disabled(!ready)
            .on_click(cx.listener(move |this, _, window, cx| {
                let event = HomeEvent::Logo { project: id.clone(), name: name.clone(), logos: given.clone() };
                this.tell(window, cx, move |_, _, cx| cx.emit(event));
            }));
        let row = div()
            .min_h(px(32.))
            .flex()
            .items_center()
            .gap_3()
            .children(small.map(|(s, _)| s.draw()))
            // The button stands beside what it changes, or first where there is nothing yet.
            .when(!logos.organisation.is_empty(), |el| {
                el.child(quiet(logos.organisation, cx).min_w_0().truncate())
            })
            .child(button.flex_none());
        field("Logo", div().child(row).children(why.map(|why| quiet(why, cx))), cx)
    }

    fn render_about(
        &mut self,
        project: &Arc<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = project.id.clone();
        let locked = project.locked;
        let home = self.home.clone();
        let clock = self.home.upgrade().map_or_else(Clock::read, |h| h.read(cx).clock.clone());
        let cover = self
            .home
            .update(cx, |home, cx| home.render_cover(project, true, cx).into_any_element())
            .unwrap_or_else(|_| div().into_any_element());
        let act = |id: Id| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                let id = id.clone();
                this.tell(window, cx, move |home, _, cx| home.open(&id, cx));
            })
        };
        let notices = [
            project.missing.then(|| {
                let button = Button::new("notice-find").label("Find it").on_click(act(id.clone()));
                self.notice(
                    Tone::Bad,
                    Icon::File,
                    "Its file is not where it was last seen.",
                    Some(button),
                    cx,
                )
            }),
            (project.has_draft && !project.missing).then(|| {
                let button = Button::new("notice-recover").label("Recover").on_click(act(id.clone()));
                self.notice(
                    Tone::Warning,
                    Icon::Save,
                    "There is work here that was never saved. Opening the project brings it back.",
                    Some(button),
                    cx,
                )
            }),
            locked.then(|| {
                self.notice(
                    Tone::Neutral,
                    Icon::Lock,
                    "Protected by a password. Open it to read its client, notes, tasks and versions.",
                    None,
                    cx,
                )
            }),
        ];
        let next = self.render_next(cx);
        let status = {
            let (ids, home) = (vec![id.clone()], home.clone());
            Button::new("drawer-status")
                .ghost()
                .h(px(30.))
                .px_1()
                .accessibility_label(format!("Status: {}", project.status.label()))
                .child(status_badge(project.status, cx))
                .child(icon(Icon::ChevronDown).size(px(12.)))
                .dropdown_menu(move |menu, _, cx| menu::statuses(menu, &ids, &home, cx))
        };
        let folder = {
            let (ids, home) = (vec![id.clone()], home.clone());
            let name = project.folder.as_ref().and_then(|f| {
                let home = self.home.upgrade()?;
                Some(home.read(cx).data.folder_path(f))
            });
            Button::new("drawer-folder")
                .w_full()
                .accessibility_label("Folder")
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(name.is_none(), |el| el.text_color(cx.theme().muted_foreground))
                        .child(name.unwrap_or_else(|| "No folder".into())),
                )
                .child(icon(Icon::ChevronDown).size(px(12.)))
                .dropdown_menu(move |menu, _, cx| menu::folders(menu, &ids, &home, cx))
        };
        let due = {
            let (id, now) = (id.clone(), project.due);
            let late = overdue(project, clock.today);
            Button::new("drawer-due")
                .w_full()
                .disabled(locked)
                .accessibility_label("Due date")
                .child(
                    div()
                        .flex_1()
                        .when(now.is_none(), |el| el.text_color(cx.theme().muted_foreground))
                        .when(late, |el| el.text_color(Signal::of(cx).bad))
                        .child(now.map_or("No date".into(), |due| {
                            let words = due_words(due, clock.today);
                            let exact = day(due, clock.today);
                            if words == exact { words } else { format!("{words}, {exact}") }
                        })),
                )
                .child(icon(Icon::History).size(px(13.)).text_color(cx.theme().muted_foreground))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let id = id.clone();
                    this.tell(window, cx, move |home, window, cx| {
                        home.ask_date("When is it due?", now, window, cx, move |home, date, cx| {
                            home.set_due(id.clone(), date, cx);
                        });
                    });
                }))
        };
        let logo = (!locked).then(|| self.render_logo(project, window, cx));
        let data = self.home.upgrade().map(|h| h.read(cx).data.clone()).unwrap_or_default();
        let tags = project.tags.iter().filter_map(|t| data.tag(t)).map(|tag| {
            let (project, tag_id) = (id.clone(), tag.id.clone());
            div()
                .h(px(26.))
                .pl_2()
                .pr_0p5()
                .flex()
                .items_center()
                .gap_1p5()
                .rounded(px(3.))
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .child(dot(tag_colour(&tag.color, cx), 7.))
                .child(tag.name.clone())
                .child(
                    icon_button(key("untag", &tag.id), Icon::Close, format!("Remove {}", tag.name))
                        .size(px(20.))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let (project, tag) = (project.clone(), tag_id.clone());
                            this.tell(window, cx, move |home, _, cx| {
                                home.set_tag(vec![project], tag, false, cx);
                            });
                        })),
                )
        });
        let add_tag = {
            let (ids, home) = (vec![id.clone()], home);
            Button::new("add-tag")
                .ghost()
                .h(px(26.))
                .px_1p5()
                .accessibility_label("Add a tag")
                .child(icon(Icon::Plus).size(px(12.)))
                .child(div().text_xs().child("Tag"))
                .dropdown_menu(move |menu, _, cx| menu::tags(menu, &ids, &home, cx))
        };
        let figure = |label: &'static str, value: Option<u32>, bad: bool| {
            let unknown = if label == "Open issues" { "Not known" } else { "\u{2013}" };
            div().flex_1().child(eyebrow(label, cx)).child(
                div()
                    .mt_0p5()
                    .font_family(crate::theme::MONO)
                    .when(bad, |el| el.text_color(Signal::of(cx).bad))
                    .child(value.map_or(unknown.into(), |n| grouped(n as usize))),
            )
        };
        let counts = project.counts.filter(|_| !only_unsaved(project));
        let half = |el: Div| el.flex_1().min_w_0();
        div()
            .p_6()
            .flex()
            .flex_col()
            .gap_5()
            .children(notices.into_iter().flatten())
            .children(next)
            .child(
                div()
                    .h(px(208.))
                    .flex_none()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .child(div().size_full().flex().child(cover)),
            )
            .child(
                div()
                    .flex()
                    .map(|el| match Kind::of(project) {
                        // Links are drawn on a diagram, and this has none.
                        Some(Kind::Racks) => el
                            .child(figure("Racks", counts.map(|c| c.racks), false))
                            .child(figure("Units used", project.shape.map(|s| s.units), false))
                            .child(figure("Devices", counts.map(|c| c.devices), false)),
                        _ => el
                            .child(figure("Devices", counts.map(|c| c.devices), false))
                            .child(figure("Links", counts.map(|c| c.links), false))
                            .child(figure("Racks", counts.map(|c| c.racks), false)),
                    })
                    .child(figure(
                        "Open issues",
                        project.open_issues,
                        project.open_issues.is_some_and(|n| n > 0),
                    )),
            )
            .child(div().h(px(1.)).bg(cx.theme().border))
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(half(field("Status", div().flex().ml(px(-4.)).child(status), cx)))
                    .child(half(field("Due", due, cx))),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(half(field(
                        "Client or site",
                        div()
                            .debug_selector(|| "field-Client or site".into())
                            .child(Input::new(&self.client).disabled(locked).aria_label("Client or site")),
                        cx,
                    )))
                    .child(half(field("Folder", folder, cx))),
            )
            .children(logo)
            .child(field(
                "Tags",
                div().flex().flex_wrap().items_center().gap_1p5().children(tags).child(add_tag),
                cx,
            ))
            .when(!locked, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .child(eyebrow("Notes", cx))
                                .when(self.typed, |el| el.child(quiet("Saving\u{2026}", cx))),
                        )
                        .child(
                            div()
                                .debug_selector(|| "field-Notes".into())
                                .capture_action(|_: &keys_of::Paste, _, cx| secrets::pasted(cx))
                                .child(tab_leaves(
                                    Textarea::new(&self.notes).h(px(104.)).aria_label("Notes"),
                                )),
                        )
                        .children(self.notes_hint(window, cx)),
                )
                .child(self.render_milestones(&clock, window, cx))
            })
            .into_any_element()
    }

    /// A quiet line where the notes hold what looks like a password.
    fn notes_hint(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.notes.focus_handle(cx).is_focused(window) {
            return None;
        }
        let this = cx.entity().downgrade();
        let text = self.notes.read(cx).value();
        secrets::hint("take-out-notes", &text, cx, move |text, window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.notes.update(cx, |notes, cx| notes.set_value(text, window, cx));
                this.keep_words(cx);
            });
        })
    }

    fn render_milestones(
        &self,
        clock: &Clock,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let milestones = self.details().map(|d| d.milestones.clone()).unwrap_or_default();
        let muted = cx.theme().muted_foreground;
        let last = milestones.len().saturating_sub(1);
        let now = clock.now;
        let today = clock.today;
        let rows = milestones.into_iter().enumerate().map(|(i, milestone)| {
            let done = milestone.done_at.is_some();
            let late = !done && milestone.due.is_some_and(|d| d < today);
            let (title, due) = (milestone.title.clone(), milestone.due);
            let (toggle, date, gone) = (milestone.clone(), milestone.clone(), milestone.clone());
            div()
                .relative()
                .h(px(34.))
                .flex()
                .items_center()
                .gap_3()
                // The run of milestones is a line with a stop for each.
                .when(i < last, |el| {
                    el.child(div().absolute().left(px(8.5)).top(px(26.)).h(px(16.)).w(px(1.)).bg(if done {
                        Signal::of(cx).good.opacity(0.6)
                    } else {
                        cx.theme().border
                    }))
                })
                .child(tick(key("reach", &milestone.id), &title, done, cx).on_click(cx.listener(
                    move |this, _, window, cx| {
                        let after = Milestone { done_at: (!done).then_some(now), ..toggle.clone() };
                        this.change_milestone(toggle.clone(), after, window, cx);
                    },
                )))
                .child(div().flex_1().min_w_0().truncate().when(done, |el| el.text_color(muted)).child(title))
                .child(
                    Button::new(key("milestone-due", &milestone.id))
                        .ghost()
                        .h(px(26.))
                        .px_2()
                        .accessibility_label("Due date")
                        .child(
                            mono(match due {
                                None => "Set a date".into(),
                                Some(due) if done => day(due, today),
                                Some(due) => due_words(due, today),
                            })
                            .text_color(if late {
                                Signal::of(cx).bad
                            } else {
                                muted
                            }),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let before = date.clone();
                            this.tell(window, cx, move |home, window, cx| {
                                home.ask_date(
                                    "When is it due?",
                                    before.due,
                                    window,
                                    cx,
                                    move |home, due, cx| {
                                        let (old, new) =
                                            (before.clone(), Milestone { due, ..before.clone() });
                                        home.quietly(
                                            "Milestone changed",
                                            move |l| l.update_milestone(&new),
                                            move |l| l.update_milestone(&old),
                                            cx,
                                        );
                                    },
                                );
                            });
                        })),
                )
                .child(icon_button(key("milestone-gone", &milestone.id), Icon::Close, "Remove").on_click(
                    cx.listener(move |this, _, window, cx| this.remove_milestone(gone.clone(), window, cx)),
                ))
        });
        let rows: Vec<_> = rows.collect();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(eyebrow("Milestones", cx))
            .children(rows)
            .child(Input::new(&self.new_milestone).aria_label("Add a milestone"))
    }

    fn render_locked(&self, what: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let id = self.project.id.clone();
        nothing(
            Scene::PathBlocked,
            format!("{what} are locked"),
            "This project is protected. Open it with its password to read them.",
            cx,
        )
        .child(div().mt_5().child(Button::new("unlock").primary().label("Open the project").on_click(
            cx.listener(move |this, _, window, cx| {
                let id = id.clone();
                this.tell(window, cx, move |home, _, cx| home.open(&id, cx));
            }),
        )))
        .into_any_element()
    }

    fn render_tasks(&self, project: &Project, cx: &mut Context<Self>) -> AnyElement {
        if project.locked {
            return self.render_locked("Tasks", cx);
        }
        let tasks = self.details().map(|d| d.tasks.clone()).unwrap_or_default();
        let done = tasks.iter().filter(|t| t.state == TaskState::Done).count();
        let clock = self.home.upgrade().map_or_else(Clock::read, |h| h.read(cx).clock.clone());
        let all = tasks.len();
        let rows: Vec<_> =
            tasks.into_iter().map(|t| self.render_task(t, &clock, cx).into_any_element()).collect();
        div()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                Input::new(&self.new_task)
                    .prefix(icon(Icon::Plus).size(px(14.)).text_color(cx.theme().muted_foreground))
                    .aria_label("Add a task"),
            )
            .when(all > 0, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(progress(done as f32 / all as f32, cx).flex_1())
                        .child(mono(format!("{done} of {all} done")).text_color(cx.theme().muted_foreground)),
                )
                .child(div().mx(px(-8.)).flex().flex_col().children(rows))
            })
            .when(all == 0, |el| {
                el.child(nothing(
                    Scene::NoMatches,
                    "No tasks yet",
                    "Write down what is left to do. Give a task a date and it will come to you.",
                    cx,
                ))
            })
            .into_any_element()
    }

    fn render_task(&self, task: Task, clock: &Clock, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let done = task.state == TaskState::Done;
        // When it was done has a line of its own, or it would leave no room for the name.
        let by_design = done.then(|| watch::progress_words(&task, clock)).flatten();
        let sign = watch::sign(&task, self.project.opened_at, clock, cx).filter(|_| by_design.is_none());
        let below = by_design.map(|words| watch::ask(&task.id, words, Vec::new(), cx));
        let below = below.or_else(|| {
            let words = watch::question(&task)?;
            let (yes, no) = (task.clone(), task.clone());
            let done =
                watch::answer("done", &task.id, "Done").on_click(cx.listener(move |this, _, window, cx| {
                    let task = yes.clone();
                    this.tell(window, cx, move |home, _, cx| home.tick(&task, cx));
                }));
            let keep =
                watch::answer("keep", &task.id, "Keep").on_click(cx.listener(move |this, _, window, cx| {
                    let task = no.clone();
                    this.tell(window, cx, move |home, _, cx| {
                        let after = watch::kept(&task);
                        home.save_task(Said::quietly("Task kept"), task, after, cx);
                    });
                }));
            Some(watch::ask(&task.id, words, vec![done, keep], cx))
        });
        let below = below.or_else(|| Some(watch::ask(&task.id, watch::says(&task)?, Vec::new(), cx)));
        let muted = cx.theme().muted_foreground;
        let spark = Signal::of(cx).spark;
        let late = !done && task.due.is_some_and(|d| d < clock.today);
        let id = task.id.clone();
        let (group, title) = (key("drawer-task", &id), task.title.clone());
        let editing = self.renaming.as_ref().filter(|(t, ..)| t.id == id).map(|(_, input, ..)| input.clone());
        let (ticked, named, dated) = (task.clone(), task.clone(), task.clone());
        let (over, up, down) = (id.clone(), id.clone(), id.clone());
        let more = {
            let (home, task, order) = (self.home.clone(), task.clone(), self.order());
            move |menu: gpui_kit::component::menu::PopupMenu,
                  window: &mut Window,
                  cx: &mut Context<gpui_kit::component::menu::PopupMenu>| {
                let menu = Priority::ALL.iter().rev().fold(menu.label("Priority"), |menu, priority| {
                    let (task, priority) = (task.clone(), *priority);
                    let now = task.priority == priority;
                    menu.item(
                        item(priority.label(), &home, move |home, _, cx| {
                            home.set_priority(task.clone(), priority, cx)
                        })
                        .checked(now),
                    )
                });
                let _ = (window, cx);
                let (doing, gone, order) = (task.clone(), task.clone(), order.clone());
                let started = task.state == TaskState::Doing;
                menu.separator()
                    .item(item(if started { "Not started" } else { "Started" }, &home, move |home, _, cx| {
                        let state = if started { TaskState::ToDo } else { TaskState::Doing };
                        let after = Task { state, ..doing.clone() };
                        home.save_task(Said::quietly("Task changed"), doing.clone(), after, cx);
                    }))
                    .separator()
                    .item(
                        item("Remove the task", &home, move |home, _, cx| {
                            home.delete_task(gone.clone(), order.clone(), cx);
                        })
                        .icon(icon(Icon::Trash))
                        .danger(),
                    )
            }
        };
        let row = div()
            .id(key("task", &id))
            .debug_selector(|| format!("task-{title}"))
            .group(group.clone())
            .key_context("HomeTask")
            .on_action(cx.listener(move |this, _: &MoveTaskUp, window, cx| this.nudge(&up, -1, window, cx)))
            .on_action(
                cx.listener(move |this, _: &MoveTaskDown, window, cx| this.nudge(&down, 1, window, cx)),
            )
            .min_h(px(38.))
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded(cx.theme().radius)
            .border_t_2()
            .border_color(cx.theme().popover)
            .hover(|s| s.bg(cx.theme().muted.opacity(0.7)))
            .on_drag(DraggedTask(id.clone(), title.clone().into()), |dragged, _, _, cx| {
                cx.new(|_| DragLabel(dragged.1.clone()))
            })
            .drag_over::<DraggedTask>(move |s, _, _, _| s.border_color(spark))
            .on_drop(cx.listener(move |this, dragged: &DraggedTask, window, cx| {
                this.place_task(&dragged.0, &over, window, cx);
            }))
            .child(tick(key("tick", &id), &title, done, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    let task = ticked.clone();
                    this.tell(window, cx, move |home, _, cx| home.tick(&task, cx));
                },
            )))
            .child(match editing {
                Some(input) => {
                    div().flex_1().child(Input::new(&input).aria_label("Name of the task")).into_any_element()
                }
                None => div()
                    .id("title")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(done, |el| el.line_through().text_color(muted))
                    .child(title)
                    .tooltip(tip("Click to rename. Drag, or press Alt and an arrow, to reorder."))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.rename_task(named.clone(), window, cx)),
                    )
                    .into_any_element(),
            })
            .children(sign)
            .when_some(task.object.clone(), |el, object| {
                let name = self.details().and_then(|d| d.about.get(&object).cloned());
                let (project, home) = (task.project.clone(), self.home.clone());
                el.children(name.map(|name| quiet(name, cx).max_w(px(110.)).flex_none().truncate())).child(
                    icon_button(key("at", &id), Icon::Focus, "Show it in the design").on_click(
                        move |_, _, cx| {
                            let open = HomeEvent::OpenAt { project: project.clone(), object: object.clone() };
                            let _ = home.update(cx, |_, cx| cx.emit(open));
                        },
                    ),
                )
            })
            .when(task.state == TaskState::Doing, |el| el.child(badge(Tone::Info, "Started", cx)))
            .when(task.priority >= Priority::High && !done, |el| {
                el.child(badge(priority_tone(task.priority), task.priority.label(), cx))
            })
            .child(
                Button::new(key("task-due", &id))
                    .ghost()
                    .h(px(26.))
                    .px_1p5()
                    .accessibility_label("Due date")
                    .child(match task.due {
                        Some(due) => mono(due_words(due, clock.today)).text_color(if late {
                            Signal::of(cx).bad
                        } else {
                            muted
                        }),
                        None => {
                            mono("Date").text_color(muted).opacity(0.).group_hover(group, |s| s.opacity(1.))
                        }
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let task = dated.clone();
                        this.tell(window, cx, move |home, window, cx| {
                            home.ask_date("When is it due?", task.due, window, cx, move |home, due, cx| {
                                home.set_task_due(task.clone(), due, cx);
                            });
                        });
                    })),
            )
            .child(
                icon_button(key("task-more", &id), Icon::More, "More")
                    .dropdown_menu_with_anchor(Anchor::TopRight, more),
            );
        let below = below.or_else(|| {
            let (home, own) = (self.home.clone(), task.clone());
            let hint = secrets::hint(key("take-out", &task.id), &task.title, cx, move |title, _, cx| {
                let title = title.trim().to_owned();
                // A task has a name, whatever else it loses.
                let title = if title.is_empty() { "A task without its password".into() } else { title };
                let (before, after) = (own.clone(), Task { title, ..own.clone() });
                let _ = home.update(cx, |home, cx| {
                    home.save_task(Said::quietly("Task renamed"), before, after, cx);
                });
            });
            hint.map(|line| line.id("task-hint"))
        });
        div().flex().flex_col().child(row).children(below.map(|line| line.pl(px(38.)).pb_2()))
    }

    fn render_versions(&self, project: &Project, cx: &mut Context<Self>) -> AnyElement {
        if project.locked {
            return self.render_locked("Versions", cx);
        }
        let versions = self.details().map(|d| d.versions.clone()).unwrap_or_default();
        if versions.is_empty() {
            return nothing(
                Scene::NoHistory,
                "No versions yet",
                "Earlier versions are kept as you work, and before anything large changes the design.",
                cx,
            )
            .into_any_element();
        }
        let clock = self.home.upgrade().map_or_else(Clock::read, |h| h.read(cx).clock.clone());
        let muted = cx.theme().muted_foreground;
        let missing = project.missing;
        let rows: Vec<_> = versions
            .into_iter()
            .enumerate()
            .map(|(i, version)| {
                let named = version.name.is_some();
                let title = version.name.clone().unwrap_or_else(|| version.reason.label().into());
                let when = format!(
                    "{} {}",
                    day(clock.date(version.created_at), clock.today),
                    clock.time(version.created_at)
                );
                let detail = version.counts.map(in_words);
                let (project, id, again) = (project.id.clone(), version.id.clone(), version.clone());
                let gone = version.clone();
                div()
                    .id(key("version", &version.id))
                    .min_h(px(58.))
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(i > 0, |el| el.border_t_1().border_color(cx.theme().border))
                    .child(
                        div().w(px(16.)).flex().justify_center().child(
                            icon(if named { Icon::Star } else { Icon::History })
                                .size(px(14.))
                                .text_color(if named { Signal::of(cx).spark } else { muted }),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(title))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .text_color(muted)
                                    .child(mono(when).flex_none())
                                    .children(detail.map(|d| div().text_xs().truncate().child(d)))
                                    .when(named && version.reason != VersionReason::Named, |el| {
                                        el.child(div().text_xs().truncate().child(version.reason.label()))
                                    }),
                            ),
                    )
                    .when(version.locked, |el| el.child(badge(Tone::Neutral, "Earlier password", cx)))
                    .child(
                        icon_button(key("version-gone", &version.id), Icon::Trash, "Delete the version")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.delete_version(&gone, window, cx);
                            })),
                    )
                    .when(!version.locked, |el| {
                        el.child(
                            Button::new(key("name", &version.id))
                                .ghost()
                                .h(px(28.))
                                .label(if named { "Rename" } else { "Name" })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.name_version(&again, window, cx);
                                })),
                        )
                        .child(
                            Button::new(key("bring-back", &version.id))
                                .h(px(28.))
                                .label("Restore")
                                .disabled(missing)
                                .tooltip("Opens the project with this version in place. Undo takes it back.")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let (project, version) = (project.clone(), id.clone());
                                    this.tell(window, cx, move |home, window, cx| {
                                        home.close_drawer(window, cx);
                                        cx.emit(HomeEvent::Restore { project, version });
                                    });
                                })),
                        )
                    })
            })
            .collect();
        div().px_6().py_3().flex().flex_col().children(rows).into_any_element()
    }

    fn render_activity(&self, cx: &mut Context<Self>) -> AnyElement {
        let activity = self.details().map(|d| d.activity.clone()).unwrap_or_default();
        if activity.is_empty() {
            return nothing(
                Scene::NoHistory,
                "Nothing yet",
                "What happens to this project is listed here.",
                cx,
            )
            .into_any_element();
        }
        let clock = self.home.upgrade().map_or_else(Clock::read, |h| h.read(cx).clock.clone());
        let muted = cx.theme().muted_foreground;
        let last = activity.len() - 1;
        div()
            .p_6()
            .flex()
            .flex_col()
            .children(activity.into_iter().enumerate().map(|(i, entry)| {
                let colour = match entry.kind {
                    ActivityKind::TaskDone | ActivityKind::Created | ActivityKind::Restored => {
                        Signal::of(cx).good
                    }
                    ActivityKind::Trashed => Signal::of(cx).bad,
                    ActivityKind::Status | ActivityKind::Version => Signal::of(cx).spark,
                    _ => muted.opacity(0.7),
                };
                div()
                    .relative()
                    .min_h(px(40.))
                    .flex()
                    .gap_4()
                    // One thing after another along a trace.
                    .when(i < last, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(3.))
                                .top(px(14.))
                                .bottom(px(-6.))
                                .w(px(1.))
                                .bg(cx.theme().border),
                        )
                    })
                    .child(dot(colour, 7.).mt(px(6.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(entry.kind.label())
                            .when(!entry.detail.is_empty(), |el| {
                                el.child(quiet(entry.detail.clone(), cx).truncate().pb_2())
                            }),
                    )
                    .child(mono(ago(entry.at, &clock)).mt(px(2.)).text_color(muted))
            }))
            .into_any_element()
    }
}

impl Render for Drawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = self.home.upgrade().and_then(|h| h.read(cx).data.project(&self.project.id).cloned());
        let gone = now.is_none();
        if let Some(now) = now {
            self.project = now;
        }
        let project = self.project.clone();
        let body = match (&self.state, self.tab) {
            (_, Tab::About) => self.render_about(&project, window, cx),
            (State::Waiting, _) => div()
                .p_6()
                .flex()
                .flex_col()
                .gap_4()
                .children((0..5).map(|i| {
                    div().id(i).flex().gap_3().child(ghost(relative(0.05), 16., cx)).child(ghost(
                        relative(0.8),
                        16.,
                        cx,
                    ))
                }))
                .into_any_element(),
            (State::Failed(reason), _) => {
                nothing(Scene::PathBlocked, "That did not load", reason.clone(), cx)
                    .child(
                        div().mt_5().child(
                            Button::new("drawer-retry")
                                .label("Try again")
                                .on_click(cx.listener(|this, _, _, cx| this.read(cx))),
                        ),
                    )
                    .into_any_element()
            }
            (_, Tab::Tasks) => self.render_tasks(&project, cx),
            (_, Tab::Versions) => self.render_versions(&project, cx),
            (_, Tab::Activity) => self.render_activity(cx),
        };
        if gone {
            // Trashed or deleted from in here, so there is nothing left to show.
            self.tell(window, cx, |home, window, cx| home.close_drawer(window, cx));
        }
        let (open, trash) = (project.id.clone(), project.id.clone());
        let width = WIDTH.min(f32::from(window.viewport_size().width) - 64.);
        let sheet = div()
            .id("drawer")
            .debug_selector(|| "drawer".into())
            .role(gpui_kit::Role::Dialog)
            .aria_label(project.name.clone())
            .occlude()
            .absolute()
            .top_0()
            .bottom(notes::strip(cx))
            .right_0()
            .w(px(width))
            .flex()
            .flex_col()
            .bg(cx.theme().popover)
            .border_l_1()
            .border_color(cx.theme().border)
            .shadow_xl()
            .child(self.render_head(&project, cx))
            .child(self.render_tabs(&project, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div().size_full().child(
                            div()
                                .id("drawer-body")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .child(body),
                        ),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .child(
                div()
                    .h(px(72.))
                    .flex_none()
                    .px_6()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("drawer-trash")
                            .ghost()
                            .icon(icon(Icon::Trash).size(px(15.)))
                            .label("Move to the trash")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let ids = vec![trash.clone()];
                                this.tell(window, cx, move |home, window, cx| {
                                    home.close_drawer(window, cx);
                                    home.trash(ids, cx);
                                });
                            })),
                    )
                    .child(div().flex_1())
                    .child(Button::new("drawer-done").label("Close").on_click(cx.listener(
                        |this, _, window, cx| {
                            this.tell(window, cx, |home, window, cx| home.close_drawer(window, cx));
                        },
                    )))
                    .child(
                        Button::new("drawer-open")
                            .primary()
                            .label(if project.missing { "Find the file" } else { "Open project" })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let id = open.clone();
                                this.tell(window, cx, move |home, _, cx| home.open(&id, cx));
                            })),
                    ),
            )
            // It comes from the side of the window that it belongs to.
            .comes("drawer-arrives", Beat::Open, |el, way| el.right(px(-8. * way.left)).opacity(way.clear))
            .card();
        let home = self.home.clone();
        notes::window_ground(cx)
            .track_focus(&self.focus)
            .key_context("HomeDrawer")
            .child(dims("drawer-dims", cx))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let home = home.clone();
                window.defer(cx, move |window, cx| {
                    let _ = home.update(cx, |home, cx| home.close_drawer(window, cx));
                });
            })
            .child(sheet)
            .focus_trap("drawer-trap", &self.focus)
    }
}
