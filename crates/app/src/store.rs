//! The project library, reached without ever blocking the interface.

use std::{
    cell::RefCell,
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
};

use futures::channel::oneshot;
use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Task};
use nexmap_engine::{Code, Issue, Severity, validate};
use nexmap_library::{CatalogueState, Counted, Error, Fault, Faults, Home, Library, Places, Uncounted};
use nexmap_model::Document;

use crate::watch::Wish;

/// Something in the library changed, so lists should be read again.
pub struct Changed;

/// Owns the library. Work runs on background threads, one piece at a time and in
/// the order it was asked for. It always runs to its end, even if whoever asked
/// has gone, so a save cannot be lost by closing a view.
pub struct Store {
    library: Arc<Mutex<Library>>,
    /// True when the catalogue was damaged and had to be rebuilt from the files.
    pub rebuilt: bool,
    /// Projects whose older unsaved work stayed in the list of a NexMap installed another way.
    pub two_drafts: Vec<String>,
    /// Resolves when the newest piece of work is over.
    last: RefCell<Option<oneshot::Receiver<()>>>,
    counting: Counting,
}

/// Finding out how many open issues each project has.
#[derive(Default)]
struct Counting {
    /// Somebody wants the numbers, so they are kept up from now on.
    wanted: bool,
    /// Numbers from another version have been forgotten.
    begun: bool,
    /// Something changed while it was under way.
    again: bool,
    /// Runs until every number is known that can be.
    working: Option<Task<()>>,
    /// Files that could not be read, so that they are not tried over and over.
    given_up: HashSet<Uncounted>,
}

/// Lists hear of new numbers after so many of them, and when all are there.
const TELL_EVERY: usize = 25;

/// What the library calls open issues: everything the checks list but the notes, which are
/// often fine as they are.
pub fn open_issues(document: &Document) -> u32 {
    serious(&validate(document))
}

fn serious(issues: &[Issue]) -> u32 {
    number(issues.iter().filter(|issue| issue.severity() > Severity::Info).count())
}

