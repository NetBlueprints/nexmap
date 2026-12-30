//! What works wherever you are: the palette, settings, help, presenting, and the
//! window itself. The shell holds what is open and runs these.

use gpui_kit::{
    component::{ActiveTheme as _, WindowExt as _, notification::Notification},
    *,
};
use nexmap_ground::find::Target as Standing;
use nexmap_library::MatchKind;
use nexmap_model::Id;
use nexmap_running::plan::Key;

use crate::{
    editor,
    help::{GUIDE, Help, HelpPage, OutlineEvent, OutlineView},
    home::Home,
    intro::{Finished, Intro, Look},
    keys::{self, *},
    logo::{self, How, LogoChanged, LogoView, Whose},
    menus::{self, Offered},
    notes,
    overlay::{self, Dismissed},
    palette::{self, Around, Choice, Palette, PaletteEvent, commands::Scope},
    present::{self, Begin, Left, Presentation},
    project::Project,
    rack::{AddToDiagram, Added, RackDesigner},
    settings::{self, Section, SettingsEvent, SettingsView},
    shell::{Design, Shell, Side, Stage, Then, forget_copy},
    start::{self, Chosen, Making, Starts},
};

/// Sets up what works everywhere. The shell calls it at start-up.
pub fn init(cx: &mut App) {
    palette::init(cx);
    overlay::init(cx);
    present::init(cx);
    crate::running::init(cx);
    crate::ground::init(cx);
    start::init(cx);
    keys::bind(
        cx,
        "Shell",
        [
            ("secondary-s", Box::new(Save)),
            ("secondary-shift-h", Box::new(GoHome)),
            ("secondary-n", Box::new(NewProject)),
            ("secondary-o", Box::new(OpenFile)),
            ("secondary-k", Box::new(OpenPalette)),
            ("secondary-,", Box::new(OpenSettings)),
            ("secondary-shift-r", Box::new(OpenRacks)),
            ("secondary-shift-d", Box::new(OpenDiagram)),
            ("secondary-shift-m", Box::new(OpenServices)),
            ("secondary-shift-w", Box::new(OpenFloors)),
            ("secondary-shift-b", Box::new(keys::GoBack)),
            ("secondary-shift-o", Box::new(ShowOutline)),
            ("secondary-e", Box::new(editor::Export)),
            ("secondary-i", Box::new(editor::Import)),
            ("f5", Box::new(Present)),
            ("f1", Box::new(ShowShortcuts)),
            ("f11", Box::new(ToggleFullScreen)),
            ("secondary-q", Box::new(Quit)),
        ],
    );
    keys::bind(cx, "Shell && !Input", [("?", Box::new(ShowShortcuts))]);
    if cfg!(target_os = "macos") {
        keys::bind(
            cx,
            "Shell",
            [
                ("cmd-h", Box::new(HideApp)),
                ("cmd-alt-h", Box::new(HideOthers)),
                ("cmd-m", Box::new(Minimise)),
                ("cmd-w", Box::new(CloseWindow)),
                ("cmd-ctrl-f", Box::new(ToggleFullScreen)),
            ],
        );
    }
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
}

/// Something open over the window.
struct Over {
    view: AnyView,
    focus: FocusHandle,
    /// What had the keyboard before.
    before: Option<FocusHandle>,
    _events: Vec<Subscription>,
}

struct Showing {
    view: Entity<Presentation>,
    /// The window filled the screen already, so leaving keeps it that way.
    was_full: bool,
    _left: Subscription,
}

/// What is in front of the project or the library.
#[derive(Default)]
pub(crate) struct Front {
    over: Option<Over>,
    showing: Option<Showing>,
    /// The dialog for a logo, while it is the thing in front.
    logo: Option<WeakEntity<LogoView>>,
    /// The tour that is going on beside all that.
    pub(crate) touring: crate::tour::Touring,
}

impl Front {
    pub fn over(&self) -> Option<AnyView> {
        self.over.as_ref().map(|over| over.view.clone())
    }
}

impl Shell {
    fn scope(&self) -> Scope {
        match &self.stage {
            Stage::Design(design) if design.showing == Side::Racks => Scope::Racks,
            Stage::Design(design) if design.showing == Side::Services => Scope::Plan,
            Stage::Design(design) if design.showing == Side::Floors => Scope::Floors,
            Stage::Design(_) => Scope::Diagram,
            _ => Scope::Home,
        }
    }

