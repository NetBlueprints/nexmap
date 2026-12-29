//! "What helps most?": a short list of the single changes that keep most going, under Health
//! and among the suggestions for the racks. Each line shows itself on the drawing before it is
//! made.
//!
//! What it says is worked out by `nexmap_advice`, on another thread, from a copy. The list is
//! about one state of the design: once that changes, the work stops and begins again, and the
//! lines of before cannot be chosen any more.

use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_advice::{Advice, Change, Cost, Line, Scope, look};
use nexmap_art::Icon;
use nexmap_model::{Device, Document, Id};

use crate::{
    audio::{self, Sound},
    editor::{Event, Session},
    motion::{Beat, Motion, Run},
    settings,
    tour::mark,
    ui::{Tone, badge, eyebrow, figures},
    watch::{self, Watcher, Wish},
};

/// How long the pointer rests on a line before the drawing moves to it.
const DWELL: Duration = Duration::from_millis(350);

/// A change as the drawing shows it before it is made.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposed {
    /// A device or a strip that would be new, where it would stand.
    pub device: Option<Device>,
    /// The pairs that would be joined.
    pub links: Vec<(Id, Id)>,
    /// What it is about: the ends of a link, or the gear that gets a cord.
    pub about: Vec<Id>,
    /// What would be kept going.
    pub saved: HashSet<Id>,
    pub rack: Option<Id>,
}

impl Proposed {
    /// Makes the change on a copy, and looks at what is new.
    fn of(document: &Document, line: &Line) -> Self {
        let mut after = document.clone();
        let added = line.change.apply(&mut after, Default::default());
        let new = |id: &Id| !document.links.contains(id.as_str());
        let device = added.iter().find_map(|id| after.devices.get(id.as_str())).cloned();
        let links = match line.change {
            Change::Link { .. } | Change::Twin(_) => {
                let links = after.links.iter().filter(|l| new(&l.id));
                links.map(|l| (l.source_id.clone(), l.target_id.clone())).collect()
            }
            _ => Vec::new(),
        };
        Self {
            device,
            links,
            about: line.change.devices(),
            saved: line.saved.iter().cloned().collect(),
            rack: line.change.rack().cloned(),
        }
    }
}

/// The changes that are shown, and how clearly: one comes while the last one goes.
#[derive(Default)]
pub struct Showing(Vec<Fade>);

struct Fade {
    what: Arc<Proposed>,
    from: f32,
    to: f32,
    run: Run,
}

/// What to draw of it now, each with how clear it is.
pub type Shades = Vec<(Arc<Proposed>, f32)>;

impl Fade {
    fn at(&self, now: Instant, motion: Motion) -> f32 {
        self.from + (self.to - self.from) * self.run.way(now, motion)
    }
}

impl Showing {
    /// The one that is shown, or on its way there.
    pub fn now(&self) -> Option<&Arc<Proposed>> {
        self.0.iter().find(|fade| fade.to > 0.).map(|fade| &fade.what)
    }

    /// Shows another one, or none. What was shown fades from where it is.
    pub fn turn(&mut self, to: Option<Arc<Proposed>>, now: Instant, motion: Motion) {
        if self.now().map(Arc::as_ptr) == to.as_ref().map(Arc::as_ptr) {
            return;
        }
        self.0.retain(|fade| fade.to > 0. || !fade.run.is_over(now, motion));
        for fade in self.0.iter_mut().filter(|fade| fade.to > 0.) {
            let from = fade.at(now, motion);
            (fade.from, fade.to, fade.run) = (from, 0., Run::new(Beat::Close, now));
        }
        self.0.extend(to.map(|what| Fade { what, from: 0., to: 1., run: Run::new(Beat::Link, now) }));
    }

    /// What to draw now, and whether anything is still on its way.
    pub fn frame(&self, now: Instant, motion: Motion) -> (Shades, bool) {
        let shown = |fade: &&Fade| fade.to > 0. || !fade.run.is_over(now, motion);
        let shades = self.0.iter().filter(shown).map(|fade| (fade.what.clone(), fade.at(now, motion)));
        (shades.collect(), self.0.iter().any(|fade| !fade.run.is_over(now, motion)))
    }
}

