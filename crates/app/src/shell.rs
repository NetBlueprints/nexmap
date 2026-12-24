//! The main window: the opening the first time, then the open project.

use gpui_kit::{
    component::{
        ActiveTheme as _, Theme, ThemeMode, WindowExt as _, button::Button, notification::Notification,
    },
    *,
};
use nexmap_library::{Error, Mode, NewProject, OnConflict, Opened, ProjectFilter};
use nexmap_model::{Device, DeviceType, Document, Id, Link};
use serde_json::json;

use crate::{
    audio::{self, Sound},
    editor::{Canvas, Session},
    intro::{Finished, Intro, Look, Place},
    keys,
    project::{Project, SaveState, StateChanged},
    store::Store,
};

actions!(app, [Save]);

/// Where the answers given at first launch are kept. Its presence means the
/// opening has been seen.
const PROFILE: &str = "profile";

/// Sets up shortcuts that work everywhere. Call once, at start-up.
pub fn init(cx: &mut App) {
    keys::bind(cx, "Shell", [("secondary-s", Box::new(Save))]);
}

enum Stage {
    /// Finding out what to show. Normally over within a frame or two.
    Starting,
    Intro {
        view: Entity<Intro>,
        _events: Subscription,
    },
    Design {
        project: Option<Entity<Project>>,
        canvas: Entity<Canvas>,
        _state: Option<Subscription>,
    },
}

pub struct Shell {
    stage: Stage,
}

impl Shell {
    /// Shows the opening to a new person, and the last project to anyone else.
    pub fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let Some(store) = Store::global(cx) else {
            return Self::first_launch(window, cx);
        };
        let found = store.read(cx).read(cx, |library| {
            // A failed scan is no reason not to start; the library reports it.
            let _ = library.rescan();
            let last = library
                .projects(&ProjectFilter::default())?
                .into_iter()
                .filter(|p| !p.missing && !p.protected)
                .max_by_key(|p| p.opened_at)
                .map(|p| p.id);
            Ok((library.setting(PROFILE)?, last))
        });
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |this, window, cx| match found {
                Ok((Some(profile), last)) => {
                    apply_look(Look::from_word(profile["look"].as_str().unwrap_or_default()), window, cx);
                    match last {
                        Some(id) => this.open_project(id, window, cx),
                        None => this.create(Document::new("Untitled"), window, cx),
                    }
                }
                Ok((None, _)) => *this = Self::first_launch(window, cx),
                Err(error) => {
                    this.show(Document::new("Untitled"), window, cx);
                    warn(format!("{error} Your work will not be saved."), window, cx);
                }
            });
        })
        .detach();
        Self { stage: Stage::Starting }
    }

    /// Starts with the opening.
    pub fn first_launch(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let intro = cx.new(|cx| Intro::new(window, cx));
        let events = cx.subscribe_in(&intro, window, |this, _, Finished(choices), window, cx| {
            apply_look(choices.look, window, cx);
            if let Some(store) = Store::global(cx) {
                let profile = json!({
                    "name": choices.name,
                    "place": choices.place.word(),
                    "look": choices.look.word(),
                });
                store
                    .update(cx, |store, cx| store.write(cx, move |l| l.set_setting(PROFILE, &profile)))
                    .detach_and_log_err(cx);
            }
            this.create(starter(choices.place), window, cx);
        });
        Self { stage: Stage::Intro { view: intro, _events: events } }
    }

    /// Makes a design a project of its own and opens it. Without a library it is
    /// still shown, so nothing already drawn is lost.
    pub fn create(&mut self, document: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.show(document.clone(), window, cx);
        let Some(store) = Store::global(cx) else {
            warn("The project library could not be opened. Your work will not be saved.", window, cx);
            return;
        };
        let opened = store.update(cx, |store, cx| {
            store.write(cx, move |l| l.create_project(document, &NewProject::default()))
        });
        self.take_over(opened, store, window, cx);
    }

    pub fn open_project(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = Store::global(cx) else { return };
        let opened =
            store.update(cx, |store, cx| store.write(cx, move |l| l.open_project(&id, None, Mode::Edit)));
        self.take_over(opened, store, window, cx);
    }

    fn take_over(
        &mut self,
        opened: Task<Result<Opened, Error>>,
        store: Entity<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let opened = opened.await;
            let _ = this.update_in(cx, |this, window, cx| match opened {
                Ok(opened) => {
                    let project = Project::new(opened, store, cx);
                    let (recovered, repairs) =
                        project.read_with(cx, |project, _| (project.recovered, project.repairs.clone()));
                    this.hold(project, window, cx);
                    if recovered {
                        inform(
                            "Your unsaved changes from last time are back. Undo returns to the saved file.",
                            window,
                            cx,
                        );
                    }
                    if let Some(repairs) = repairs {
                        warn(repairs, window, cx);
                    }
                }
                Err(error) => {
                    if matches!(this.stage, Stage::Starting) {
                        this.show(Document::new("Untitled"), window, cx);
                    }
                    warn(error.to_string(), window, cx);
                }
            });
        })
        .detach();
    }

    /// Shows a design that belongs to no file.
    pub fn show(&mut self, document: Document, window: &mut Window, cx: &mut Context<Self>) {
        let session = cx.new(|_| Session::new(document));
        self.enter(None, session, window, cx);
    }

    fn hold(&mut self, project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) {
        let session = project.read(cx).session.clone();
        self.enter(Some(project), session, window, cx);
    }

    fn enter(
        &mut self,
        project: Option<Entity<Project>>,
        session: Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let canvas = cx.new(|cx| Canvas::new(session, cx));
        canvas.focus_handle(cx).focus(window, cx);
        let state = project.as_ref().map(|project| {
            cx.subscribe_in(project, window, |_, project, _: &StateChanged, window, cx| {
                match project.read(cx).state().clone() {
                    SaveState::Failed(reason) => warn(reason, window, cx),
                    SaveState::Conflict(reason) => conflict(project.clone(), reason, window, cx),
                    _ => {}
                }
                title(project, window, cx);
            })
        });
        if let Some(project) = &project {
            title(project, window, cx);
        }
        self.stage = Stage::Design { project, canvas, _state: state };
        cx.notify();
    }

    pub fn is_open(&self) -> bool {
        matches!(self.stage, Stage::Design { .. })
    }

    /// The open project, once it has a file.
    pub fn project(&self) -> Option<&Entity<Project>> {
        match &self.stage {
            Stage::Design { project, .. } => project.as_ref(),
            _ => None,
        }
    }

    fn save(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(project) = self.project() {
            project.update(cx, |project, cx| project.save(OnConflict::Stop, cx));
            audio::play(Sound::Save, cx);
        }
    }
}