    pub(crate) fn show_menus(&self, cx: &mut Context<Self>) {
        let (scope, alone) = (self.scope(), self.alone(cx).is_some());
        let offered = Offered { services: self.has_services(cx).1, floors: self.has_floors(cx).1 };
        cx.defer(move |cx| menus::show(scope, alone, offered, cx));
    }

    /// Forgets what was in front, because what was behind it has gone.
    pub(crate) fn put_away(&mut self) {
        self.front = Front::default();
    }

    /// Whether the palette, the settings, help or the outline is open.
    pub fn is_covered(&self) -> bool {
        self.front.over.is_some()
    }

    pub fn presentation(&self) -> Option<Entity<Presentation>> {
        self.front.showing.as_ref().map(|s| s.view.clone())
    }

    pub(crate) fn design(&self) -> Option<&Design> {
        match &self.stage {
            Stage::Design(design) => Some(design),
            _ => None,
        }
    }

    pub(crate) fn design_mut(&mut self) -> Option<&mut Design> {
        match &mut self.stage {
            Stage::Design(design) => Some(design),
            _ => None,
        }
    }

    /// Whether the drawing on screen has the keyboard.
    pub fn drawing_has_keys(&self, window: &Window, cx: &App) -> bool {
        self.design().is_some_and(|design| design.focus_handle(cx).is_focused(window))
    }

    /// Questions and the opening come first; nothing opens over them.
    pub(crate) fn is_busy(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        matches!(self.stage, Stage::Starting | Stage::Intro { .. })
            || window.has_active_dialog(cx)
            || self.transfer.read(cx).is_open()
    }

    /// Whether something stands in front of the design, so that keys for it are not to turn to
    /// another side or leave it: what one does not see is not to change.
    pub(crate) fn is_behind(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let own = self.design().is_some_and(|design| {
            design.diagram.read(cx).has_a_dialog()
                || design.racks.as_ref().is_some_and(|racks| racks.read(cx).has_a_dialog())
        });
        own || self.is_covered() || self.is_busy(window, cx) || self.presentation().is_some()
    }

    pub(crate) fn cover<V: Render + Focusable>(
        &mut self,
        view: Entity<V>,
        events: Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        forget_copy(window, cx);
        // One thing in front of another gives the keyboard back to what is behind both.
        let before = match self.front.over.take() {
            Some(over) => over.before,
            None => window.focused(cx),
        };
        let focus = view.focus_handle(cx);
        focus.focus(window, cx);
        self.front.over = Some(Over { view: view.into(), focus, before, _events: events });
        cx.notify();
    }

