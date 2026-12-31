//! What the shell does for a tour: begins and ends it, keeps the design behind a sample, and
//! knows how to do every step.

use std::{
    collections::HashSet,
    hash::{Hash as _, Hasher as _},
    time::Duration,
};

use gpui_kit::{
    component::{
        Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        notification::{Notification, NotificationType},
    },
    *,
};
use nexmap_model::{DeviceType, Id, PortRef};
use nexmap_rack::{
    Feed, Side as Face,
    placement::{Slot, mount_new},
};

use super::{DIAGRAM, FLOORS, Facts, MOTION, NEWS, RACKS, SERVICES, Tour, TourCard, TourEvent, unlike_ports};
use crate::{
    editor::Tab,
    ground::Floors,
    motion, notes,
    rack::{PartsEditor, RackDesigner},
    running::{HINT, TypeIn, TypedView, plan::Plan},
    settings::{self, Section, SettingsView},
    shell::{Design, Shell, Side, Stage},
};

/// Long enough to see the first design before anything is said about it.
const PAUSE: Duration = Duration::from_millis(900);

/// What has a use for the keyboard of its own.
const DEEPER: [&str; 4] = ["Input", "PopupMenu", "Overlay", "Dialog"];

/// The tour that is going on, or about to.
#[derive(Default)]
pub(crate) struct Touring {
    card: Option<Entity<TourCard>>,
    /// Time to begin, unless something is in front.
    due: bool,
    coming: Option<Task<()>>,
    _events: Vec<Subscription>,
}

impl Shell {
    /// The tour that is going on.
    pub fn tour(&self) -> Option<&Entity<TourCard>> {
        self.front.touring.card.as_ref()
    }