fn number(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Faults that are kept with what to do about them.
const FAULTS: usize = 5;

/// Everything the list keeps about a design that has to be looked at for it.
fn look(document: &Document) -> Counted {
    let issues = validate(document);
    let fault = |wish: Wish| Fault { to_do: wish.title, object: wish.object, subject: wish.subject };
    let wrong = || issues.iter().filter(|issue| issue.severity() == Severity::Error);
    // Where somebody chose to do without a part, none is missing.
    let as_is = |issue: &Issue| {
        let id = issue.objects.first().map_or("", |id| id.as_str());
        document.links.get(id).is_some_and(|l| l.as_is == Some(true))
            || document.rack_cables.get(id).is_some_and(|c| c.as_is == Some(true))
    };
    let missing: Vec<&Issue> =
        issues.iter().filter(|issue| issue.code == Code::PortBetween && !as_is(issue)).collect();
    let parts = match missing.as_slice() {
        [] => None,
        [one] => Some(fault(Wish::of(document, one))),
        more => Some(fault(Wish::of_all(Code::PortBetween, more.len()))),
    };
    let first = wrong().take(FAULTS).map(|issue| fault(Wish::of(document, issue))).collect();
    let faults = Faults { wrong: number(wrong().count()), first, parts };
    Counted::new(document, serious(&issues), faults)
}

impl EventEmitter<Changed> for Store {}

struct GlobalStore(Entity<Store>);
impl Global for GlobalStore {}

struct Closed(SharedString);
impl Global for Closed {}

impl Store {
    /// Opens the library and makes it available through [`Store::global`].
    pub fn init(places: Places, cx: &mut App) -> Result<Entity<Self>, Error> {
        Self::begin(Library::open(places)?, Vec::new(), cx)
    }

    /// The same for this computer's usual places, with whatever a NexMap installed another
    /// way has kept.
    pub fn init_home(home: Home, cx: &mut App) -> Result<Entity<Self>, Error> {
        let (library, state, brought) = Library::open_home(home)?;
        Self::begin((library, state), brought.two_drafts, cx)
    }

    fn begin(
        (library, state): (Library, CatalogueState),
        two_drafts: Vec<String>,
        cx: &mut App,
    ) -> Result<Entity<Self>, Error> {
        let store = cx.new(|_| Self {
            library: Arc::new(Mutex::new(library)),
            rebuilt: !matches!(state, CatalogueState::Ready | CatalogueState::New),
            two_drafts,
            last: RefCell::default(),
            counting: Counting::default(),
        });
        cx.subscribe(&store, |store, _: &Changed, cx| {
            store.update(cx, |store, cx| {
                if store.counting.wanted {
                    store.count_issues(cx);
                }
            });
        })
        .detach();
        // Work asked for in the last moment, such as a draft of a project that has
        // just closed, still has to reach the disk.
        cx.on_app_quit({
            let store = store.clone();
            move |cx| store.read(cx).settled(cx)
        })
        .detach();
        cx.set_global(GlobalStore(store.clone()));
        Ok(store)
    }

    /// Remembers why the library could not be opened, for the window to say.
    pub fn is_closed(why: &Error, cx: &mut App) {
        cx.set_global(Closed(why.to_string().into()));
    }

    /// Why there is no library, if one was looked for.
    pub fn why_closed(cx: &App) -> Option<SharedString> {
        cx.try_global::<Closed>().map(|closed| closed.0.clone())
    }

    /// The library, unless it could not be opened.
    pub fn global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalStore>().map(|store| store.0.clone())
    }

    /// Reads from the library at once, holding everything up. Only for start-up, before
    /// there is a window to hold up.
    pub fn now<T>(&self, work: impl FnOnce(&mut Library) -> Result<T, Error>) -> Result<T, Error> {
        work(&mut self.library.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Resolves once everything asked for so far has been done.
    pub fn settled(&self, cx: &App) -> Task<()> {
        let done = self.read(cx, |_| Ok(()));
        cx.background_spawn(async move {
            let _ = done.await;
        })
    }

    /// Reads from the library.
    pub fn read<T: Send + 'static>(
        &self,
        cx: &App,
        work: impl FnOnce(&mut Library) -> Result<T, Error> + Send + 'static,
    ) -> Task<Result<T, Error>> {
        let library = self.library.clone();
        let (over, next) = oneshot::channel();
        let before = self.last.borrow_mut().replace(next);
        let (answer, result) = oneshot::channel();
        cx.background_spawn(async move {
            if let Some(before) = before {
                let _ = before.await;
            }
            // A panic mid-call leaves SQLite's own transaction rolled back, so the
            // library is still sound.
            let value = work(&mut library.lock().unwrap_or_else(PoisonError::into_inner));
            drop(over);
            // Nobody may be waiting any more, which is fine.
            let _ = answer.send(value);
        })
        .detach();
        cx.background_spawn(async move { result.await.unwrap_or_else(|_| Err(stopped())) })
    }

    /// Finds out how many open issues each project has, where that is not known, now and
    /// after every change. Files are read one at a time, away from the library, so nothing
    /// waits for it.
    pub fn count_issues(&mut self, cx: &mut Context<Self>) {
        self.counting.wanted = true;
        if self.counting.working.is_some() {
            self.counting.again = true;
            return;
        }
        self.counting.working = Some(cx.spawn(async move |this, cx| {
            loop {
                // What is still unknown is asked for again, because more may have come.
                let Ok(list) = this.update(cx, |this, cx| {
                    // Once is enough. Another version that is open as well counts for itself, and
                    // the two would go on starting each other from the beginning.
                    let first = !std::mem::replace(&mut this.counting.begun, true);
                    this.read(cx, move |library| {
                        if first {
                            library.begin_counting(env!("CARGO_PKG_VERSION"))?;
                        }
                        library.uncounted()
                    })
                }) else {
                    return;
                };
                let list = list.await.unwrap_or_default();
                let Ok(list) = this.update(cx, |this, _| {
                    let given_up = &this.counting.given_up;
                    list.into_iter().filter(|project| !given_up.contains(project)).collect::<Vec<_>>()
                }) else {
                    return;
                };
                if list.is_empty() {
                    let done = this.update(cx, |this, _| {
                        let again = std::mem::take(&mut this.counting.again);
                        if !again {
                            this.counting.working = None;
                        }
                        !again
                    });
                    if done.unwrap_or(true) {
                        return;
                    }
                    continue;
                }
                let last = list.len() - 1;
                let mut untold = false;
                for (i, project) in list.into_iter().enumerate() {
                    let found = cx.background_spawn(async move {
                        let found = project.read().map(|document| look(&document));
                        (project, found)
                    });
                    let (project, found) = found.await;
                    let noted = this.update(cx, |this, cx| match found {
                        Ok(found) => {
                            let of = project.clone();
                            this.read(cx, move |library| library.count_issues(&of, &found))
                        }
                        Err(_) => Task::ready(Ok(false)),
                    });
                    let Ok(noted) = noted else { return };
                    let noted = noted.await.unwrap_or(false);
                    untold |= noted;
                    let told = this.update(cx, |this, cx| {
                        if !noted {
                            this.counting.given_up.insert(project);
                        }
                        if untold && (i == last || (i + 1) % TELL_EVERY == 0) {
                            untold = false;
                            cx.emit(Changed);
                        }
                    });
                    if told.is_err() {
                        return;
                    }
                }
            }
        }));
    }

    /// Changes the library, then tells every list to read again.
    pub fn write<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Library) -> Result<T, Error> + Send + 'static,
    ) -> Task<Result<T, Error>> {
        let task = self.read(cx, work);
        let (answer, result) = oneshot::channel();
        // Announced from a task of its own, so lists hear of the change even if
        // whoever asked for it has stopped waiting.
        cx.spawn(async move |this, cx| {
            let value = task.await;
            // Even a failed change may have done part of its work.
            let _ = this.update(cx, |_, cx| cx.emit(Changed));
            let _ = answer.send(value);
        })
        .detach();
        cx.background_spawn(async move { result.await.unwrap_or_else(|_| Err(stopped())) })
    }
}