    /// Puts the keyboard on whatever is in front. A click can remove the very thing
    /// it focused, and shortcuts would then have nowhere to go.
    pub(crate) fn refocus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(window_in_front) = self.transfer.read(cx).front(cx) {
            return window_in_front.focus(window, cx);
        }
        let focus = match (&self.front.over, self.presentation(), &self.stage) {
            (Some(over), ..) => over.focus.clone(),
            (None, Some(presentation), _) => presentation.focus_handle(cx),
            (None, None, Stage::Design(design)) => design.focus_handle(cx),
            (None, None, Stage::Home { view, .. }) => view.focus_handle(cx),
            (None, None, Stage::Intro { view, .. }) => view.focus_handle(cx),
            (None, None, Stage::Starting) => return,
        };
        focus.focus(window, cx);
    }

    pub(crate) fn uncover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(over) = self.front.over.take() else { return };
        if let Stage::Home { view, .. } = &self.stage {
            view.clone().update(cx, |home, cx| home.let_toasts_go(cx));
        }
        // What had the keyboard may have gone in the meantime; `refocus` sees to that.
        match (over.before, self.presentation()) {
            (Some(before), None) => before.focus(window, cx),
            _ => self.refocus(window, cx),
        }
        cx.notify();
    }

    pub(crate) fn dismisses<V: EventEmitter<Dismissed>>(
        &self,
        view: &Entity<V>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(view, window, |this, _, _: &Dismissed, window, cx| this.uncover(window, cx))
    }

    // ---------- the palette ----------

    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        if let Stage::Home { view, .. } = &self.stage {
            let view = view.clone();
            self.uncover(window, cx);
            return view.update(cx, |home: &mut Home, cx| home.search(window, cx));
        }
        let Some(design) = self.design() else { return };
        let session = design.session.read(cx);
        let around = Around {
            document: Some(session.document().clone()),
            selection: session.selection().clone(),
            alone: self.alone(cx),
            has_lifelines: self.has_services(cx).0,
            has_floors: self.has_floors(cx).0,
            current: design.project.as_ref().map(|p| p.read(cx).id().clone()),
            ..Around::new(self.scope())
        };
        let palette = cx.new(|cx| Palette::new(around, window, cx));
        let heard = cx.subscribe_in(&palette, window, |this, _, event: &PaletteEvent, window, cx| {
            this.uncover(window, cx);
            if let PaletteEvent::Chosen(choice) = event {
                this.take(choice.clone(), window, cx);
            }
        });
        self.cover(palette, vec![heard], window, cx);
    }

    /// Does what was chosen in the palette, over an open project.
    fn take(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(design) = self.design() else { return };
        let diagram = design.diagram.clone();
        match choice {
            Choice::Command(command) => {
                // The canvas acts, whichever panel had the keyboard.
                design.focus_handle(cx).focus(window, cx);
                window.dispatch_action((command.action)(), cx);
            }
            Choice::Project(id) => self.leave_for(id, Then::Show, window, cx),
            Choice::Hit(hit) => {
                let then = match (hit.kind, hit.object) {
                    (
                        MatchKind::Device
                        | MatchKind::Rack
                        | MatchKind::Subnet
                        | MatchKind::Service
                        | MatchKind::Person,
                        Some(id),
                    ) => Then::Select(id),
                    _ => Then::Show,
                };
                self.leave_for(hit.project, then, window, cx);
            }
            Choice::Add(kind) => {
                let floors = self
                    .floors()
                    .filter(|f| self.showing() == Some(Side::Floors) && f.read(cx).floor().is_some());
                if let Some(floors) = floors {
                    kind.remember(cx);
                    return floors.update(cx, |floors, cx| floors.begin_kind(kind, None, window, cx));
                }
                self.turn_to(Side::Diagram, window, cx);
                diagram.update(cx, |diagram, cx| diagram.add_kind(kind, cx));
            }
            Choice::Template(key) => {
                self.turn_to(Side::Diagram, window, cx);
                diagram
                    .update(cx, |diagram, cx| diagram.insert_template(key, palette::template_name(key), cx));
            }
            Choice::Device(id) => self.led(window, cx, |this, window, cx| this.show_device(id, window, cx)),
            Choice::Thing(id) => self.led(window, cx, |this, window, cx| this.show_object(id, window, cx)),
            Choice::Stands(target) => self.show_on_floor(Some(target), window, cx),
            Choice::View(id) => {
                self.turn_to(Side::Diagram, window, cx);
                diagram.update(cx, |diagram, cx| diagram.show_view(&id, cx));
            }
            Choice::Rack(id) => self.led(window, cx, |this, window, cx| this.show_the_rack(id, window, cx)),
            Choice::Rule(rule) => {
                self.turn_to(Side::Diagram, window, cx);
                diagram.update(cx, |diagram, cx| diagram.add_rule(*rule, cx));
            }
        }
    }

    /// Goes to something a search found: a rack, a device, or whatever else there is.
    pub(crate) fn show_object(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(design) = self.design() else { return };
        let session = design.session.clone();
        let document = session.read(cx).document();
        if !crate::shell::holds(document, &id) {
            let text = "What this is about is no longer in the design.";
            return notes::tell(Notification::info(text), window, cx);
        }
        let key = match () {
            () if document.services.contains(id.as_str()) => Some(Key::Service(id.clone())),
            () if document.people.contains(id.as_str()) => Some(Key::Person(id.clone())),
            () => None,
        };
        if let Some(key) = key {
            self.turn_to(Side::Services, window, cx);
            if let Some(running) = self.running() {
                running.update(cx, |running, cx| running.reveal(&key, cx));
            }
            return;
        }
        let device = document.devices.get(id.as_str());
        let in_racks = device.is_some_and(nexmap_engine::topology::is_parked);
        if document.racks.contains(id.as_str()) {
            self.show_the_rack(id, window, cx);
        } else if in_racks {
            self.show_device(id, window, cx);
        } else {
            self.turn_to(Side::Diagram, window, cx);
            session.update(cx, |session, cx| session.select([id].into(), false, cx));
        }
    }

    /// Goes to something in the racks that has changed.
    pub(crate) fn show_changed(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(racks) = self.design().and_then(|d| d.racks.clone()) else { return };
        if self.design().is_some_and(|d| d.session.read(cx).document().rack_cables.contains(id.as_str())) {
            racks.update(cx, |racks, cx| racks.show_cable(id, cx));
        } else if self.design().is_some_and(|d| d.session.read(cx).document().locations.contains(id.as_str()))
        {
            racks.update(cx, |racks, cx| racks.go_to_room(Some(id), cx));
        } else {
            self.show_object(id, window, cx);
        }
    }

    fn show_the_rack(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to(Side::Racks, window, cx);
        if let Some(racks) = self.design().and_then(|d| d.racks.clone()) {
            racks.update(cx, |racks: &mut RackDesigner, cx| racks.show_rack(id, cx));
        }
    }

    /// Goes to a device, on the side of the project that is showing if it is there.
    fn show_device(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(design) = self.design() else { return };
        let session = design.session.clone();
        let device = session.read(cx).document().devices.get(id.as_str());
        let racked = device.is_some_and(|d| d.rack_id.is_some());
        // On the floors it is shown where it stands, if it does.
        let what = nexmap_model::SpotThing::device(id.clone());
        let stands = nexmap_ground::placing::whereabouts(session.read(cx).document(), &what).is_some();
        if design.showing == Side::Floors && stands {
            return self.show_on_floor(Some(Standing::Thing(what)), window, cx);
        }
        let parked = device.is_some_and(nexmap_engine::topology::is_parked);
        if racked && (design.showing == Side::Racks || parked) {
            self.turn_to(Side::Racks, window, cx);
            if let Some(racks) = self.design().and_then(|d| d.racks.clone()) {
                racks.update(cx, |racks, cx| racks.reveal(&id, cx));
            }
        } else {
            self.turn_to(Side::Diagram, window, cx);
            session.update(cx, |session, cx| session.reveal(vec![id], cx));
        }
    }

    /// Opens another project, keeping what is not saved in this one.
    fn leave_for(&mut self, id: Id, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(window, cx);
        self.keep(cx);
        self.open_project(id, then, window, cx);
    }

    pub(crate) fn keep(&self, cx: &mut Context<Self>) {
        if let Some(project) = self.project() {
            project.update(cx, Project::keep);
        }
    }

    // ---------- settings, help and the outline ----------

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) {
            return;
        }
        self.open_settings_at(Section::Appearance, window, cx);
    }

    pub(crate) fn open_settings_at(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SettingsView> {
        let view = cx.new(|cx| SettingsView::new(window, cx));
        view.update(cx, |view, cx| view.show(section, cx));
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, |this, _, SettingsEvent::ReplayOpening, window, cx| {
                this.replay(window, cx);
            }),
        ];
        self.cover(view.clone(), events, window, cx);
        view
    }

    /// Opens the settings where their file is, and asks for one.
    fn settings_file(&mut self, read: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) {
            return;
        }
        let view = self.open_settings_at(Section::Library, window, cx);
        view.update(
            cx,
            |view, cx| {
                if read { view.choose_file(window, cx) } else { view.save_file(window, cx) }
            },
        );
    }

    /// Shows the opening again, then the library. Nothing is asked and nothing is made.
    fn replay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep(cx);
        self.put_away();
        let view = cx.new(|cx| Intro::again(window, cx));
        let events =
            cx.subscribe_in(&view, window, |this, _, _: &Finished, window, cx| this.go_home(window, cx));
        self.stage = Stage::Intro { view, _events: events };
        cx.notify();
    }

    pub fn open_help(&mut self, page: HelpPage, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) {
            return;
        }
        let view = cx.new(|cx| Help::new(page, window, cx));
        let events = vec![self.dismisses(&view, window, cx)];
        self.cover(view, events, window, cx);
    }

    pub fn open_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) {
            return;
        }
        let Some(design) = self.design() else { return };
        let document = design.session.read(cx).document().clone();
        let view = cx.new(|cx| OutlineView::new(&document, window, cx));
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, |this, _, OutlineEvent::Show(id), window, cx| {
                this.uncover(window, cx);
                this.stop_presenting(window, cx);
                this.show_device(id.clone(), window, cx);
            }),
        ];
        self.cover(view, events, window, cx);
    }

    /// Shows what the racks have and the diagram lacks, and offers to add it.
    pub fn add_rack_gear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        let Some(design) = self.design() else { return };
        let session = design.session.clone();
        session.update(cx, |session, cx| session.finish_typing(cx));
        let view = cx.new(|cx| AddToDiagram::new(session, cx));
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, |this, _, Added(ids), window, cx| {
                this.uncover(window, cx);
                this.turn_to(Side::Diagram, window, cx);
                if let Some(design) = this.design() {
                    design.session.clone().update(cx, |session, cx| session.reveal(ids.clone(), cx));
                }
            }),
        ];
        self.cover(view, events, window, cx);
    }

    // ---------- the logo ----------

    /// Opens the logo of the open project.
    pub fn open_logo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        let Some(design) = self.design() else { return };
        let session = design.session.clone();
        session.update(cx, |session, cx| session.finish_typing(cx));
        let project = design.project.as_ref().map(|p| p.read(cx));
        let document = session.read(cx).document();
        let whose = Whose {
            project: project.map(|p| p.id().clone()),
            name: document.project.name.clone().into(),
            protected: project.is_some_and(|p| p.is_protected()),
        };
        let logos = document.logos();
        // Nothing else in the design changes while the dialog is in front.
        let design = document.clone();
        let room =
            move |logos: &nexmap_model::Logos| Some(design.room_for_logos(logos).err()?.to_string().into());
        let change = move |LogoChanged { label, logos, how }: &LogoChanged, cx: &mut App| {
            session.update(cx, |session, cx| {
                // Nothing else is changed while the dialog is in front, so the last step is
                // its own.
                match how {
                    How::Made => false,
                    How::Undone => session.undo(cx),
                    How::Redone => session.redo(cx),
                };
                if session.document().logos() != *logos {
                    session.edit(label, cx, |d| d.set_logos(logos));
                }
            });
        };
        let view = cx.new(|cx| LogoView::new(whose, logos, window, cx).with_room(room));
        self.show_logo(view, change, window, cx);
    }

    /// Opens the logo of a project in the library.
    pub(crate) fn open_logo_of(
        &mut self,
        id: Id,
        name: SharedString,
        logos: nexmap_model::Logos,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Stage::Home { view, .. } = &self.stage else { return };
        let home = view.clone();
        let whose = Whose { project: Some(id.clone()), name, protected: false };
        home.update(cx, |home, _| home.hold_toasts());
        let change = move |changed: &LogoChanged, cx: &mut App| {
            home.update(cx, |home, cx| home.change_logo(id.clone(), changed, cx));
        };
        let view = cx.new(|cx| LogoView::new(whose, logos, window, cx));
        self.show_logo(view, change, window, cx);
    }

    fn show_logo(
        &mut self,
        view: Entity<LogoView>,
        change: impl Fn(&LogoChanged, &mut App) + Clone + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let last = change.clone();
        let events = vec![
            cx.subscribe(&view, move |_, _, changed: &LogoChanged, cx| change(changed, cx)),
            cx.subscribe_in(&view, window, move |this, view, _: &Dismissed, window, cx| {
                if let Some(changed) = view.update(cx, |view, cx| view.last_change(cx)) {
                    last(&changed, cx);
                }
                this.uncover(window, cx);
            }),
        ];
        self.front.logo = Some(view.downgrade());
        self.cover(view, events, window, cx);
    }

    /// The library, if that is what is shown.
    pub fn home(&self) -> Option<Entity<Home>> {
        match &self.stage {
            Stage::Home { view, .. } => Some(view.clone()),
            _ => None,
        }
    }

    /// The dialog for a logo, if it is open.
    pub fn logo_view(&self) -> Option<Entity<LogoView>> {
        self.front.logo.as_ref()?.upgrade()
    }

    // ---------- presenting ----------

    pub fn start_presenting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        let Some(design) = self.design() else { return };
        let document = design.session.read(cx).document().clone();
        let canvas = design.diagram.read(cx).canvas().read(cx);
        let (projection, seen) = (canvas.projection(), canvas.window_size());
        // It begins with what is on the screen.
        let begin = match design.showing {
            Side::Diagram => None,
            Side::Floors => {
                design.floors.as_ref().and_then(|f| f.read(cx).floor().cloned()).map(Begin::Floor)
            }
            Side::Racks => {
                design.racks.as_ref().and_then(|r| r.read(cx).current_rack().cloned()).map(Begin::Rack)
            }
            Side::Services => design.running.as_ref().map(|r| match r.read(cx).rooms() {
                Some(rooms) => Begin::Rooms(rooms.read(cx).at()),
                None if r.read(cx).sheet().is_some() => Begin::Sheet,
                None => Begin::Plan(r.read(cx).plan().read(cx).arranged()),
            }),
        };
        let begin = begin.unwrap_or_default();
        let view = cx.new(|cx| Presentation::new(&document, projection, Some(seen), &begin, window, cx));
        if let Some(floors) = &design.floors {
            view.update(cx, |view, cx| view.begin_like(floors, cx));
        }
        let left = cx.subscribe_in(&view, window, |this, _, _: &Left, window, cx| {
            this.stop_presenting(window, cx);
        });
        self.uncover(window, cx);
        view.focus_handle(cx).focus(window, cx);
        let was_full = window.is_fullscreen();
        if !was_full {
            window.toggle_fullscreen();
        }
        self.front.showing = Some(Showing { view, was_full, _left: left });
        cx.notify();
    }

    pub fn stop_presenting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(showing) = self.front.showing.take() else { return };
        if !showing.was_full && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        if let Some(side) = self.showing() {
            self.turn_to(side, window, cx);
        }
        cx.notify();
    }

    /// A design with nothing in front of it yet, for pictures.
    #[cfg(feature = "frames")]
    pub fn over(document: nexmap_model::Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut shell = Self {
            stage: Stage::Starting,
            front: Front::default(),
            composed: None,
            ready: true,
            waiting: Vec::new(),
            opening: None,
            after_filing: None,
            closing: false,
            transfer: crate::shell::transfers(window, cx),
        };
        shell.show(document, window, cx);
        shell
    }

    /// The library with nothing in front of it yet, for pictures.
    #[cfg(feature = "frames")]
    pub(crate) fn over_home(view: Entity<Home>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut shell = Self::over(nexmap_model::Document::new(""), window, cx);
        let events = cx.subscribe(&view, |_, _, _, _| {});
        shell.stage = Stage::Home { view, _events: events };
        shell
    }

    /// Puts something in front, for pictures.
    #[cfg(feature = "frames")]
    pub fn put_over<V: Render + Focusable>(
        &mut self,
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cover(view, Vec::new(), window, cx);
    }

    // ---------- wiring ----------

    /// Asks what to make, or where to begin with what was asked for.
    pub fn begin(&mut self, making: Option<Making>, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        self.keep(cx);
        // A key of one's own may still ask for what is off. Then it asks what to make.
        let making = making.filter(|making| Making::offered(cx).contains(making));
        let view = cx.new(|cx| Starts::new(making, cx));
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, |this, _, Chosen { document, making }, window, cx| {
                this.uncover(window, cx);
                start::remember(*making, cx);
                if *making == Making::Floors {
                    return this.begin_floors(window, cx);
                }
                let mut document = document.clone();
                logo::give(&mut document, cx);
                this.create_as(document, Some(*making), window, cx);
            }),
        ];
        self.cover(view, events, window, cx);
    }

    /// Makes a project that begins with the plan of a floor, and asks for that. Without one it can
    /// still begin with an empty floor.
    pub(crate) fn begin_floors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut document = nexmap_model::Document::new("Untitled");
        logo::give(&mut document, cx);
        let before = self.floors();
        self.create_as(document, Some(Making::Floors), window, cx);
        // The project that is open may not let itself be left yet.
        if let Some(floors) = self.floors().filter(|floors| before.as_ref() != Some(floors)) {
            floors.update(cx, |floors, cx| floors.choose_plan(crate::ground::Goal::New, window, cx));
        }
    }

    pub(crate) fn listen(&self, el: Div, cx: &mut Context<Self>) -> Div {
        // Quitting closes the window, which waits for the last edits to be stored.
        el.on_action(cx.listener(|this, _: &Quit, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &OpenPalette, window, cx| this.open_palette(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)))
            .on_action(
                cx.listener(|this, _: &SaveSettings, window, cx| this.settings_file(false, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ReadSettings, window, cx| this.settings_file(true, window, cx)))
            .on_action(cx.listener(|_, _: &ReadGuide, _, cx| cx.open_url(GUIDE)))
            .on_action(cx.listener(|this, _: &TakeTour, window, cx| this.take_tour(None, window, cx)))
            .on_action(cx.listener(|this, _: &TourNews, window, cx| {
                this.take_tour(Some(crate::tour::LATEST), window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowShortcuts, window, cx| {
                this.open_help(HelpPage::Shortcuts, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowGlossary, window, cx| {
                this.open_help(HelpPage::Glossary, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowAbout, window, cx| {
                this.open_help(HelpPage::About, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowNews, window, cx| {
                this.open_help(HelpPage::News, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CheckForUpdates, window, cx| this.open_updates(window, cx)))
            .on_action(cx.listener(|this, _: &ReportProblem, window, cx| this.open_report(None, window, cx)))
            .on_action(cx.listener(|this, _: &ShowOutline, window, cx| this.open_outline(window, cx)))
            .on_action(cx.listener(|this, _: &EditLogo, window, cx| this.open_logo(window, cx)))
            .on_action(cx.listener(|this, _: &Present, window, cx| this.start_presenting(window, cx)))
            .on_action(cx.listener(|this, _: &NewProject, window, cx| this.begin(None, window, cx)))
            .on_action(cx.listener(|this, _: &NewDiagram, window, cx| {
                this.begin(Some(Making::Network), window, cx);
            }))
            .on_action(cx.listener(|this, _: &StartExample, window, cx| {
                if this.is_busy(window, cx) || this.presentation().is_some() {
                    return;
                }
                this.keep(cx);
                this.create_as(nexmap_plan::practice::design(), Some(Making::Network), window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewServices, window, cx| {
                this.begin(Some(Making::Services), window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewFloors, window, cx| {
                if this.is_busy(window, cx) || this.presentation().is_some() {
                    return;
                }
                // Somebody who has them off is asked what to make instead.
                if !Making::offered(cx).contains(&Making::Floors) {
                    return this.begin(None, window, cx);
                }
                this.keep(cx);
                this.begin_floors(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewRackDesign, window, cx| {
                this.begin(Some(Making::Racks), window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| {
                if !this.is_busy(window, cx) {
                    this.open_file(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenServices, window, cx| {
                if this.is_behind(window, cx) {
                    return;
                }
                if this.design().is_some() && !this.has_services(cx).1 {
                    let words = "Lifelines is off in the settings. Turn it on there to add what runs here.";
                    return notes::tell(Notification::info(words), window, cx);
                }
                this.turn_to(Side::Services, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFloors, window, cx| {
                if this.is_behind(window, cx) {
                    return;
                }
                if this.design().is_some() && !this.has_floors(cx).1 {
                    let words = format!(
                        "{} is off in the settings. Turn it on there to say where everything stands.",
                        crate::ground::name()
                    );
                    return notes::tell(Notification::info(words), window, cx);
                }
                this.turn_to(Side::Floors, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenRacks, window, cx| {
                if !this.is_behind(window, cx) {
                    this.turn_to(Side::Racks, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &AddRackGear, window, cx| this.add_rack_gear(window, cx)))
            .on_action(cx.listener(|this, _: &OpenDiagram, window, cx| {
                if !this.is_behind(window, cx) {
                    this.turn_to(Side::Diagram, window, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &ToggleTheme, _, cx| {
                let look = if cx.theme().is_dark() { Look::Light } else { Look::Dark };
                settings::change(cx, |s| s.look = look);
            }))
            .on_action(cx.listener(|_, _: &ToggleSound, window, cx| {
                settings::change(cx, |s| s.sound = !s.sound);
                let words = if settings::with(cx, |s| s.sound) { "Sound is on." } else { "Sound is off." };
                notes::tell(Notification::info(words), window, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleMotion, window, cx| {
                use settings::Motion::{Off, System};
                settings::change(cx, |s| s.motion = if s.motion == Off { System } else { Off });
                let words = if settings::with(cx, |s| s.motion) == Off {
                    "Motion is off."
                } else {
                    "Motion follows your system again."
                };
                notes::tell(Notification::info(words), window, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| window.toggle_fullscreen()))
            .on_action(cx.listener(|_, _: &Minimise, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
    }
}