    /// The card to draw, once it knows how things are.
    pub(crate) fn render_tour(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TourCard>> {
        super::turn(cx);
        // What does not begin now does not begin later: that would be in the middle of something.
        if std::mem::take(&mut self.front.touring.due)
            && !self.is_in_use(window, cx)
            && let Some(tour) = self.tour_wanted(cx)
        {
            motion::next_in(window, cx, |this, window, cx| this.begin_tour(tour, window, cx));
        }
        let card = self.front.touring.card.clone()?;
        let facts = self.facts(cx);
        let aside = self.leaves_no_room(&card, facts, window, cx);
        card.update(cx, |card, cx| card.follow(facts, aside, cx));
        Some(card)
    }

    /// The person is in the middle of something: a window, a menu, a field being typed in.
    fn is_in_use(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let stack = window.context_stack();
        let typing = stack.iter().any(|c| DEEPER.iter().any(|name| c.contains(name)));
        let in_racks = match &self.stage {
            Stage::Design(design) if design.showing == Side::Racks => {
                design.racks.as_ref().is_some_and(|racks| racks.read(cx).has_a_window())
            }
            _ => false,
        };
        typing || in_racks || self.is_covered() || self.is_busy(window, cx)
    }

    /// Something else is in front, or the person is carrying something past.
    fn leaves_no_room(
        &self,
        card: &Entity<TourCard>,
        facts: Facts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Stage::Design(design) = &self.stage else { return true };
        // It is about one designer, and has nothing to say in another. It waits there.
        let step = card.read(cx).step();
        let elsewhere = step.is_some_and(|step| step.side(card.read(cx).tour()) != design.showing);
        let about_parts = step.is_some_and(|step| step.in_parts);
        let covered = if facts.parts_open { !about_parts } else { self.is_covered() };
        // What was put down on a floor has the next one in the hand at once. The card waits for no
        // more than what is being drawn or dragged.
        let carrying = match (design.showing, &design.floors) {
            (Side::Floors, Some(floors)) => cx.has_active_drag() || floors.read(cx).is_drawing(),
            _ => hands_full(design, cx),
        };
        elsewhere || covered || carrying || self.presentation().is_some() || self.is_busy(window, cx)
    }

    fn facts(&self, cx: &App) -> Facts {
        let Stage::Design(design) = &self.stage else { return Facts::default() };
        let session = design.session.read(cx);
        let document = session.document();
        let diagram = design.diagram.read(cx);
        let racks = design.racks.as_ref().map(|racks| racks.read(cx));
        let plan = design.running.as_ref().map(|r| r.read(cx).plan().read(cx));
        let floors = design.floors.as_ref().map(|floors| floors.read(cx));
        Facts {
            selected: session.selection().len(),
            devices: document.devices.len(),
            racked: document.devices.iter().filter(|d| d.rack_id.is_some()).count(),
            rack_full: racks.is_some_and(|r| r.is_full()),
            links: document.links.len(),
            cables: document.rack_cables.len(),
            // A card that goes in an empty bay takes the place of a blank, so blanks do not count.
            parts: document.devices.iter().flat_map(|d| &d.parts).filter(|p| !p.is_empty()).count(),
            failed: diagram.failures(cx),
            findings: diagram.analysis().read(cx).issues.len(),
            logo: document.has_logo(),
            tasks: design.tasks.as_ref().map_or(0, |tasks| tasks.read(cx).index().tasks.len()),
            checks_open: diagram.panel().read(cx).is_open(Tab::Checks),
            helps_open: diagram.panel().read(cx).helps.read(cx).is_open(),
            helped: diagram.panel().read(cx).helps.read(cx).made(),
            parts_open: self.front.over().is_some_and(|view| view.downcast::<PartsEditor>().is_ok()),
            settings_open: self.front.over().is_some_and(|view| view.downcast::<SettingsView>().is_ok()),
            from_behind: racks.is_some_and(|r| r.side() == Face::Rear),
            feed_failed: racks.is_some_and(|r| r.failed_feed().is_some()),
            key_open: racks.is_some_and(|r| r.key_is_open()),
            asking: racks.is_some_and(|r| r.is_asking()),
            plugs: plugs(document),
            in_use: racks.is_some_and(|r| r.asks_about_port()),
            other_vlan: racks.is_some_and(|r| r.asks_about_vlan()),
            in_stock: document.purchases.iter().filter(|p| p.have.is_some()).count(),
            picked: plan.map_or(0, |p| p.picked().len()),
            services: document.services.len(),
            asked: plan.is_some_and(|p| p.asked().is_some()),
            by_need: plan.is_some_and(|p| p.arranged() == nexmap_running::plan::Arranged::ByNeed),
            typing_open: self.front.over().is_some_and(|view| view.downcast::<TypedView>().is_ok()),
            typed: false,
            on_sheet: design.running.as_ref().is_some_and(|r| r.read(cx).sheet().is_some()),
            placed: document.spots.len(),
            drawn: document.room_outlines.len(),
            spot: floors.and_then(|f| f.tour_chosen()),
            found: floors.is_some_and(|f| f.tour_found(cx)),
            in_rooms: design.running.as_ref().is_some_and(|r| r.read(cx).rooms().is_some()),
        }
    }

    /// The tour for what is on screen, if this person has not had it. Only over something
    /// begun here: a file somebody opened is there for a reason.
    fn tour_wanted(&self, cx: &App) -> Option<&'static Tour> {
        let Stage::Design(design) = &self.stage else { return None };
        let tour = match design.showing {
            Side::Diagram => &DIAGRAM,
            Side::Racks => &RACKS,
            Side::Services => &SERVICES,
            Side::Floors => &FLOORS,
        };
        let document = design.session.read(cx).document();
        let empty = match design.showing {
            Side::Diagram => document.devices.is_empty(),
            Side::Racks => !document.devices.iter().any(|d| d.rack_id.is_some()),
            // Whoever has written down a few by hand is in the middle of it, and knows how.
            Side::Services => document.services.len() < 8,
            // It is about what stands there.
            Side::Floors => document.spots.is_empty(),
        };
        let unwanted = !design.begun_here
            || design.worked_in
            || design.behind.is_some()
            || empty
            || design.diagram.read(cx).lesson_step(cx).is_some()
            || self.front.touring.card.is_some();
        (!unwanted && !settings::with(cx, |s| s.tours.contains(tour.key))).then_some(tour)
    }