/// How clearly a device is in the green, of those that are shown.
pub fn kept(shades: &Shades, id: &Id) -> f32 {
    shades.iter().filter(|(shown, _)| shown.saved.contains(id)).map(|(_, clear)| *clear).fold(0., f32::max)
}

/// What is known so far, for the design as it was when it was asked.
#[derive(Clone, Default)]
struct Answer {
    advice: Arc<Advice>,
    shown: Arc<Vec<Arc<Proposed>>>,
}

impl Answer {
    /// Every line is tried once more for how it looks, so this is work for another thread too.
    fn of(document: &Document, advice: Advice) -> Self {
        let shown = advice.lines.iter().map(|line| Arc::new(Proposed::of(document, line))).collect();
        Self { advice: Arc::new(advice), shown: Arc::new(shown) }
    }
}

/// What whoever has the list on screen has to do for it.
pub enum HelpsEvent {
    /// Show this on the drawing, or nothing. `bring` when the person chose it, so that it has
    /// to be in view, and not when the pointer only passes over it.
    Show { shown: Option<Arc<Proposed>>, bring: bool },
    /// The list was closed.
    Closed,
}

pub struct Helps {
    session: Entity<Session>,
    /// The tasks of the project, to make one of a line.
    tasks: Option<Entity<Watcher>>,
    scope: Scope,
    open: bool,
    answer: Option<Answer>,
    /// Not all of the answer is in, or it is about a design that has changed since.
    looking: bool,
    /// The lines are about the design as it is, so they can be made.
    fresh: bool,
    chosen: usize,
    /// The person has chosen it. Until then it is the first.
    picked: bool,
    pointed: Option<usize>,
    /// How many lines have been done, for the tour.
    made: usize,
    dwelling: Option<Task<()>>,
    /// Ends the work that is going on.
    stop: Arc<AtomicBool>,
    work: Task<()>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    told: Option<Subscription>,
    _edits: Subscription,
}

impl EventEmitter<HelpsEvent> for Helps {}

impl Focusable for Helps {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for Helps {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Helps {
    pub fn new(session: Entity<Session>, scope: Scope, cx: &mut Context<Self>) -> Self {
        let edits = cx.subscribe(&session, |this, _, event, cx| {
            if this.open && matches!(event, Event::Edited) {
                this.look(cx);
            }
        });
        Self {
            session,
            tasks: None,
            scope,
            open: false,
            answer: None,
            looking: false,
            fresh: false,
            chosen: 0,
            picked: false,
            pointed: None,
            made: 0,
            dwelling: None,
            stop: Arc::default(),
            work: Task::ready(()),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            told: None,
            _edits: edits,
        }
    }

    /// Offers to make a task of each line.
    pub fn follow_tasks(&mut self, tasks: Entity<Watcher>, cx: &mut Context<Self>) {
        self.told = Some(cx.observe(&tasks, |_, _, cx| cx.notify()));
        self.tasks = Some(tasks);
        cx.notify();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn made(&self) -> usize {
        self.made
    }

    /// How many lines there are, once all of them are known.
    pub fn lines(&self) -> Option<usize> {
        self.answer.as_ref().filter(|_| self.fresh && !self.looking).map(|a| a.advice.lines.len())
    }

    /// Opens the list and begins to look.
    pub fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if self.open {
            return;
        }
        (self.open, self.answer, self.pointed) = (true, None, None);
        (self.chosen, self.picked) = (0, false);
        audio::play(Sound::Open, cx);
        self.look(cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.open) {
            return;
        }
        self.stop.store(true, Ordering::Relaxed);
        (self.work, self.answer, self.looking, self.fresh) = (Task::ready(()), None, false, false);
        cx.emit(HelpsEvent::Show { shown: None, bring: false });
        cx.emit(HelpsEvent::Closed);
        cx.notify();
    }

