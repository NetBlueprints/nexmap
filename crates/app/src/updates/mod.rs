//! New versions, as the app sees them: whether it may look, what it found, and how far
//! fetching has come. One of these is shared by everything on screen.
//!
//! Nothing is fetched until the person has said so, either by asking for it or by
//! choosing to have it done once a day.

mod notice;
#[cfg(feature = "frames")]
mod shots;
mod view;
mod whats_new;
mod words;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use gpui_kit::{App, AppContext as _, Context, Entity, Global, SharedString, Task, Window};
use nexmap_update::{
    Asset, Client, Error, Found, Install, Manifest, Version,
    install::{Outcome, Restart},
    starts,
};
pub(crate) use notice::to_reopen;
use serde_json::{Value, json};
#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{UpdatesEvent, UpdatesView};
pub use whats_new::{WhatsNew, WhatsNewEvent};
pub use words::{News, all_news, draw as draw_news, news_since};

use crate::motion;
use crate::{
    home::clock::Clock,
    report::crash,
    settings::{self, Updates as Choice},
    store::Store,
};

/// Where it is kept in the library.
const KEPT: &str = "updates";
const DAY: i64 = 24 * 60 * 60 * 1000;
/// How often to see whether a day has passed.
const HOUR: Duration = Duration::from_secs(60 * 60);
/// How long this version has to be open before the one before it is let go of.
const SETTLED: Duration = Duration::from_secs(4);
/// How often the progress on screen moves.
const STEP: Duration = Duration::from_millis(120);

/// A newer version, and what there is of it for this computer.
#[derive(Clone)]
pub struct Newer {
    pub manifest: Arc<Manifest>,
    pub news: Arc<[News]>,
    /// The file to fetch, or why there is none.
    pub file: Result<Asset, SharedString>,
}

#[derive(Clone, Default)]
pub enum State {
    #[default]
    Idle,
    Looking,
    /// This is the newest version.
    Newest,
    Found,
    /// How many bytes there are so far.
    Fetching(u64),
    /// Downloaded and checked.
    Ready(PathBuf),
    Installing,
    /// The last step is the person's.
    ByHand {
        words: SharedString,
        command: Option<SharedString>,
        show: Option<PathBuf>,
    },
    Failed {
        words: SharedString,
        /// The download page is the better way on.
        page: bool,
    },
}

/// Something to tell the person, once, when they are at the library.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// What was written down when the app last stopped by itself.
    Crash(String),
    NotInstalled(SharedString),
    /// This version did not open, so the one before it is back.
    WentBack(SharedString),
    /// This version is new here.
    News,
    /// Whether to look for new versions.
    Ask,
}

pub struct Updates {
    client: Option<Client>,
    /// Not known until it has been looked into.
    install: Option<Install>,
    /// The app's own folder.
    data: Option<PathBuf>,
    /// Where downloads are kept.
    downloads: Option<PathBuf>,
    version: Version,
    pub state: State,
    pub newer: Option<Newer>,
    /// The newest version heard of, which may be from another day.
    known: Option<Version>,
    /// The version that ran here before this one, if it left word.
    before: Option<Version>,
    /// The newest version that ever ran here. One from the Store and one from the installer
    /// can take turns.
    ran: Option<Version>,
    /// The version that did not open here. It is not pointed out again.
    bad: Option<Version>,
    /// A window of this version has been drawn, so it works.
    drawn: bool,
    /// The record of the last look has been read. Until then none is written over it.
    begun: bool,
    /// When GitHub was last asked.
    pub looked: Option<i64>,
    notices: Vec<Notice>,
    /// What to open once this has closed.
    restart: Option<Restart>,
    stop: Arc<AtomicBool>,
    /// Counts what was begun, so that an answer to something given up is ignored.
    turn: u64,
    _daily: Task<()>,
}

struct GlobalUpdates(Entity<Updates>);
impl Global for GlobalUpdates {}

/// Gets ready to look for new versions. Nothing is asked of anyone yet. `data` is the
/// app's own folder, and `downloads` where new versions are kept.
pub fn init(data: &Path, downloads: &Path, cx: &mut App) {
    let version = this_version();
    // Known from the start, so that nothing is ever asked from the Store's.
    let (install, client) = if nexmap_update::install::is_from_store() {
        (Some(Install::Store), None)
    } else {
        (None, Client::new(version.clone()).ok())
    };
    make(client, install, Some((data.into(), downloads.into())), version, cx);
}