    /// Has the tour for what is on screen come in a moment, if there is one to come. Only as
    /// something opens: whoever has done anything by then is at work, and is left alone.
    pub(crate) fn expect_tour(&mut self, cx: &mut Context<Self>) {
        (self.front.touring.due, self.front.touring.coming) = (false, None);
        if self.tour_wanted(cx).is_none() {
            return;
        }
        let before = self.doing(cx);
        self.front.touring.coming = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| {
                this.front.touring.coming = None;
                this.front.touring.due = this.doing(cx) == before;
                cx.notify();
            });
        }));
    }

    /// What shows that somebody has begun: what is chosen, and whether the hands are full.
    fn doing(&self, cx: &App) -> Option<(usize, bool, bool)> {
        let Stage::Design(design) = &self.stage else { return None };
        Some((self.facts(cx).selected, hands_full(design, cx), design.worked_in))
    }

    /// Begins a tour of the design on screen.
    pub fn begin_tour(&mut self, tour: &'static Tour, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Design(design) = &self.stage else { return };
        let sample = design.behind.is_some();
        if design.showing != tour.side {
            self.turn_to(tour.side, window, cx);
        }
        if !settings::with(cx, |s| s.tours.contains(tour.key)) {
            settings::change(cx, |s| {
                s.tours.insert(tour.key.to_owned());
            });
        }
        if [SERVICES.key, MOTION.key].contains(&tour.key) {
            // Both say themselves that a sheet can be clicked.
            settings::change(cx, |s| {
                s.tours.insert(HINT.to_owned());
            });
        }
        if [FLOORS.key, NEWS.key].contains(&tour.key) {
            // They are the same.
            settings::change(cx, |s| {
                s.tours.extend([FLOORS.key, NEWS.key].map(str::to_owned));
            });
        }
        let card = cx.new(|cx| TourCard::new(tour, sample, cx));
        let heard = cx.subscribe_in(&card, window, |this, _, event: &TourEvent, window, cx| match event {
            TourEvent::Began => this.ready_step(window, cx),
            TourEvent::Act(act) => act(this, window, cx),
            TourEvent::Over => this.end_tour(window, cx),
        });
        let shell = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let taken = shell.update(cx, |shell, cx| shell.tour_key(&event.keystroke, window, cx));
            if taken.unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        self.front.touring = Touring { card: Some(card), _events: vec![heard, keys], ..Default::default() };
        self.ready_step(window, cx);
        cx.notify();
    }

    /// Opens what the step points at. A step with nothing to try has the keyboard itself, so
    /// that Enter goes on.
    fn ready_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.front.touring.card.clone() else { return };
        let Some(step) = card.read(cx).step() else { return };
        if let Some(ready) = step.ready {
            ready(self, window, cx);
        }
        let own = card.focus_handle(cx);
        if step.try_it.is_none() {
            own.focus(window, cx);
        } else if own.contains_focused(window, cx) {
            self.refocus(window, cx);
        }
        cx.notify();
    }

    /// Escape ends a tour and Alt+Enter goes on, wherever the keyboard is, unless something
    /// in front has a use for the key.
    fn tour_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(card) = self.front.touring.card.clone() else { return false };
        if card.read(cx).is_aside() {
            return false;
        }
        let mods = key.modifiers;
        match (key.key.as_str(), mods.alt, mods.control || mods.shift || mods.platform) {
            ("enter", true, false) => card.update(cx, |card, cx| card.go(1, cx)),
            ("escape", false, false) => {
                let stack = window.context_stack();
                let in_use = stack.iter().any(|c| DEEPER.iter().any(|name| c.contains(name)));
                if in_use || self.facts(cx).asking {
                    return false;
                }
                self.end_tour(window, cx);
            }
            _ => return false,
        }
        true
    }

    pub fn end_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.front.touring = Touring::default();
        if !self.leave_sample(window, cx) {
            self.refocus(window, cx);
        }
        cx.notify();
    }

    /// Takes a tour from the menu, in a small design made for it. What was on screen waits
    /// behind it, as it was.
    pub fn take_tour(&mut self, tour: Option<&'static Tour>, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover(window, cx);
        self.stop_presenting(window, cx);
        if self.is_busy(window, cx) {
            return;
        }
        let tour = tour.unwrap_or(match self.showing() {
            Some(Side::Racks) => &RACKS,
            Some(Side::Services) => &SERVICES,
            Some(Side::Floors) => &FLOORS,
            _ => &DIAGRAM,
        });
        // On a floor that is open there is something to show, whatever the settings say.
        let off = tour.side == Side::Floors && !settings::with(cx, |s| s.floors);
        if off && self.showing() != Some(Side::Floors) {
            return tell_floors_are_off(tour, window, cx);
        }
        self.show_sample((tour.sample)(), tour.side, window, cx);
        self.begin_tour(tour, window, cx);
    }

    fn choose(&mut self, id: Option<Id>, cx: &mut Context<Self>) {
        let Stage::Design(design) = &self.stage else { return };
        design.session.update(cx, |s, cx| s.select(id.into_iter().collect::<HashSet<_>>(), false, cx));
    }
}