    /// Works it out for the design as it is now, and lets go of what was going on.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::default();
        (self.looking, self.fresh, self.pointed) = (true, false, None);
        cx.emit(HelpsEvent::Show { shown: None, bring: false });
        let (document, scope, stop) =
            (self.session.read(cx).document().clone(), self.scope, self.stop.clone());
        let (tell, mut told) = mpsc::unbounded::<(Answer, bool)>();
        let work = cx.background_spawn(async move {
            let stopped = || stop.load(Ordering::Relaxed);
            let mut early = |advice| drop(tell.unbounded_send((Answer::of(&document, advice), false)));
            if let Some(advice) = look(&document, scope, &stopped, &mut early) {
                let _ = tell.unbounded_send((Answer::of(&document, advice), true));
            }
        });
        self.work = cx.spawn(async move |this, cx| {
            // Held on to, so that it goes when this does.
            let _work = work;
            while let Some((answer, whole)) = told.next().await {
                let heard = this.update(cx, |this, cx| this.hear(answer, whole, cx));
                if heard.is_err() {
                    return;
                }
            }
        });
        cx.notify();
    }

    fn hear(&mut self, answer: Answer, whole: bool, cx: &mut Context<Self>) {
        // What was chosen stays chosen when better lines come in before it.
        let chosen = self.answer.as_ref().filter(|_| self.fresh && self.picked).and_then(|a| {
            let line = a.advice.lines.get(self.chosen)?;
            answer.advice.lines.iter().position(|l| l.change == line.change)
        });
        self.answer = Some(answer);
        (self.looking, self.fresh) = (!whole, true);
        self.chosen = chosen.unwrap_or(0);
        self.show(whole, cx);
        cx.notify();
    }

    /// Has the drawing show the line that is pointed at, or else the one that is chosen.
    fn show(&mut self, bring: bool, cx: &mut Context<Self>) {
        let at = self.pointed.unwrap_or(self.chosen);
        let shown = self.answer.as_ref().filter(|_| self.fresh).and_then(|a| a.shown.get(at).cloned());
        cx.emit(HelpsEvent::Show { shown, bring });
    }