/// The library gave no answer, which only a bug in it can cause.
fn stopped() -> Error {
    Error::Io {
        action: "use",
        path: "the library".into(),
        source: std::io::Error::other("it stopped unexpectedly"),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use nexmap_library::NewProject;
    use nexmap_model::Document;

    use super::*;

    fn store(folder: &std::path::Path, cx: &mut TestAppContext) -> Entity<Store> {
        let places = Places { data: folder.join("data"), library: folder.join("designs") };
        cx.update(|cx| Store::init(places, cx)).expect("a library in an empty folder")
    }

    #[gpui_kit::test]
    async fn work_runs_in_order_even_when_nobody_waits(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let store = store(folder.path(), cx);
        for i in 0..20 {
            drop(store.update(cx, |store, cx| store.write(cx, move |l| l.set_setting("n", &i.into()))));
        }
        let last = store.read_with(cx, |store, cx| store.read(cx, |l| l.setting("n"))).await;
        assert_eq!(last.expect("a setting"), Some(19.into()));
    }

    type Work = Box<dyn FnOnce(&mut Library) -> Result<(), Error> + Send>;

    /// Two devices with one address, and one that was never plugged in.
    fn faulty(name: &str) -> Document {
        let mut document = Document::new(name);
        for x in [0., 200.] {
            let mut device = nexmap_model::Device::new(nexmap_model::DeviceType::Switch, x, 0., "l".into());
            device.name = format!("SW-{x}");
            device.management_ip = Some("192.0.2.1".into());
            document.devices.insert(device);
        }
        document
    }

    #[gpui_kit::test]
    fn open_issues_are_counted_where_they_can_be_known(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let store = store(folder.path(), cx);
        let want = open_issues(&faulty(""));
        assert!(want > 0);
        let library = |work: Work, cx: &mut TestAppContext| {
            drop(store.update(cx, |store, cx| store.write(cx, work)));
            cx.run_until_parked();
        };
        let known = |cx: &mut TestAppContext| -> Vec<(String, Option<u32>)> {
            let list =
                store.read_with(cx, |store, _| store.now(|l| l.projects(&Default::default()))).unwrap();
            let mut list: Vec<_> = list.into_iter().map(|p| (p.name, p.open_issues)).collect();
            list.sort();
            list
        };
        let make = |l: &mut Library, document, password| {
            l.create_project(document, &NewProject { password, ..NewProject::default() }).map(drop)
        };
        library(
            Box::new(move |l| {
                make(l, faulty("Faulty"), None)?;
                make(l, Document::new("Fine"), None)?;
                make(l, faulty("Secret"), Some("invented words"))
            }),
            cx,
        );
        // A library from an earlier version knows none of them.
        assert_eq!(known(cx).iter().filter(|(_, n)| n.is_some()).count(), 0);
        store.update(cx, |store, cx| store.count_issues(cx));
        cx.run_until_parked();
        let all = [("Faulty".into(), Some(want)), ("Fine".into(), Some(0)), ("Secret".into(), None)];
        assert_eq!(known(cx), all);

        // Saving counts again, and so does a file that was changed by something else.
        library(
            Box::new(|l| {
                let id =
                    l.projects(&Default::default())?.iter().find(|p| p.name == "Faulty").unwrap().id.clone();
                let mut opened = l.open_project(&id, None, nexmap_library::Mode::Edit)?;
                opened.document.devices.retain(|_| false);
                l.save(&mut opened.project, &opened.document, nexmap_library::OnConflict::Stop).map(drop)
            }),
            cx,
        );
        assert_eq!(known(cx)[0], ("Faulty".into(), Some(0)));
        let path = store.read_with(cx, |store, _| {
            store
                .now(|l| Ok(l.projects(&Default::default())?.into_iter().find(|p| p.name == "Fine").unwrap()))
        });
        let mut worse = faulty("Fine");
        let path = path.unwrap();
        worse.project.id = path.id;
        std::fs::write(&path.path, nexmap_model::to_json(&worse).unwrap()).unwrap();
        library(Box::new(|l| l.rescan().map(drop)), cx);
        assert_eq!(known(cx)[1], ("Fine".into(), Some(want)));
    }

    #[gpui_kit::test]
    async fn a_new_project_is_listed(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let store = store(folder.path(), cx);
        let made = store.update(cx, |store, cx| {
            store.write(cx, |l| l.create_project(Document::new("Branch"), &NewProject::default()).map(drop))
        });
        made.await.expect("a project");
        let listed = store.read_with(cx, |store, cx| store.read(cx, |l| l.projects(&Default::default())));
        assert_eq!(listed.await.expect("a list")[0].name, "Branch");
    }
}