struct FloorsAreOff;

/// Shows nothing that somebody has switched off, and says how it comes back.
fn tell_floors_are_off(tour: &'static Tour, window: &mut Window, cx: &mut Context<Shell>) {
    let words =
        format!("This tour is about {}, which is off in your settings, under Canvas.", crate::ground::name());
    let this = cx.entity().downgrade();
    let inside = move |_: &mut App| {
        let shell = this.clone();
        let turn_on = Button::new("floors-on")
            .debug_selector(|| "floors-on".into())
            .primary()
            .small()
            .label("Turn it on and show me")
            .on_click(move |_, window, cx| {
                window.remove_notification::<FloorsAreOff>(cx);
                settings::change(cx, |s| s.floors = true);
                let _ = shell.update(cx, |shell, cx| shell.take_tour(Some(tour), window, cx));
            });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .child(words.clone())
            .child(div().flex().child(turn_on))
            .into_any_element()
    };
    let note = Notification::new().with_type(NotificationType::Info).id::<FloorsAreOff>().autohide(false);
    notes::tell_more(note, inside, window, cx);
}

/// Changes when the end of a cable goes to another port.
fn plugs(document: &nexmap_model::Document) -> u64 {
    let mut out = std::hash::DefaultHasher::new();
    document.rack_cables.iter().for_each(|c| (&c.a_end, &c.b_end).hash(&mut out));
    out.finish()
}

/// Whether the person is carrying something, or drawing.
fn hands_full(design: &Design, cx: &App) -> bool {
    cx.has_active_drag()
        || match (design.showing, &design.racks) {
            (Side::Racks, Some(racks)) => racks.read(cx).has_hands_full(),
            (Side::Services, _) => {
                design.running.as_ref().is_some_and(|r| r.read(cx).plan().read(cx).has_hands_full())
            }
            (Side::Floors, _) => design.floors.as_ref().is_some_and(|f| f.read(cx).has_hands_full()),
            _ => design.diagram.read(cx).has_hands_full(cx),
        }
}

/// What the steps do for someone, and what they open first. Each does nothing when there is
/// nothing to do it to.
type Cx<'a, 'b> = &'a mut Context<'b, Shell>;

pub(super) fn choose_nothing(shell: &mut Shell, _: &mut Window, cx: Cx) {
    shell.choose(None, cx);
}

/// Does something to the plan of what runs.
fn on_plan(shell: &Shell, cx: Cx, act: impl FnOnce(&mut Plan, &mut Context<Plan>)) {
    if let Some(running) = shell.running() {
        let plan = running.read(cx).plan().clone();
        plan.update(cx, act);
    }
}

/// Does something to the floors.
fn on_floors(shell: &Shell, cx: Cx, act: impl FnOnce(&mut Floors, &mut Context<Floors>)) {
    if let Some(floors) = shell.floors() {
        floors.update(cx, act);
    }
}

