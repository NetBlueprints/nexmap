//! The project library, reached without ever blocking the interface.

use std::{
    cell::RefCell,
    sync::{Arc, Mutex, PoisonError},
};

use futures::channel::oneshot;
use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Task};
use nexmap_library::{CatalogueState, Error, Library, Places};

/// Something in the library changed, so lists should be read again.
pub struct Changed;

/// Owns the library. Work runs on background threads, one piece at a time and in
/// the order it was asked for. It always runs to its end, even if whoever asked
/// has gone, so a save cannot be lost by closing a view.
pub struct Store {
    library: Arc<Mutex<Library>>,
    /// True when the catalogue was damaged and had to be rebuilt from the files.
    pub rebuilt: bool,
    /// Resolves when the newest piece of work is over.
    last: RefCell<Option<oneshot::Receiver<()>>>,
}

impl EventEmitter<Changed> for Store {}

struct GlobalStore(Entity<Store>);
impl Global for GlobalStore {}

struct Closed(SharedString);
impl Global for Closed {}

impl Store {
    /// Opens the library and makes it available through [`Store::global`].
    pub fn init(places: Places, cx: &mut App) -> Result<Entity<Self>, Error> {
        let (library, state) = Library::open(places)?;
        let store = cx.new(|_| Self {
            library: Arc::new(Mutex::new(library)),
            rebuilt: !matches!(state, CatalogueState::Ready | CatalogueState::New),
            last: RefCell::default(),
        });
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