fn apply_look(look: Look, window: &mut Window, cx: &mut App) {
    match look {
        Look::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        Look::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
        Look::System => Theme::sync_system_appearance(Some(window), cx),
    }
}

/// Names the window after the project, with a dot while there is unsaved work.
fn title(project: &Entity<Project>, window: &mut Window, cx: &App) {
    let project = project.read(cx);
    let unsaved = !matches!(project.state(), SaveState::Saved | SaveState::Saving);
    let name = &project.session.read(cx).document().project.name;
    window.set_window_title(&format!("{}{name} – NexMap", if unsaved { "● " } else { "" }));
    window.set_window_edited(unsaved);
}

fn inform(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::info(text), cx);
}

fn warn(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::warning(text).autohide(false), cx);
}

/// Says the file changed on disk, and offers to keep this version. The other one
/// is kept in the project's history.
fn conflict(project: Entity<Project>, reason: SharedString, window: &mut Window, cx: &mut App) {
    let notice =
        Notification::warning(reason).title("The file has changed").autohide(false).action(move |_, _, _| {
            let project = project.clone();
            Button::new("keep-mine").label("Save mine, keep the other in history").on_click(
                move |_, _, cx| {
                    project.update(cx, |project, cx| project.save(OnConflict::Replace, cx));
                },
            )
        });
    window.push_notification(notice, cx);
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Shell")
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(Self::save))
            .child(match &self.stage {
                Stage::Starting => div().into_any_element(),
                Stage::Intro { view, .. } => view.clone().into_any_element(),
                Stage::Design { canvas, .. } => canvas.clone().into_any_element(),
            })
    }
}

/// A small first drawing to suit what the person said they look after.
pub fn starter(place: Place) -> Document {
    use DeviceType as T;
    let (name, rows): (&str, Vec<Vec<(DeviceType, &str)>>) = match place {
        Place::Home => (
            "Home network",
            vec![
                vec![(T::Isp, "Internet")],
                vec![(T::Router, "Router")],
                vec![
                    (T::AccessPoint, "Wi-Fi"),
                    (T::Laptop, "Laptop"),
                    (T::Nas, "Storage"),
                    (T::Printer, "Printer"),
                ],
            ],
        ),
        Place::Office => (
            "Office network",
            vec![
                vec![(T::Isp, "Internet")],
                vec![(T::Firewall, "FW-1")],
                vec![(T::Switch, "SW-1")],
                vec![
                    (T::AccessPoint, "AP-1"),
                    (T::EndUser, "Desk 1"),
                    (T::IpPhone, "Phone 1"),
                    (T::Server, "Files"),
                    (T::Printer, "Printer"),
                ],
            ],
        ),
        Place::Campus => (
            "Campus network",
            vec![
                vec![(T::Isp, "Internet")],
                vec![(T::Firewall, "FW-1")],
                vec![(T::Router, "Core")],
                vec![(T::Switch, "North"), (T::Switch, "East"), (T::Switch, "South"), (T::Switch, "West")],
            ],
        ),
        Place::DataCentre => (
            "Data centre",
            vec![
                vec![(T::Router, "Border")],
                vec![(T::Switch, "Spine 1")],
                vec![
                    (T::Switch, "Leaf 1"),
                    (T::Switch, "Leaf 2"),
                    (T::Switch, "Leaf 3"),
                    (T::Storage, "Storage"),
                ],
            ],
        ),
        Place::Learning => (
            "My first network",
            vec![
                vec![(T::Router, "Router")],
                vec![(T::Switch, "Switch")],
                vec![(T::EndUser, "Computer A"), (T::EndUser, "Computer B")],
            ],
        ),
    };

    let mut document = Document::new(name);
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let mut parent = None;
    for (y, row) in rows.into_iter().enumerate() {
        let left = -(row.len() as f64 - 1.) * 70.;
        let mut first = None;
        for (x, (kind, label)) in row.into_iter().enumerate() {
            let device = Device::new(kind, left + x as f64 * 140., y as f64 * 120., layer.clone());
            let id = device.id.clone();
            document.devices.insert(Device { name: label.into(), ..device });
            if let Some(parent) = &parent {
                document.links.insert(Link::new(Clone::clone(parent), id.clone(), layer.clone()));
            }
            first.get_or_insert(id);
        }
        parent = first;
    }
    document
}