pub(super) fn show_waiting(shell: &mut Shell, window: &mut Window, cx: Cx) {
    on_floors(shell, cx, |floors, cx| floors.tour_list(window, cx));
}

pub(super) fn place_first(shell: &mut Shell, _: &mut Window, cx: Cx) {
    on_floors(shell, cx, |floors, cx| floors.tour_place(cx));
}

pub(super) fn draw_room(shell: &mut Shell, _: &mut Window, cx: Cx) {
    on_floors(shell, cx, |floors, cx| floors.tour_draw(cx));
}

pub(super) fn find_printer(shell: &mut Shell, window: &mut Window, cx: Cx) {
    on_floors(shell, cx, |floors, cx| floors.tour_find("pri", window, cx));
}

pub(super) fn show_joined(shell: &mut Shell, window: &mut Window, cx: Cx) {
    on_floors(shell, cx, |floors, cx| floors.tour_joined(window, cx));
}

pub(super) fn follow_cable(shell: &mut Shell, window: &mut Window, cx: Cx) {
    on_floors(shell, cx, |floors, cx| floors.tour_follow(window, cx));
}

pub(super) fn choose_nothing_here(shell: &mut Shell, _: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| plan.show_only(None, cx));
}

pub(super) fn choose_service(shell: &mut Shell, _: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| plan.show_only(plan.to_show(false), cx));
}

pub(super) fn choose_machine(shell: &mut Shell, _: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| plan.show_only(plan.to_show(true), cx));
}

pub(super) fn add_service(shell: &mut Shell, _: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| {
        if let Some(kind) = nexmap_services::find("grafana") {
            plan.put(Ok(kind), plan.to_show(true), cx);
        }
    });
}

pub(super) fn ask_what_stops(shell: &mut Shell, _: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| plan.ask_about(plan.to_show(true), cx));
}

pub(super) fn go_to_rooms(shell: &mut Shell, window: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| plan.show_only(None, cx));
    if let Some(running) = shell.running() {
        running.update(cx, |running, cx| running.go_to_rooms(window, cx));
    }
}

pub(super) fn go_to_sheet(shell: &mut Shell, window: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| plan.show_only(None, cx));
    if shell.showing() != Some(Side::Services) {
        shell.turn_to(Side::Services, window, cx);
    }
    if let Some(running) = shell.running() {
        running.update(cx, |running, cx| running.go(crate::running::Face::Sheet, None, window, cx));
    }
}

/// Turns to what runs, by machine.
pub(super) fn open_lifelines(shell: &mut Shell, window: &mut Window, cx: Cx) {
    close_checks(shell, window, cx);
    shell.turn_to(Side::Services, window, cx);
    back_to_plan(shell, window, cx);
}

pub(super) fn open_typing(shell: &mut Shell, window: &mut Window, cx: Cx) {
    shell.type_in(&TypeIn, window, cx);
}

pub(super) fn back_to_diagram(shell: &mut Shell, window: &mut Window, cx: Cx) {
    shell.turn_to(Side::Diagram, window, cx);
}

pub(super) fn back_to_plan(shell: &mut Shell, window: &mut Window, cx: Cx) {
    on_plan(shell, cx, |plan, cx| plan.show_only(None, cx));
    if let Some(running) = shell.running() {
        running.update(cx, |running, cx| running.go_to_plan(window, cx));
    }
}

pub(super) fn choose_device(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let id = shell.diagram().and_then(|d| d.read(cx).device_to_show(cx));
    shell.choose(id, cx);
}

pub(super) fn open_motion(shell: &mut Shell, window: &mut Window, cx: Cx) {
    shell.open_settings_at(Section::Sound, window, cx);
}

pub(super) fn open_library(shell: &mut Shell, window: &mut Window, cx: Cx) {
    leave_test(shell, window, cx);
    if let Some(diagram) = shell.diagram() {
        diagram.update(cx, |diagram, cx| diagram.open_library(window, cx));
    }
}