    /// Moves the drawing to what is pointed at once the pointer stays there. While it only
    /// passes over the list, nothing jumps about.
    fn dwell(&mut self, on: Option<usize>, cx: &mut Context<Self>) {
        self.dwelling = on.map(|at| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DWELL).await;
                let _ = this.update(cx, |this, cx| {
                    if this.pointed == Some(at) {
                        this.show(true, cx);
                    }
                });
            })
        });
    }

    pub(crate) fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        let last = self.answer.as_ref().map_or(0, |a| a.advice.lines.len().saturating_sub(1));
        (self.chosen, self.picked, self.pointed) = (at.min(last), true, None);
        self.scroll.scroll_to_item(self.chosen);
        self.show(true, cx);
        cx.notify();
    }

    /// Makes a change, as one step. The list is worked out anew by itself.
    pub fn add(&mut self, at: usize, cx: &mut Context<Self>) -> bool {
        let line = self.answer.as_ref().filter(|_| self.fresh).and_then(|a| a.advice.lines.get(at).cloned());
        let Some(line) = line else { return false };
        let unit = settings::length_unit(cx);
        let made = self.session.update(cx, |session, cx| {
            session.edit(line.change.label(), cx, |document| drop(line.change.apply(document, unit)))
        });
        if made {
            (self.chosen, self.picked) = (0, false);
            self.made += 1;
            self.session.update(cx, |session, cx| session.notice(done(&line.title), cx));
        }
        made
    }

    /// Makes a task of a line, for a picture.
    #[cfg(feature = "frames")]
    pub(crate) fn make_task(&mut self, at: usize, cx: &mut Context<Self>) {
        let line = self.answer.as_ref().and_then(|a| a.advice.lines.get(at));
        if let Some((line, tasks)) = line.zip(self.tasks.as_ref()) {
            let wish = Wish::of_help(line);
            tasks.update(cx, |tasks, cx| tasks.make(wish, cx));
        }
    }

    fn line(&self, at: usize, line: &Line, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.accent);
        let narrow = self.scope == Scope::Racks;
        let on = self.fresh && at == self.pointed.unwrap_or(self.chosen);
        let tone = if line.cost <= Cost::OnlyCable { Tone::Good } else { Tone::Neutral };
        let cost = badge(tone, line.cost.label(), cx);
        let add = Button::new(("help-add", at))
            .xsmall()
            .flex_none()
            .map(|b| if on && at == self.chosen { b.primary() } else { b.outline() })
            .debug_selector(move || format!("help-add-{at}"))
            .disabled(!self.fresh)
            .label("Add it")
            .tooltip("Makes this change in the design. One undo takes it back.")
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                // The button may be gone in a moment, and the keyboard stays with the list.
                this.focus.focus(window, cx);
                this.add(at, cx);
            }));
        // Lines about a design that has changed since are not to be made into anything.
        let task = self.tasks.as_ref().filter(|_| self.fresh).and_then(|tasks| {
            let wish = Wish::of_help(line);
            let made = tasks.read(cx).index().same_as(&wish.subject);
            let id = ElementId::Name(format!("help-task-{at}").into());
            watch::button(Some(tasks), id, &line.title, made, move |_| wish.clone(), cx)
        });
        let words = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(line.title.clone()))
            .child(div().text_sm().text_color(muted).child(line.says.clone()))
            .children(line.note.clone().map(|note| div().text_xs().text_color(muted).child(note)));
        div()
            .id(("help", at))
            .debug_selector(move || format!("help-{at}"))
            .relative()
            .child(mark(format!("help-{at}")))
            .role(Role::ListItem)
            .aria_label(format!("{}. {} {}. {}", at + 1, line.title, line.cost.label(), line.says))
            .aria_selected(on)
            .flex()
            .gap_3()
            .px_3()
            .py_2()
            .rounded(px(3.))
            .cursor_pointer()
            .when(on, |el| el.bg(hover))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let pointed = over.then_some(at);
                if *over || this.pointed == Some(at) {
                    this.pointed = pointed;
                    this.show(false, cx);
                    this.dwell(pointed, cx);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus.focus(window, cx);
                this.choose(at, cx);
            }))
            .child(figures((at + 1).to_string()).pt(px(2.)).w(px(12.)).flex_none().text_color(muted))
            .map(|el| match narrow {
                true => el.child(
                    words.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .pt_1()
                            .child(cost)
                            .child(add)
                            .children(task),
                    ),
                ),
                false => el
                    .child(words)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_start()
                            .justify_end()
                            .w(px(118.))
                            .pt(px(1.))
                            .child(cost),
                    )
                    .children(task)
                    .child(add),
            })
    }
}

/// "Done: a second link from ACC-2 to CORE-2."
pub fn done(title: &str) -> String {
    format!("Done: {}.", crate::ui::mid_sentence(title))
}