/// For tests and pictures: a client and a way of installing of their own.
#[doc(hidden)]
pub fn init_with(
    client: Option<Client>,
    install: Install,
    data: &Path,
    version: Version,
    cx: &mut App,
) -> Entity<Updates> {
    make(client, Some(install), Some((data.into(), data.join("updates"))), version, cx)
}

fn make(
    client: Option<Client>,
    install: Option<Install>,
    folders: Option<(PathBuf, PathBuf)>,
    version: Version,
    cx: &mut App,
) -> Entity<Updates> {
    let (data, downloads) = folders.unzip();
    let updates = cx.new(|cx| {
        // Choosing "automatically" in the settings counts at once.
        settings::observe(cx, |this: &mut Updates, cx| this.look_if_due(cx));
        Updates {
            client,
            install,
            data,
            downloads,
            version,
            state: State::Idle,
            newer: None,
            known: None,
            before: None,
            ran: None,
            bad: None,
            drawn: false,
            begun: false,
            looked: None,
            notices: Vec::new(),
            restart: None,
            stop: Arc::default(),
            turn: 0,
            _daily: Task::ready(()),
        }
    });
    cx.set_global(GlobalUpdates(updates.clone()));
    updates
}

pub fn this_version() -> Version {
    // The workspace's version is checked by Cargo, so this never falls back.
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

/// The one shared by the whole app. Without [`init`] it can do nothing, and says so.
pub fn of(cx: &mut App) -> Entity<Updates> {
    match cx.try_global::<GlobalUpdates>() {
        Some(updates) => updates.0.clone(),
        None => make(None, None, None, this_version(), cx),
    }
}

/// The same, for use while drawing.
pub fn existing(cx: &App) -> Option<Entity<Updates>> {
    cx.try_global::<GlobalUpdates>().map(|updates| updates.0.clone())
}

/// Call when the library is open. `returning` is false for someone who has never been
/// here, for whom nothing is new.
pub fn opened(returning: bool, cx: &mut App) {
    let (Some(updates), Some(store)) = (existing(cx), Store::global(cx)) else { return };
    let kept = store.read(cx).read(cx, |library| library.setting(KEPT));
    updates.update(cx, |updates, cx| {
        let (data, install) = (updates.data.clone(), updates.install.clone());
        let found = cx.background_spawn(async move {
            (data.and_then(|data| crash::take(&data)), install.unwrap_or_else(Install::here))
        });
        cx.spawn(async move |this, cx| {
            let kept = kept.await.ok().flatten().unwrap_or(Value::Null);
            let (note, install) = found.await;
            let _ = this.update(cx, |this: &mut Updates, cx| {
                // Known before anything is asked, as a Flatpak has nothing to ask.
                this.install = Some(install);
                this.begin(&kept, note, returning, cx);
            });
        })
        .detach();
        updates._daily = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(HOUR).await;
                if this.update(cx, |this: &mut Updates, cx| this.look_if_due(cx)).is_err() {
                    break;
                }
            }
        });
    });
}

/// Watches for the first window to have been drawn. Until then an update can be undone.
pub fn watch(window: &Window, cx: &App) {
    let Some(updates) = existing(cx) else { return };
    // The first of these comes just before a frame is drawn, and the second after it.
    motion::next_frame(window, move |window, _| {
        motion::next_frame(window, move |_, cx| updates.update(cx, Updates::works));
    });
}

/// Call last thing before the window goes. Has the new version open once this one has
/// closed, if one was just installed.
pub fn leave(cx: &mut App) -> Result<(), String> {
    let Some(updates) = existing(cx) else { return Ok(()) };
    updates.update(cx, |updates, cx| {
        // Someone closed the window, so they had one.
        updates.works(cx);
        let Some(restart) = updates.restart.take() else { return Ok(()) };
        restart.start().map_err(|error| {
            let words = format!("The new version could not be opened. {error}");
            updates.fail(words.clone(), true, cx);
            words
        })
    })
}