pub(super) fn add_switch(shell: &mut Shell, _: &mut Window, cx: Cx) {
    shell.choose(None, cx);
    if let Some(diagram) = shell.diagram() {
        diagram.update(cx, |diagram, cx| diagram.add_kind(DeviceType::Switch, cx));
    }
}

pub(super) fn link_devices(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let Stage::Design(design) = &shell.stage else { return };
    let session = design.session.read(cx);
    let document = session.document();
    let joined = |id: &Id| document.links.iter().filter(|l| l.source_id == *id || l.target_id == *id).count();
    // The one just added is the last without a link. It goes to the switch with the most.
    let drawn = || document.devices.iter().filter(|d| session.is_drawn(d));
    let loose = drawn().rfind(|d| joined(&d.id) == 0).or_else(|| drawn().next_back());
    let Some(from) = loose.map(|d| d.id.clone()) else { return };
    let others = drawn().filter(|d| d.id != from && !linked(document, &d.id, &from));
    let Some(to) = others.max_by_key(|d| joined(&d.id)).map(|d| d.id.clone()) else { return };
    design.session.update(cx, |s, cx| s.connect(&from, &to, cx));
}

fn linked(document: &nexmap_model::Document, a: &Id, b: &Id) -> bool {
    document
        .links
        .iter()
        .any(|l| (l.source_id == *a && l.target_id == *b) || (l.source_id == *b && l.target_id == *a))
}

pub(super) fn open_checks(shell: &mut Shell, _: &mut Window, cx: Cx) {
    if let Some(diagram) = shell.diagram() {
        diagram.update(cx, |diagram, cx| diagram.open_tab(Tab::Checks, cx));
    }
}

pub(super) fn open_health(shell: &mut Shell, window: &mut Window, cx: Cx) {
    leave_test(shell, window, cx);
    if let Some(diagram) = shell.diagram() {
        diagram.update(cx, |diagram, cx| diagram.open_tab(Tab::Health, cx));
    }
}

pub(super) fn ask_what_helps(shell: &mut Shell, window: &mut Window, cx: Cx) {
    if let Some(diagram) = shell.diagram() {
        diagram.update(cx, |diagram, cx| diagram.ask_what_helps(window, cx));
    }
}

pub(super) fn make_task(shell: &mut Shell, window: &mut Window, cx: Cx) {
    open_checks(shell, window, cx);
    if let Some(diagram) = shell.diagram() {
        diagram.read(cx).panel().clone().update(cx, |panel, cx| panel.make_task_of_first(cx));
    }
}

pub(super) fn put_right(shell: &mut Shell, window: &mut Window, cx: Cx) {
    open_checks(shell, window, cx);
    if let Some(diagram) = shell.diagram() {
        diagram.read(cx).panel().clone().update(cx, |panel, cx| panel.fix_first(cx));
    }
}

/// Nothing chosen and nothing below, so that the inspector shows the project.
pub(super) fn show_project(shell: &mut Shell, window: &mut Window, cx: Cx) {
    close_checks(shell, window, cx);
    shell.choose(None, cx);
    if let Some(diagram) = shell.diagram() {
        diagram.update(cx, |diagram, cx| diagram.show_task(None, cx));
    }
}

/// Gives the sample the logo of an organisation that does not exist.
pub(super) fn give_logo(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let Stage::Design(design) = &shell.stage else { return };
    let session = design.session.downgrade();
    let made = cx.background_spawn(async { crate::logo::example() });
    cx.spawn(async move |_, cx| {
        let logos = made.await;
        let _ = session.update(cx, |session, cx| {
            session.edit("Add a logo", cx, |document| document.set_logos(&logos));
        });
    })
    .detach();
}

pub(super) fn close_checks(shell: &mut Shell, window: &mut Window, cx: Cx) {
    leave_test(shell, window, cx);
    if let Some(diagram) = shell.diagram() {
        diagram.update(cx, |diagram, cx| {
            // The connect tool has done its part.
            diagram.canvas().clone().update(cx, |c, cx| c.choose_tool(crate::editor::Tool::Select, cx));
            diagram.close_panels(cx);
        });
    }
}