impl Render for Helps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, ring) = (theme.muted_foreground, theme.ring);
        let narrow = self.scope == Scope::Racks;
        let answer = self.answer.clone().unwrap_or_default();
        let lines = &answer.advice.lines;
        let status = match (self.looking, lines.is_empty()) {
            (true, true) => Some("Trying out what would help."),
            (true, false) => Some("Still looking."),
            (false, _) => None,
        };
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(38.))
            .px_4()
            .child(eyebrow("What helps most", cx))
            .children(status.map(|text| {
                div()
                    .id("helps-status")
                    .role(Role::Status)
                    .aria_label(text)
                    .text_xs()
                    .text_color(muted)
                    .child(text)
            }))
            .child(div().flex_1())
            .child(
                Button::new("helps-close")
                    .ghost()
                    .xsmall()
                    .icon(crate::assets::icon(if narrow { Icon::Close } else { Icon::ArrowLeft }))
                    .when(!narrow, |b| b.label("Back"))
                    .accessibility_label("Close the list")
                    .debug_selector(|| "helps-close".into())
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            );
        let rows: Vec<Stateful<Div>> =
            lines.iter().enumerate().map(|(at, line)| self.line(at, line, cx)).collect();
        let notes = answer.advice.notes.iter().enumerate().map(|(i, note)| {
            let main = lines.is_empty() && i == 0;
            div()
                .px_3()
                .max_w(px(760.))
                .map(|el| if main { el.text_sm() } else { el.text_xs().text_color(muted) })
                .child(note.clone())
        });
        let list = div()
            .id("helps-list")
            .debug_selector(|| "helps-list".into())
            .track_focus(&self.focus)
            .tab_index(0)
            .role(Role::List)
            .aria_label("What helps most, best first")
            .aria_description("Arrow keys go from line to line. Enter adds the one that is chosen.")
            .flex()
            .flex_col()
            .gap_1()
            .px_1()
            .pb_3()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|el| el.border_color(ring))
            // In the racks Escape has a meaning of its own, which comes first otherwise.
            .on_action(cx.listener(|this, _: &crate::rack::Cancel, _, cx| this.close(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "down" => this.choose(this.chosen + 1, cx),
                    "up" => this.choose(this.chosen.saturating_sub(1), cx),
                    "enter" => {
                        this.add(this.chosen, cx);
                    }
                    "escape" => this.close(cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .map(|el| match narrow {
                // The panel it is in scrolls by itself.
                true => el,
                false => el.size_full().overflow_y_scroll().track_scroll(&self.scroll),
            })
            .when(self.answer.is_some() && !self.fresh, |el| el.opacity(0.55))
            .children(rows)
            .when(!answer.advice.notes.is_empty(), |el| {
                el.child(div().flex().flex_col().gap_1p5().pt_1().children(notes))
            });
        let body = div().flex().flex_col().flex_1().min_w_0().child(head);
        match narrow {
            true => body.child(list),
            false => body
                .h_full()
                .child(div().relative().flex_1().min_h_0().child(list).vertical_scrollbar(&self.scroll)),
        }
    }
}

/// A small office to try it on: a switch that hangs on one of two, a server with both its cords
/// on one feed, and one firewall for all of it.
pub fn sample() -> Document {
    use nexmap_model::{DeviceType as T, Link, PowerFeed, Rack};
    use nexmap_rack::{
        catalogue::gear,
        parts::set_feeds,
        placement::{Slot, mount_new, place},
    };
    let mut document = Document::new("Office");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let mut rack = Rack::new("Rack 1", 12);
    rack.order = Some(0.);
    let rack_id = rack.id.clone();
    document.racks.insert(rack);
    let at = |column: f64, row: f64| (96. + column * 160., 96. + row * 160.);
    // In the rack first, from what the library has, and then on the drawing.
    for (key, name, ru, column, row, both) in [
        ("firewall-2u", "FW-1", 10, 2., 1., true),
        ("sw-core", "CORE-1", 7, 1.25, 2., true),
        ("sw-core", "CORE-2", 5, 2.75, 2., true),
        ("server-2u", "File store", 2, 3.75, 3., false),
    ] {
        let Some(gear) = gear(key) else { continue };
        let slot = Slot { ru, ..gear.slot(ru, gear.span) };
        let Ok(id) = mount_new(&mut document, gear, rack_id.as_str(), &slot) else { continue };
        let _ = place(&mut document, id.as_str(), rack_id.as_str(), &slot);
        document.devices.update(id.as_str(), |d| {
            d.name = name.into();
            (d.x, d.y) = at(column, row);
            set_feeds(d, if both { &PowerFeed::Both } else { &PowerFeed::A });
        });
    }
    for feed in nexmap_rack::Feed::BOTH {
        nexmap_rack::suggestions::add_strip(&mut document, &rack_id, feed);
    }
    for (kind, name, column, row) in [
        (T::Isp, "Internet", 2., 0.),
        (T::Switch, "ACC-1", 0.5, 3.),
        (T::Switch, "ACC-2", 2.25, 3.),
        (T::EndUser, "PC-1", 0., 4.),
        (T::IpPhone, "Phone-1", 1., 4.),
        (T::EndUser, "PC-2", 1.75, 4.),
        (T::Printer, "Printer", 2.5, 4.),
        (T::AccessPoint, "Wi-Fi", 3.25, 4.),
    ] {
        let (x, y) = at(column, row);
        document.devices.insert(Device { name: name.into(), ..Device::new(kind, x, y, layer.clone()) });
    }
    let named = |document: &Document, name: &str| {
        document.devices.iter().find(|d| d.name == name).map(|d| d.id.clone())
    };
    for (a, b) in [
        ("Internet", "FW-1"),
        ("FW-1", "CORE-1"),
        ("FW-1", "CORE-2"),
        ("CORE-1", "CORE-2"),
        ("CORE-1", "ACC-1"),
        ("CORE-2", "ACC-1"),
        ("CORE-1", "ACC-2"),
        ("CORE-1", "File store"),
        ("CORE-2", "File store"),
        ("ACC-1", "PC-1"),
        ("ACC-1", "Phone-1"),
        ("ACC-2", "PC-2"),
        ("ACC-2", "Printer"),
        ("ACC-2", "Wi-Fi"),
    ] {
        if let (Some(a), Some(b)) = (named(&document, a), named(&document, b)) {
            document.links.insert(Link::new(a, b, layer.clone()));
        }
    }
    document
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    use nexmap_advice::{Scope, look};

    use super::{Proposed, Showing, done, sample};
    use crate::motion::{Level, Motion};

    #[test]
    fn what_is_done_keeps_its_capitals() {
        assert_eq!(done("Add PDU on feed A"), "Done: add PDU on feed A.");
        assert_eq!(done("A second link from ACC-2 to CORE-2"), "Done: a second link from ACC-2 to CORE-2.");
        assert_eq!(done("PDU for feed B"), "Done: PDU for feed B.");
    }

    #[test]
    fn one_change_goes_as_the_next_comes_and_with_off_nothing_is_on_its_way() {
        let design = sample();
        let lines = look(&design, Scope::Everything, &|| false, &mut |_| {}).unwrap_or_default().lines;
        let shown: Vec<Arc<Proposed>> = lines.iter().map(|l| Arc::new(Proposed::of(&design, l))).collect();
        let (start, full) = (Instant::now(), Motion::at(Level::Full));
        let later = |ms: u64| start + Duration::from_millis(ms);
        let clear = |showing: &Showing, ms: u64, motion: Motion| {
            let (shades, moving) = showing.frame(later(ms), motion);
            (shades.iter().map(|(_, clear)| *clear).collect::<Vec<_>>(), moving)
        };
        let mut showing = Showing::default();
        showing.turn(Some(shown[0].clone()), start, full);
        assert_eq!(clear(&showing, 0, full), (vec![0.], true));
        assert_eq!(clear(&showing, 400, full), (vec![1.], false));
        showing.turn(Some(shown[1].clone()), later(400), full);
        let (both, moving) = clear(&showing, 440, full);
        assert!(moving && both.len() == 2 && both.iter().all(|c| *c > 0. && *c < 1.), "{both:?}");
        assert_eq!(clear(&showing, 900, full), (vec![1.], false));
        showing.turn(None, later(900), full);
        assert_eq!(clear(&showing, 1300, full), (vec![], false));
        let off = Motion::at(Level::Off);
        showing.turn(Some(shown[0].clone()), later(1300), off);
        assert_eq!(clear(&showing, 1300, off), (vec![1.], false));
        showing.turn(Some(shown[1].clone()), later(1300), off);
        assert_eq!(clear(&showing, 1300, off), (vec![1.], false));
    }

    #[test]
    fn the_sample_has_something_of_each_kind_to_say() {
        let advice = look(&sample(), Scope::Everything, &|| false, &mut |_| {}).unwrap_or_default();
        let titles: Vec<&str> = advice.lines.iter().map(|l| l.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "A second firewall beside FW-1",
                "A second link from ACC-2 to CORE-2",
                "Plug the second supply of File store into feed B",
            ]
        );
    }
}