/// Whether a day has passed. A clock that was put back does not stop it for ever.
fn is_due(looked: Option<i64>, now: i64) -> bool {
    looked.is_none_or(|looked| now < looked || now - looked >= DAY)
}

impl Updates {
    pub fn version(&self) -> &Version {
        &self.version
    }

    pub fn install_kind(&self) -> Option<&Install> {
        self.install.as_ref()
    }

    /// The Microsoft Store brings new versions, and nothing here has to do with them.
    pub fn is_from_store(&self) -> bool {
        self.install == Some(Install::Store)
    }

    /// Why this copy cannot look for new versions, if it cannot.
    pub fn why_not(&self) -> Option<SharedString> {
        if let Some(install) = self.install.as_ref().filter(|install| !install.may_ask()) {
            return install.by_hand().map(Into::into);
        }
        self.client.is_none().then(|| Error::NoKey.to_string().into())
    }

    /// The few words in the title bar while there is something new.
    pub fn chip(&self) -> Option<SharedString> {
        // It may know of one from a NexMap that was installed another way.
        if self.is_from_store() {
            return None;
        }
        match &self.state {
            State::Fetching(have) => Some(format!("Downloading {}%", self.percent(*have)).into()),
            State::Ready(_) => Some("Ready to install".into()),
            State::Installing => Some("Installing".into()),
            _ => {
                let known = self.known.as_ref().filter(|known| **known > self.version)?;
                if self.bad.as_ref() == Some(known) {
                    return None;
                };
                Some(format!("Version {known} is out").into())
            }
        }
    }

    /// How much of the download there is, from 0 to 100.
    pub fn percent(&self, have: u64) -> u64 {
        let size = self.newer.as_ref().and_then(|n| n.file.as_ref().ok()).map_or(0, |file| file.size);
        (have * 100).checked_div(size).unwrap_or(0).min(100)
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notices.first()
    }

    /// The version that ran here before this one, if it left word.
    pub fn before(&self) -> Option<&Version> {
        self.before.as_ref()
    }