pub(super) fn fail_device(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let Some(diagram) = shell.diagram() else { return };
    let id = diagram.read(cx).device_to_show(cx);
    diagram.read(cx).canvas().clone().update(cx, |canvas, cx| {
        if !canvas.is_stress_testing() {
            canvas.start_stress_test(cx);
        }
        if let Some(id) = id {
            canvas.toggle_failure(&id, cx);
        }
    });
}

pub(super) fn leave_test(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let Some(diagram) = shell.diagram() else { return };
    diagram.read(cx).canvas().clone().update(cx, |canvas, cx| {
        if canvas.is_stress_testing() {
            canvas.end_stress_test(cx);
        }
    });
}

fn racks(shell: &Shell, cx: Cx, act: impl FnOnce(&mut RackDesigner, &mut Context<RackDesigner>)) {
    if let Some(racks) = shell.racks() {
        racks.update(cx, act);
    }
}

pub(super) fn choose_gear(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let id = shell.racks().and_then(|racks| racks.read(cx).gear_to_show());
    shell.choose(id, cx);
}

pub(super) fn open_rack_library(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| {
        racks.show_side(Face::Front, cx);
        racks.open_library(cx);
    });
}

pub(super) fn mount_gear(shell: &mut Shell, _: &mut Window, cx: Cx) {
    if shell.racks().is_some_and(|r| r.read(cx).is_full()) {
        // As the step says: another rack, and then something in it.
        let kind = nexmap_rack::rooms::empty_kinds().into_iter().next();
        kind.into_iter().for_each(|kind| racks(shell, cx, |racks, cx| racks.add_rack(kind, cx)));
    }
    let Some(rack) = shell.racks().and_then(|r| r.read(cx).current_rack().cloned()) else { return };
    let Some(gear) = nexmap_rack::catalogue::gear("sw-8") else { return };
    let Stage::Design(design) = &shell.stage else { return };
    let session = design.session.clone();
    let height = session.read(cx).document().racks.get(rack.as_str()).map_or(0, |r| r.ru_height);
    let mut made = None;
    session.update(cx, |session, cx| {
        session.edit("Add a switch", cx, |document| {
            made = (1..=height)
                .rev()
                .find_map(|ru| mount_new(document, gear, rack.as_str(), &Slot { ..gear.slot(ru, 1) }).ok());
        });
    });
    if made.is_some() {
        shell.choose(made, cx);
    }
}

pub(super) fn cable_ports(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let Stage::Design(design) = &shell.stage else { return };
    let document = design.session.read(cx).document().clone();
    if let Some((a, b)) = like_ports(&document) {
        racks(shell, cx, |racks, cx| drop(racks.connect(a, b, cx)));
    }
}

/// Two free ports of different devices that one plain cable joins.
fn like_ports(document: &nexmap_model::Document) -> Option<(PortRef, PortRef)> {
    use nexmap_engine::fit::{Connector, connector};
    let used = nexmap_rack::cabling::used_ports(document);
    let first = |d: &nexmap_model::Device| {
        let at = |p: &nexmap_model::Interface| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() };
        let free = |p: &&nexmap_model::Interface| {
            matches!(connector(d, p), Connector::Rj45 | Connector::Network { fast: false })
                && !used.contains(&at(p))
        };
        d.interfaces.iter().find(free).map(at)
    };
    let mut ends = document
        .devices
        .iter()
        .filter(|d| d.rack_id.is_some() && matches!(d.device_type, DeviceType::Switch | DeviceType::Router))
        .filter_map(first);
    Some((ends.next()?, ends.next()?))
}

pub(super) fn drop_cable_tool(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| racks.use_cable_tool(false, cx));
}

pub(super) fn flip_rack(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| {
        let to = if racks.side() == Face::Front { Face::Rear } else { Face::Front };
        racks.show_side(to, cx);
    });
}

pub(super) fn fail_feed(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| racks.fail_feed(Some(Feed::A), cx));
}

pub(super) fn mend_feed(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| {
        if racks.failed_feed().is_some() {
            racks.fail_feed(None, cx);
        }
    });
}

pub(super) fn choose_server(shell: &mut Shell, window: &mut Window, cx: Cx) {
    close_parts(shell, window, cx);
    let Stage::Design(design) = &shell.stage else { return };
    let document = design.session.read(cx).document();
    let server = document.devices.iter().find(|d| d.device_type == DeviceType::Server && d.rack_id.is_some());
    let id = server.map(|d| d.id.clone());
    shell.choose(id, cx);
    racks(shell, cx, RackDesigner::open_details);
}

pub(super) fn open_parts(shell: &mut Shell, window: &mut Window, cx: Cx) {
    if shell.facts(cx).parts_open {
        return;
    }
    let Stage::Design(design) = &shell.stage else { return };
    let session = design.session.read(cx);
    let chosen = session.selected_devices().next().map(|d| d.id.clone());
    let Some(id) = chosen.or_else(|| session.document().devices.ids().next().cloned()) else { return };
    shell.edit_ports(id, window, cx);
}

pub(super) fn add_part(shell: &mut Shell, window: &mut Window, cx: Cx) {
    // It may have been closed in the meantime.
    open_parts(shell, window, cx);
    let Some(view) = shell.front.over().and_then(|v| v.downcast::<PartsEditor>().ok()) else { return };
    // Whichever still goes on it.
    view.update(cx, |parts, cx| {
        for part in nexmap_rack::layouts::PARTS.iter() {
            if parts.add_part(part, cx) {
                break;
            }
        }
    });
}

pub(super) fn close_parts(shell: &mut Shell, window: &mut Window, cx: Cx) {
    if shell.facts(cx).parts_open {
        shell.uncover(window, cx);
    }
}

pub(super) fn join_unlike_ports(shell: &mut Shell, _: &mut Window, cx: Cx) {
    let Stage::Design(design) = &shell.stage else { return };
    let ports = unlike_ports(design.session.read(cx).document());
    racks(shell, cx, |racks, cx| {
        if !racks.is_asking()
            && let Some((a, b)) = ports
        {
            racks.connect(a, b, cx);
        }
    });
}

pub(super) fn answer_question(shell: &mut Shell, window: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| racks.answer(window, cx));
}

/// The racks from the front, with nothing open over them.
pub(super) fn open_front(shell: &mut Shell, window: &mut Window, cx: Cx) {
    shell.turn_to(Side::Racks, window, cx);
    racks(shell, cx, |racks, cx| racks.tour_front(window, cx));
}

pub(super) fn move_to_used(shell: &mut Shell, window: &mut Window, cx: Cx) {
    open_front(shell, window, cx);
    racks(shell, cx, |racks, cx| racks.tour_move(cx));
}

pub(super) fn swap_cables(shell: &mut Shell, window: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| racks.swap_cables(window, cx));
}

/// The question about the VLAN, for whoever has not got to it by moving a cable.
pub(super) fn ask_about_vlan(shell: &mut Shell, window: &mut Window, cx: Cx) {
    // Swapped twice, both are where they were, and there is nothing to ask.
    for _ in 0..2 {
        if shell.racks().is_some_and(|r| r.read(cx).asks_about_vlan()) {
            return;
        }
        move_to_used(shell, window, cx);
        swap_cables(shell, window, cx);
    }
}

pub(super) fn take_vlan_along(shell: &mut Shell, window: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| racks.take_along(window, cx));
}

pub(super) fn open_materials(shell: &mut Shell, window: &mut Window, cx: Cx) {
    open_front(shell, window, cx);
    racks(shell, cx, |racks, cx| racks.tour_materials(cx));
}

pub(super) fn fill_in_stock(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| racks.tour_stock(cx));
}

pub(super) fn open_key(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| racks.open_kinds(true, cx));
}

pub(super) fn close_key(shell: &mut Shell, _: &mut Window, cx: Cx) {
    racks(shell, cx, |racks, cx| {
        racks.use_cable_tool(false, cx);
        if racks.is_asking() || racks.key_is_open() {
            racks.open_kinds(false, cx);
        }
    });
}