    /// The notice has been answered or closed.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if !self.notices.is_empty() {
            self.notices.remove(0);
            cx.notify();
        }
    }

    /// Where an update under way is noted.
    pub fn folder(&self) -> Option<PathBuf> {
        self.downloads.clone().filter(|_| !self.is_from_store())
    }

    fn works(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.drawn, true)
            && let Some(folder) = self.folder()
        {
            starts::drawn(&folder, &self.version);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLED).await;
                let _ = this.update(cx, Self::settle);
            })
            .detach();
        }
    }

    fn begin(&mut self, kept: &Value, note: Option<String>, returning: bool, cx: &mut Context<Self>) {
        let version = |key: &str| kept[key].as_str().and_then(|text| Version::parse(text).ok());
        self.begun = true;
        // Somebody may have looked by hand already.
        self.looked = self.looked.or(kept["looked"].as_i64());
        self.known = self.known.take().or(version("known"));
        self.bad = version("bad");
        if let Some(note) = note {
            self.notices.push(Notice::Crash(note));
        }
        if let Some(back) = self.folder().and_then(|folder| starts::went_back(&folder)) {
            self.notices.push(Notice::WentBack(back.to_string().into()));
            self.bad = Some(back);
        }
        // Versions before this one could be updated kept no word of having run.
        self.before = version("ran").filter(|ran| *ran < self.version);
        self.ran = version("ran");
        if returning && version("ran").is_none_or(|ran| ran < self.version) {
            self.notices.push(Notice::News);
        }
        if self.why_not().is_none() && settings::with(cx, |s| s.updates) == Choice::Unasked {
            self.notices.push(Notice::Ask);
        }
        self.keep(cx);
        self.look_if_due(cx);
        cx.notify();
    }

    /// Whether a newer version has run since this one was opened, which is then the old one. Each is
    /// told of once.
    pub(crate) fn outrun(&self, cx: &mut Context<Self>) -> Task<Option<Version>> {
        let Some(store) = Store::global(cx).filter(|_| self.begun) else { return Task::ready(None) };
        let kept = store.read(cx).read(cx, |library| library.setting(KEPT));
        cx.spawn(async move |this, cx| {
            let kept = kept.await.ok().flatten()?;
            let ran = Version::parse(kept["ran"].as_str()?).ok()?;
            this.update(cx, |this, _| {
                let is_new = ran > this.version && this.ran.as_ref().is_none_or(|known| ran > *known);
                is_new.then(|| this.ran.insert(ran).clone())
            })
            .ok()?
        })
    }

    fn keep(&self, cx: &mut Context<Self>) {
        let Some(store) = Store::global(cx).filter(|_| self.begun) else { return };
        let known = self.known.as_ref().map(Version::to_string);
        let bad = self.bad.as_ref().map(Version::to_string);
        let (version, looked) = (self.version.clone(), self.looked);
        store
            .read(cx)
            .read(cx, move |library| {
                // A newer one may be open beside this one.
                let kept = library.setting(KEPT)?.unwrap_or_default();
                let ran = kept["ran"].as_str().and_then(|text| Version::parse(text).ok());
                let ran = ran.map_or(version.clone(), |ran| ran.max(version)).to_string();
                let value = json!({ "ran": ran, "looked": looked, "known": known, "bad": bad });
                library.set_setting(KEPT, &value)
            })
            .detach();
    }

    /// This version works, so the one before it can go.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder() else { return };
        // The downloads are in use.
        if !matches!(self.state, State::Idle | State::Looking | State::Newest | State::Found) {
            return;
        }
        let (install, version) = (self.install.clone(), self.version.clone());
        let failed = cx
            .background_spawn(async move { install.unwrap_or_else(Install::here).settle(&folder, &version) });
        cx.spawn(async move |this, cx| {
            if let Some(version) = failed.await {
                let _ = this.update(cx, |this: &mut Self, cx| {
                    // It was asked for a moment ago, so it goes ahead of what can wait.
                    let can_wait = |notice: &Notice| matches!(notice, Notice::News | Notice::Ask);
                    let at = this.notices.iter().position(can_wait).unwrap_or(this.notices.len());
                    this.notices.insert(at, Notice::NotInstalled(version.to_string().into()));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Answers whether to look for new versions once a day.
    pub fn answer(&mut self, yes: bool, cx: &mut Context<Self>) {
        self.notices.retain(|notice| *notice != Notice::Ask);
        cx.notify();
        // Heard by the observer above, which looks if it may.
        cx.defer(move |cx| {
            settings::change(cx, |s| s.updates = if yes { Choice::Automatic } else { Choice::Manual });
        });
    }

    fn look_if_due(&mut self, cx: &mut Context<Self>) {
        // The settings are there before the record that says when the last look was.
        if !self.begun {
            return;
        }
        let agreed = settings::with(cx, |s| s.updates) == Choice::Automatic;
        let resting = matches!(self.state, State::Idle | State::Newest | State::Failed { .. });
        if agreed && resting && self.newer.is_none() && is_due(self.looked, Clock::read().now) {
            self.look_with(true, cx);
        }
    }

    /// Asks GitHub, because the person asked for it.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        // Looking by hand is an answer too, but not to being asked every day.
        self.look_with(false, cx);
    }

    /// The person wants to see how things stand: looks, unless something is under way.
    pub fn look_unless_busy(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, State::Idle | State::Newest | State::Failed { .. }) {
            self.look(cx);
        }
    }

    fn look_with(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if self.why_not().is_some() {
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let turn = self.next_turn();
        self.looked = Some(Clock::read().now);
        self.newer = None;
        self.state = if quiet { State::Idle } else { State::Looking };
        self.keep(cx);
        cx.notify();
        let install = self.install.clone();
        let looked = cx.background_spawn(async move {
            Ok::<_, Error>(match client.look()? {
                Found::Newest => None,
                Found::Newer(manifest) => {
                    let file = install.unwrap_or_else(Install::here).pick(&manifest).cloned();
                    let news = manifest.notes_since(client.version());
                    let news = news.map(|n| News::read(n.version.to_string(), &n.text)).collect();
                    let file = file.map_err(|error| error.to_string().into());
                    Some(Newer { manifest: Arc::new(*manifest), news, file })
                }
            })
        });
        cx.spawn(async move |this, cx| {
            let looked = looked.await;
            let _ = this.update(cx, |this: &mut Self, cx| {
                if this.turn != turn {
                    return;
                }
                match looked {
                    Ok(newer) => {
                        this.known = newer.as_ref().map(|n| n.manifest.version.clone());
                        this.state = if newer.is_some() { State::Found } else { State::Newest };
                        this.newer = newer;
                        this.keep(cx);
                    }
                    // Nobody asked just now, so nobody is told. Tomorrow is soon enough.
                    Err(_) if quiet && matches!(this.state, State::Idle) => {}
                    Err(error) => this.fail(error.to_string(), error.wants_page(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Downloads the new version. It is only installed when the person says so.
    pub fn fetch(&mut self, cx: &mut Context<Self>) {
        let Some(Newer { manifest, file: Ok(asset), .. }) = self.newer.clone() else { return };
        let (Some(client), Some(folder)) = (self.client.clone(), self.folder()) else { return };
        if matches!(self.state, State::Fetching(_) | State::Ready(_) | State::Installing) {
            return;
        }
        let turn = self.next_turn();
        self.state = State::Fetching(0);
        cx.notify();
        let (stop, have) = (self.stop.clone(), Arc::new(AtomicU64::new(0)));
        let seen = have.clone();
        let fetched = cx.background_spawn(async move {
            client.download(&manifest, &asset, &folder, &|n| have.store(n, Ordering::Relaxed), &stop)
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(STEP).await;
                let goes_on = this.update(cx, |this: &mut Self, cx| {
                    let goes_on = this.turn == turn && matches!(this.state, State::Fetching(_));
                    if goes_on {
                        this.state = State::Fetching(seen.load(Ordering::Relaxed));
                        cx.notify();
                    }
                    goes_on
                });
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let fetched = fetched.await;
            let _ = this.update(cx, |this: &mut Self, cx| {
                if this.turn != turn {
                    return;
                }
                match fetched {
                    Ok(path) => this.state = State::Ready(path),
                    Err(error) => this.fail(error.to_string(), error.wants_page(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Stops the download. What there is of it is kept for next time.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, State::Fetching(_)) {
            self.next_turn();
            self.state = State::Found;
            cx.notify();
        }
    }

    /// Installs what was downloaded, and says whether the app should now close to open
    /// the new version. Everything drawn has to be kept before this.
    pub fn install(&mut self, cx: &mut Context<Self>) -> Task<bool> {
        let State::Ready(path) = &self.state else { return Task::ready(false) };
        let Some(Newer { manifest, file: Ok(asset), .. }) = self.newer.clone() else {
            return Task::ready(false);
        };
        let (path, install, from) = (path.clone(), self.install.clone(), self.version.clone());
        self.state = State::Installing;
        cx.notify();
        let done = cx.background_spawn(async move {
            install.unwrap_or_else(Install::here).install(&path, &asset, &manifest.version, &from)
        });
        cx.spawn(async move |this, cx| {
            let done = done.await;
            this.update(cx, |this: &mut Self, cx| {
                cx.notify();
                match done {
                    Ok(Outcome::Restart(restart)) => {
                        this.restart = Some(restart);
                        true
                    }
                    Ok(Outcome::ByHand { words, command, show }) => {
                        let command = command.map(Into::into);
                        this.state = State::ByHand { words: words.into(), command, show };
                        false
                    }
                    Err(error) => {
                        this.fail(error.to_string(), error.wants_page(), cx);
                        false
                    }
                }
            })
            .unwrap_or(false)
        })
    }

    fn fail(&mut self, words: String, page: bool, cx: &mut Context<Self>) {
        self.state = State::Failed { words: words.into(), page };
        cx.notify();
    }

    fn next_turn(&mut self) -> u64 {
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::default();
        self.turn += 1;
        self.turn
    }

    /// Puts it in a certain state, for pictures.
    #[cfg(feature = "frames")]
    fn pretend(&mut self, state: State, newer: Option<Newer>, notices: Vec<Notice>) {
        self.known = newer.as_ref().map(|n| n.manifest.version.clone());
        (self.state, self.newer, self.notices) = (state, newer, notices);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_a_day_is_once_a_day() {
        let now = 1_000 * DAY;
        assert!(is_due(None, now) && is_due(Some(now - DAY), now));
        assert!(!is_due(Some(now), now) && !is_due(Some(now - DAY + 1), now));
        assert!(is_due(Some(now + DAY), now), "the clock was put back");
    }
}
