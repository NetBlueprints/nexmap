//! The settings on screen. Every change is applied and kept at once.

use std::path::PathBuf;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        slider::{Slider, SliderEvent, SliderState},
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_rack::{cabling::COLOURS, joining::USUAL_COLOURS};

use super::{
    CableLengths, Density, Grid, LinkArrow, LinkShape, Motion, NameSize, Section, Settings, Spark, TextSize,
    Updates, Wheel, ZOOM_SPEEDS, keymap,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    home::pieces::{mono, quiet, segment, segments},
    intro::Look,
    keys::{CheckForUpdates, ShowNews},
    motion::{Beat, Mark, MotionExt as _},
    overlay::{self, Dismissed},
    palette::commands::{Command, Scope},
    store::Store,
    transfer,
    ui::{Tone, eyebrow, key_cap},
    updates,
};

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Canvas => "Canvas",
            Self::Pointer => "Mouse and touchpad",
            Self::Sound => "Sound and motion",
            Self::Library => "You and your library",
            Self::Updates => "New versions",
            Self::Shortcuts => "Shortcuts",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Appearance => Icon::ColourBy,
            Self::Canvas => Icon::Grid,
            Self::Pointer => Icon::Select,
            Self::Sound => Icon::Sound,
            Self::Library => Icon::Folder,
            Self::Updates => Icon::Refresh,
            Self::Shortcuts => Icon::Keyboard,
        }
    }

    fn lines(self) -> impl Iterator<Item = &'static Line> {
        LINES.iter().filter(move |l| l.section == self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Theme,
    Spark,
    Density,
    Text,
    Grid,
    Snap,
    NameSize,
    Addresses,
    LinkNames,
    Ports,
    LinkShape,
    LinkArrow,
    Minimap,
    CableLengths,
    KindColours,
    CablesByKind,
    Services,
    Floors,
    Wheel,
    ZoomSpeed,
    ZoomWay,
    Sound,
    Volume,
    RoomSounds,
    Motion,
    Name,
    Folder,
    File,
    Opening,
    Updates,
    LookNow,
    News,
}

/// One setting: what it is called, what it does and other words for it.
struct Line {
    section: Section,
    what: What,
    label: &'static str,
    hint: &'static str,
    also: &'static str,
}

const fn line(
    section: Section,
    what: What,
    label: &'static str,
    hint: &'static str,
    also: &'static str,
) -> Line {
    Line { section, what, label, hint, also }
}

#[rustfmt::skip]
static LINES: [Line; 32] = {
    use Section::*;
    [
        line(Appearance, What::Theme, "Theme", "System follows your computer.", "light dark mode look colour"),
        line(Appearance, What::Spark, "Accent", "The one live colour: what is chosen, and what is on the move.", "colour color spark blue"),
        line(Appearance, What::Density, "Density", "Compact fits more rows in tables and lists.", "compact spacing rows"),
        line(Appearance, What::Text, "Text size", "The words around your drawing. Zoom changes the drawing itself.", "font bigger smaller accessibility"),
        line(Canvas, What::Grid, "Grid", "The dots behind a drawing.", "background dots strength"),
        line(Canvas, What::Snap, "Snap to grid", "Hold Alt while dragging to place freely.", "align"),
        line(Canvas, What::NameSize, "Name size", "The names under devices.", "label font"),
        line(Canvas, What::Addresses, "Show addresses", "Under each device's name.", "ip label management"),
        line(Canvas, What::LinkNames, "Show link labels", "Names and speeds, where there is room.", "bandwidth label connection"),
        line(Canvas, What::Ports, "Show ports", "At the ends of links, when zoomed in close.", "interface label"),
        line(Canvas, What::LinkShape, "New links run", "Links you already have stay as they are.", "routing style straight curved orthogonal"),
        line(Canvas, What::LinkArrow, "Arrows on new links", "", "direction head style"),
        line(Canvas, What::Minimap, "Map of the design", "In the corner, when part of the drawing is out of sight.", "minimap overview"),
        line(Canvas, What::CableLengths, "Cable lengths", "What the racks, lists, labels and exports show, and what you type.", "metres meters feet unit region measurement imperial metric rack"),
        line(Canvas, What::KindColours, "Colour new cables by kind", "Press a colour to change it. Cables you already have keep theirs.", "cable colour color fibre copper power dac stacking default rack"),
        line(Canvas, What::CablesByKind, "Show cables by kind", "Draws every cable in the colour of its kind. The design does not change.", "cable colour color rack fibre copper"),
        line(Canvas, What::Services, "Lifelines: what runs on the machines", "A side of every project for its services, and what stops without them. A project that has some always shows it.", "services docker virtual machines plan rooms tab hide"),
        line(Canvas, What::Floors, "Whereabouts: where everything stands", "A side of every project for its floors, and where devices and racks are on them. A project that has a floor plan always shows it.", "floors floor plan building rooms map tab hide"),
        line(Pointer, What::Wheel, "Scrolling", "Hold Ctrl, or Command on a Mac, for the other one.", "wheel pan zoom mouse touchpad"),
        line(Pointer, What::ZoomSpeed, "Zoom speed", "How far one turn of the wheel goes.", "faster slower wheel"),
        line(Pointer, What::ZoomWay, "Reverse zoom", "Scrolling up zooms out.", "direction invert natural"),
        line(Sound, What::Sound, "Sounds", "Small sounds when things connect, land or fail.", "mute audio effects silence"),
        line(Sound, What::Volume, "Volume", "", "loud quiet audio"),
        line(Sound, What::RoomSounds, "Sounds in the rooms", "A cat, a digger and the like, where a design is shown as rooms.", "cat life happen mute"),
        line(Sound, What::Motion, "Motion", "Subtle has fades and colours, and nothing changes its place on the way. Off has none of it, and no blinking.", "reduce animation animations effects blinking accessibility system full subtle off"),
        line(Library, What::Name, "Your name", "Shown on this computer, and on the blueprints, PDFs, documentation and install packets you export. It is never sent anywhere.", "person author"),
        line(Library, What::Folder, "Library folder", "New projects are saved here. Choosing another moves no files.", "location path place directory"),
        line(Library, What::File, "Settings file", "Take your settings to another computer. Your name and the library folder stay here.", "export import backup save read move"),
        line(Library, What::Opening, "The opening", "See the first-launch sequence again. Your projects stay as they are.", "intro replay welcome first launch"),
        line(Section::Updates, What::Updates, "Look for new versions", "NexMap asks GitHub, which sees the request as any website does. Nothing about you or your designs is sent, and nothing is installed without you.", "update upgrade automatic daily internet network privacy github"),
        line(Section::Updates, What::LookNow, "This version", concat!("You have NexMap ", env!("CARGO_PKG_VERSION"), "."), "check for updates upgrade latest"),
        line(Section::Updates, What::News, "What's new", "What each version brought.", "changelog release notes changes"),
    ]
};

/// The section and the name of every setting.
#[cfg(test)]
pub(crate) fn every_setting() -> impl Iterator<Item = (&'static str, &'static str)> {
    LINES.iter().map(|line| (line.section.label(), line.label))
}

pub enum SettingsEvent {
    /// Show the first launch again.
    ReplayOpening,
}

/// Keys being chosen for a command.
struct Recording {
    command: &'static Command,
    /// Keys pressed that something else already uses.
    taken: Option<(Keystroke, &'static Command)>,
    _keys: Subscription,
}

pub struct SettingsView {
    section: Section,
    search: Entity<InputState>,
    name: Entity<InputState>,
    volume: Entity<SliderState>,
    speed: Entity<SliderState>,
    folder: Option<PathBuf>,
    /// Why the folder could not be changed.
    trouble: Option<SharedString>,
    /// What came of the settings file.
    file: Option<(Tone, SharedString)>,
    /// The settings from before a file was read.
    before: Option<Settings>,
    recording: Option<Recording>,
    /// The kind of cable whose colour is being chosen.
    colouring: Option<&'static str>,
    /// How often the example of motion was played.
    played: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _events: Vec<Subscription>,
}

impl EventEmitter<Dismissed> for SettingsView {}
impl EventEmitter<SettingsEvent> for SettingsView {}

impl Focusable for SettingsView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = super::get(cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search settings"));
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Your name, or a nickname")
                .default_value(now.name.clone())
        });
        let volume =
            cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(now.volume * 100.));
        let speed = cx.new(|_| {
            let (slow, fast) = ZOOM_SPEEDS;
            SliderState::new().min(slow).max(fast).step(0.05).default_value(now.zoom_speed)
        });
        let events = vec![
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scroll.set_offset(Point::default());
                    this.recording = None;
                    cx.notify();
                }
            }),
            cx.subscribe(&name, |_, name, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let name: String = name.read(cx).value().trim().chars().take(80).collect();
                    super::change(cx, |s| s.name = name);
                }
            }),
            cx.subscribe(&volume, |_, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => super::change(cx, |s| s.volume = value.end() / 100.),
                // One sound, so the new volume can be heard.
                SliderEvent::Release(_) => audio::play(Sound::Success, cx),
            }),
            cx.subscribe(&speed, |_, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    super::change(cx, |s| s.zoom_speed = value.end());
                }
            }),
        ];
        super::observe(cx, |_, _| {});
        let this = Self {
            section: Section::Appearance,
            search,
            name,
            volume,
            speed,
            folder: None,
            trouble: None,
            file: None,
            before: None,
            recording: None,
            colouring: None,
            played: 0,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _events: events,
        };
        this.read_folder(cx);
        this
    }

    pub fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.recording = None;
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    #[cfg(feature = "frames")]
    pub(super) fn pretend(
        &mut self,
        folder: &str,
        search: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.folder = Some(folder.into());
        self.search.update(cx, |input, cx| input.set_value(search.to_owned(), window, cx));
    }

    /// Shows one command asking for keys that another has.
    #[cfg(feature = "frames")]
    pub(super) fn pretend_clash(&mut self, name: &str, keys: &str, cx: &mut Context<Self>) {
        if let (Some(command), Some(keys)) = (Command::named(name), keymap::read(keys, cx)) {
            self.record(command, cx);
            self.heard(keys, cx);
        }
    }

    fn read_folder(&self, cx: &mut Context<Self>) {
        let Some(store) = Store::global(cx) else { return };
        let read = store.read(cx).read(cx, |library| Ok(library.library_folder().to_owned()));
        cx.spawn(async move |this, cx| {
            let Ok(folder) = read.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.folder = Some(folder);
                cx.notify();
            });
        })
        .detach();
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Keep projects here".into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.trouble =
                            Some(format!("The folder chooser could not be opened. {error}").into());
                        cx.notify();
                    });
                    None
                }
                _ => None,
            };
            if let Some(path) = path {
                let _ = this.update(cx, |this, cx| this.move_to(path, cx));
            }
        })
        .detach();
    }

    /// Uses another folder from now on.
    pub fn move_to(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let Some(store) = Store::global(cx) else { return };
        let moved = store.update(cx, |store, cx| {
            store.write(cx, move |library| {
                library.set_library_folder(&folder)?;
                library.rescan().map(drop)
            })
        });
        cx.spawn(async move |this, cx| {
            let moved = moved.await;
            let _ = this.update(cx, |this, cx| {
                this.trouble = moved.err().map(|error| error.to_string().into());
                this.read_folder(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Moves the sliders, which keep a place of their own, to the settings as they are.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = super::get(cx);
        self.volume.update(cx, |slider, cx| slider.set_value(now.volume * 100., window, cx));
        self.speed.update(cx, |slider, cx| slider.set_value(now.zoom_speed, window, cx));
    }

    // ---------- the settings file ----------

    /// Asks where the settings should go, and writes them there.
    pub fn save_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = "nexmap-settings.json";
        let asked = cx.prompt_for_new_path(&transfer::first_folder(), Some(name));
        let text = super::get(cx).to_file();
        cx.spawn_in(window, async move |this, cx| {
            let said = match asked.await {
                Ok(Ok(Some(path))) => {
                    let (path, renamed) = transfer::with_ending(path, name);
                    cx.background_spawn(async move {
                        let replace = !renamed && path.exists();
                        match transfer::write_file(&path, text.as_bytes(), replace) {
                            Ok(()) => (Tone::Good, format!("Saved {}.", transfer::whole_place_of(&path))),
                            Err(why) => (Tone::Bad, why),
                        }
                    })
                    .await
                }
                Ok(Err(error)) => (Tone::Bad, transfer::no_dialog(&error)),
                Ok(Ok(None)) | Err(_) => return,
            };
            let _ = this.update(cx, |this, cx| {
                this.file = Some((said.0, said.1.into()));
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for a settings file, and uses it.
    pub fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use these settings".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.read_file(path, window, cx);
                    }
                }
                Ok(Err(error)) => {
                    let words = transfer::no_dialog(&error);
                    this.file = Some((Tone::Bad, words.into()));
                    cx.notify();
                }
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    /// Uses the settings in a file, and offers to put these back.
    pub fn read_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move { transfer::read_bytes(&path) });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let now = super::get(cx);
                match read.map(|bytes| now.from_file(&bytes)) {
                    Ok(Ok(settings)) => {
                        this.adopt(settings, window, cx);
                        this.before = Some(now);
                        this.file = Some((Tone::Good, "The settings in the file are in use.".into()));
                        audio::play(Sound::Success, cx);
                    }
                    Ok(Err(problem)) => {
                        this.file = Some((Tone::Bad, problem.words().into()));
                        audio::play(Sound::Error, cx);
                    }
                    Err(why) => this.file = Some((Tone::Bad, why.into())),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn adopt(&mut self, settings: Settings, window: &mut Window, cx: &mut Context<Self>) {
        super::replace(settings, cx);
        self.follow(window, cx);
        cx.notify();
    }

    fn reset(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.recording = None;
        super::change(cx, |s| s.reset(section));
        self.follow(window, cx);
        audio::play(Sound::Undo, cx);
        cx.notify();
    }

    // ---------- shortcuts ----------

    /// Waits for the keys a command should have.
    fn record(&mut self, command: &'static Command, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, _, cx| {
            cx.stop_propagation();
            let keys = event.keystroke.clone();
            let _ = this.update(cx, |this, cx| this.heard(keys, cx));
        });
        self.recording = Some(Recording { command, taken: None, _keys: keys });
        cx.notify();
    }

    fn heard(&mut self, mut keys: Keystroke, cx: &mut Context<Self>) {
        let Some(recording) = &mut self.recording else { return };
        if keys.key == "escape" {
            self.recording = None;
        } else if keymap::is_usable(&keys) {
            keys.key_char = None;
            match keymap::clash(recording.command, &keys, cx) {
                Some(other) => recording.taken = Some((keys, other)),
                None => {
                    let command = recording.command;
                    self.recording = None;
                    self.give(command, &keys, cx);
                }
            }
        }
        cx.notify();
    }

    fn give(&mut self, command: &'static Command, keys: &Keystroke, cx: &mut Context<Self>) {
        let keys = keymap::write(keys, cx);
        super::change(cx, |s| drop(s.keys.insert(command.name().to_owned(), keys)));
        audio::play(Sound::Success, cx);
    }

    /// Takes keys from the command that has them.
    fn take_over(&mut self, cx: &mut Context<Self>) {
        let Some(Recording { command, taken: Some((keys, other)), .. }) = self.recording.take() else {
            return;
        };
        super::change(cx, |s| drop(s.keys.insert(other.name().to_owned(), String::new())));
        self.give(command, &keys, cx);
        cx.notify();
    }

    fn render_command(&self, command: &'static Command, cx: &mut Context<Self>) -> Div {
        let name = command.name();
        let own = super::with(cx, |s| s.keys.contains_key(name));
        let recording = self.recording.as_ref().filter(|r| r.command.name() == name);
        let keys = keymap::keys_for(&*(command.action)(), cx);
        let muted = cx.theme().muted_foreground;
        let spark = crate::theme::Signal::of(cx).spark;
        let row = div()
            .min_h(super::row(38., cx))
            .py_1()
            .flex()
            .items_center()
            .gap_3()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(icon(command.icon).size(px(15.)).flex_none().text_color(muted))
            .child(div().flex_1().min_w_0().truncate().child(command.title));
        let button = |id: &str, label: &'static str| {
            Button::new(ElementId::Name(format!("{id}-{name}").into())).ghost().xsmall().label(label)
        };
        match recording {
            Some(Recording { taken: Some((pressed, other)), .. }) => row
                .child(key_cap(pressed, cx))
                .child(
                    div()
                        .text_xs()
                        .text_color(Tone::Warning.colour(cx))
                        .child(format!("Already “{}”", other.title)),
                )
                .child(
                    button("take", "Use it here")
                        .outline()
                        .tooltip(format!("“{}” is left without a shortcut", other.title))
                        .on_click(cx.listener(|this, _, _, cx| this.take_over(cx))),
                )
                .child(button("stop", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.recording = None;
                    cx.notify();
                }))),
            Some(_) => row
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(spark)
                        .text_xs()
                        .child("Press the keys"),
                )
                .child(button("stop", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.recording = None;
                    cx.notify();
                }))),
            None => row
                .children(keys.iter().take(3).map(|k| key_cap(k, cx)))
                .when(keys.is_empty(), |el| el.child(quiet("None", cx)))
                .when(own, |el| {
                    el.child(button("usual", "Put back").on_click(cx.listener(move |_, _, _, cx| {
                        super::change(cx, |s| drop(s.keys.remove(name)));
                    })))
                })
                .child(
                    button("change", "Change")
                        .accessibility_label(format!("Change the shortcut for {}", command.title))
                        .on_click(cx.listener(move |this, _, _, cx| this.record(command, cx))),
                ),
        }
    }

    // ---------- drawing ----------

    /// A row of choices where one is always chosen.
    fn choices<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        label: &'static str,
        all: impl IntoIterator<Item = (T, &'static str, &'static str)>,
        now: T,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mark = Mark::new("mark");
        let options: Vec<_> = all
            .into_iter()
            .map(|(value, word, shown)| {
                segment(format!("{id}-{word}"), shown, value == now, &mark, cx)
                    .px_2p5()
                    .child(shown)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        super::change(cx, |s| set(s, value));
                        audio::play(Sound::Toggle, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        segments(&mark, cx)
            .id(id)
            .role(gpui_kit::Role::RadioGroup)
            .aria_label(label)
            .children(options)
            .into_any_element()
    }

    /// A device that is joined to another, as it goes with the choice that is on. It plays
    /// when that changes, and when it is pressed.
    fn render_example(&self, motion: Motion, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const APART: f32 = 34.;
        let (ink, spark, border) = (cx.theme().muted_foreground, cx.theme().ring, cx.theme().border);
        let device = |colour: Hsla| div().absolute().top(px(8.)).size(px(12.)).rounded(px(3.)).bg(colour);
        let id = |part: &str| SharedString::from(format!("{part}-{}-{}", motion.word(), self.played));
        div()
            .id("motion-example")
            .debug_selector(|| "motion-example".into())
            .role(gpui_kit::Role::Button)
            .aria_label("Play the example")
            .tab_index(0)
            .cursor_pointer()
            .relative()
            .flex_none()
            .w(px(78.))
            .h(px(30.))
            .border_1()
            .border_color(border)
            .rounded(cx.theme().radius)
            .hover(|s| s.border_color(ink))
            .focus_visible(|s| s.border_color(spark))
            .tooltip(crate::home::pieces::tip("Play the example"))
            .child(device(ink).left(px(9.)))
            .child(div().absolute().left(px(21.)).top(px(13.)).h(px(2.)).w(px(APART)).bg(spark).comes(
                id("example-link"),
                Beat::Example,
                |el, way| el.w(px(APART * (1. - way.left))).opacity(way.clear),
            ))
            .child(device(spark).left(px(21. + APART)).comes(
                id("example-device"),
                Beat::Example,
                |el, way| el.left(px(21. + APART * (1. - way.left))).opacity(way.clear),
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.played += 1;
                cx.notify();
            }))
    }

    fn toggle(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .debug_selector(move || id.into())
            .child(Switch::new(id).checked(on).accessibility_label(label).on_change(cx.listener(
                move |_, on: &bool, _, cx| {
                    super::change(cx, |s| set(s, *on));
                    audio::play(Sound::Toggle, cx);
                },
            )))
            .into_any_element()
    }

    fn slider(
        &self,
        slider: &Entity<SliderState>,
        label: &'static str,
        value: String,
        off: bool,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().w(px(190.)).child(Slider::new(slider).disabled(off).accessibility_label(label)))
            .child(mono(value).w(px(40.)).text_right())
            .into_any_element()
    }

    fn control(&self, line: &'static Line, cx: &mut Context<Self>) -> AnyElement {
        let now = super::get(cx);
        let label = line.label;
        match line.what {
            What::Theme => {
                let looks = [
                    (Look::Light, "light", "Light"),
                    (Look::Dark, "dark", "Dark"),
                    (Look::System, "system", "System"),
                ];
                self.choices("theme", label, looks, now.look, |s, v| s.look = v, cx)
            }
            What::Spark => {
                let dark = cx.theme().is_dark();
                let (ink, muted) = (cx.theme().foreground, cx.theme().border);
                let dots: Vec<_> = Spark::ALL
                    .iter()
                    .map(|spark| {
                        let (spark, on) = (*spark, *spark == now.spark);
                        let (light, shade) = spark.shades();
                        let id = format!("spark-{}", spark.word());
                        let selector = id.clone();
                        div()
                            .id(SharedString::from(id))
                            .debug_selector(move || selector)
                            .role(gpui_kit::Role::RadioButton)
                            .aria_label(spark.label())
                            .aria_toggled(if on { Toggled::True } else { Toggled::False })
                            .tab_index(0)
                            .size(px(26.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(if on { ink } else { ink.opacity(0.) })
                            .hover(|el| el.border_color(muted))
                            .focus_visible(|el| el.border_color(cx.theme().ring))
                            .child(div().size(px(16.)).rounded_full().bg(rgb(if dark {
                                shade
                            } else {
                                light
                            })))
                            .tooltip(crate::home::pieces::tip(spark.label()))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                super::change(cx, |s| s.spark = spark);
                                audio::play(Sound::Toggle, cx);
                            }))
                    })
                    .collect();
                div()
                    .id("sparks")
                    .role(gpui_kit::Role::RadioGroup)
                    .aria_label(label)
                    .flex()
                    .gap_1()
                    .children(dots)
                    .into_any_element()
            }
            What::Density => {
                let all = Density::ALL.iter().map(|c| (*c, c.word(), c.label()));
                self.choices("density", label, all, now.density, |s, v| s.density = v, cx)
            }
            What::Text => {
                let all = TextSize::ALL.iter().map(|c| (*c, c.word(), c.label()));
                self.choices("text", label, all, now.text, |s, v| s.text = v, cx)
            }
            What::Grid => {
                let all = Grid::ALL.iter().map(|c| (*c, c.word(), c.label()));
                self.choices("grid", label, all, now.grid, |s, v| s.grid = v, cx)
            }
            What::NameSize => {
                let all = NameSize::ALL.iter().map(|c| (*c, c.word(), c.label()));
                self.choices("name-size", label, all, now.name_size, |s, v| s.name_size = v, cx)
            }
            What::LinkShape => {
                let all = LinkShape::ALL.iter().map(|c| (*c, c.word(), c.label()));
                self.choices("link-shape", label, all, now.link_shape, |s, v| s.link_shape = v, cx)
            }
            What::LinkArrow => {
                let all = LinkArrow::ALL.iter().map(|c| (*c, c.word(), c.label()));
                self.choices("link-arrow", label, all, now.link_arrow, |s, v| s.link_arrow = v, cx)
            }
            What::Wheel => {
                let all = Wheel::ALL.iter().map(|c| (*c, c.word(), c.label()));
                self.choices("wheel", label, all, now.wheel, |s, v| s.wheel = v, cx)
            }
            What::Snap => self.toggle("snap", label, now.snap, |s, on| s.snap = on, cx),
            What::Addresses => {
                self.toggle("addresses", label, now.show_addresses, |s, on| s.show_addresses = on, cx)
            }
            What::LinkNames => {
                self.toggle("link-names", label, now.show_link_names, |s, on| s.show_link_names = on, cx)
            }
            What::Ports => self.toggle("ports", label, now.show_ports, |s, on| s.show_ports = on, cx),
            What::Minimap => self.toggle("minimap", label, now.minimap, |s, on| s.minimap = on, cx),
            What::ZoomWay => {
                self.toggle("zoom-way", label, now.zoom_reversed, |s, on| s.zoom_reversed = on, cx)
            }
            What::Sound => self.toggle("sound", label, now.sound, |s, on| s.sound = on, cx),
            What::RoomSounds => {
                self.toggle("room-sounds", label, now.room_sounds, |s, on| s.room_sounds = on, cx)
            }
            What::Services => self.toggle("services", label, now.services, |s, on| s.services = on, cx),
            What::Floors => self.toggle("floors", label, now.floors, |s, on| s.floors = on, cx),
            What::CableLengths => {
                let all = CableLengths::ALL.iter().map(|u| (*u, u.word(), u.label()));
                self.choices("cable-lengths", label, all, now.cable_lengths, |s, v| s.cable_lengths = v, cx)
            }
            What::CablesByKind => {
                self.toggle("cables-by-kind", label, now.cables_by_kind, |s, on| s.cables_by_kind = on, cx)
            }
            What::KindColours => {
                self.toggle("kind-colours", label, now.kind_colours, |s, on| s.kind_colours = on, cx)
            }
            What::Motion => {
                let all = Motion::ALL.iter().map(|m| (*m, m.word(), m.label()));
                let choices = self.choices("motion", label, all, now.motion, |s, v| s.motion = v, cx);
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.render_example(now.motion, cx))
                    .child(choices)
                    .into_any_element()
            }
            What::File => div()
                .flex()
                .gap_2()
                .when(self.before.is_some(), |el| {
                    el.child(Button::new("settings-back").ghost().small().label("Put back").on_click(
                        cx.listener(|this, _, window, cx| {
                            if let Some(before) = this.before.take() {
                                this.adopt(before, window, cx);
                                this.file = Some((Tone::Good, "Your settings are as they were.".into()));
                            }
                        }),
                    ))
                })
                .child(
                    Button::new("settings-read")
                        .outline()
                        .small()
                        .label("Read\u{2026}")
                        .accessibility_label("Read settings from a file")
                        .on_click(cx.listener(|this, _, window, cx| this.choose_file(window, cx))),
                )
                .child(
                    Button::new("settings-write")
                        .outline()
                        .small()
                        .label("Save\u{2026}")
                        .accessibility_label("Save settings to a file")
                        .on_click(cx.listener(|this, _, window, cx| this.save_file(window, cx))),
                )
                .into_any_element(),
            What::ZoomSpeed => {
                self.slider(&self.speed, label, format!("{:.0}%", now.zoom_speed * 100.), false)
            }
            What::Volume => {
                self.slider(&self.volume, label, format!("{:.0}%", now.volume * 100.), !now.sound)
            }
            What::Name => {
                div().w(px(240.)).child(Input::new(&self.name).aria_label("Your name")).into_any_element()
            }
            What::Folder => Button::new("folder")
                .outline()
                .label("Choose\u{2026}")
                .when(self.folder.is_none(), |b| component::Disableable::disabled(b, true))
                .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx)))
                .into_any_element(),
            What::Updates => {
                // Nothing is looked for until the person has said so.
                let on = now.updates == Updates::Automatic;
                let now = if on { Updates::Automatic } else { Updates::Manual };
                let all = [Updates::Automatic, Updates::Manual].map(|c| (c, c.word(), c.label()));
                self.choices("updates", label, all, now, |s, v| s.updates = v, cx)
            }
            What::LookNow => Button::new("look-now")
                .outline()
                .label("Check for updates")
                .on_click(|_, window, cx| window.dispatch_action(Box::new(CheckForUpdates), cx))
                .into_any_element(),
            What::News => Button::new("see-news")
                .outline()
                .label("See what's new")
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowNews), cx))
                .into_any_element(),
            What::Opening => Button::new("replay")
                .outline()
                .icon(icon(Icon::Play))
                .label("Play it")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::ReplayOpening)))
                .into_any_element(),
        }
    }

    /// Every kind of cable with its colour, and the colours to choose from for one of them.
    fn render_cable_colours(&self, cx: &mut Context<Self>) -> Div {
        let colours = super::with(cx, |s| s.cable_colours());
        let theme = cx.theme();
        let (edge, ink, ring, muted) = (theme.border, theme.foreground, theme.ring, theme.muted_foreground);
        let paint = |hex: &str| crate::rack::hex(hex).unwrap_or(muted);
        let kinds = USUAL_COLOURS.iter().map(|&(kind, name, _)| {
            let open = self.colouring == Some(kind);
            let colour = colours.get(kind).cloned().unwrap_or_default();
            div()
                .id(SharedString::from(format!("cable-kind-{kind}")))
                .debug_selector(move || format!("cable-kind-{kind}"))
                .role(gpui_kit::Role::Button)
                .aria_label(format!("Colour of {name}"))
                .aria_expanded(open)
                .tab_index(0)
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1p5()
                .px_1p5()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(if open { ink } else { edge })
                .focus_visible(|el| el.border_color(ring))
                .text_xs()
                .child(div().size(px(12.)).rounded(px(2.)).border_1().border_color(edge).bg(paint(&colour)))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.colouring = (this.colouring != Some(kind)).then_some(kind);
                    cx.notify();
                }))
        });
        let choices = self.colouring.map(|kind| {
            let usual = USUAL_COLOURS.iter().find(|(key, ..)| *key == kind).map_or("", |(.., c)| *c);
            let now = colours.get(kind).cloned().unwrap_or_default();
            let offered = std::iter::once((usual, "The usual one"))
                .chain(COLOURS.iter().copied().filter(|(c, _)| *c != usual));
            div().flex().flex_wrap().items_center().gap_1().pt_1().children(offered.map(|(value, name)| {
                let on = now.eq_ignore_ascii_case(value);
                div()
                    .id(SharedString::from(format!("cable-colour-{value}")))
                    .debug_selector(move || format!("cable-colour-{value}"))
                    .role(gpui_kit::Role::RadioButton)
                    .aria_label(name)
                    .aria_selected(on)
                    .tab_index(0)
                    .cursor_pointer()
                    .p(px(3.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if on { ink } else { transparent_black() })
                    .focus_visible(|el| el.border_color(ring))
                    .child(div().size(px(18.)).rounded(px(3.)).border_1().border_color(edge).bg(paint(value)))
                    .tooltip(crate::home::pieces::tip(name))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        super::change(cx, |s| {
                            if value == usual {
                                s.cable_kinds.remove(kind);
                            } else {
                                s.cable_kinds.insert(kind.to_owned(), value.to_owned());
                            }
                        });
                        audio::play(Sound::Toggle, cx);
                    }))
            }))
        });
        div()
            .pt_2()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().flex().flex_wrap().gap_1().children(kinds))
            .children(choices)
    }

    fn render_line(&self, line: &'static Line, narrow: bool, cx: &mut Context<Self>) -> Div {
        let control = self.control(line, cx);
        let folder = self.folder.as_ref().filter(|_| line.what == What::Folder);
        let trouble = self.trouble.clone().filter(|_| line.what == What::Folder);
        let file = self.file.clone().filter(|_| line.what == What::File);
        // Where it cannot look, there is nothing to choose.
        let why_not = (line.what == What::Updates)
            .then(|| updates::existing(cx).and_then(|updates| updates.read(cx).why_not()))
            .flatten();
        // A row of choices needs a line of its own when there is little room.
        let wide = matches!(
            line.what,
            What::Text
                | What::Density
                | What::Grid
                | What::LinkShape
                | What::Wheel
                | What::Motion
                | What::CableLengths
                | What::Updates
        );
        let below = narrow && wide;
        div()
            .min_h(super::row(60., cx))
            .py_2p5()
            .flex()
            .map(|el| if below { el.flex_col().items_start().gap_2() } else { el.items_center().gap_6() })
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(
                div()
                    .when(!below, |el| el.flex_1())
                    .min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(line.label))
                    .when(!line.hint.is_empty() && why_not.is_none(), |el| {
                        el.child(quiet(line.hint, cx).mt_0p5())
                    })
                    .children(why_not.clone().map(|why| quiet(why, cx).mt_0p5()))
                    .when_some(folder, |el, folder| {
                        el.child(mono(folder.display().to_string()).mt_1p5().truncate())
                    })
                    .when_some(file, |el, (tone, words)| {
                        el.child(
                            quiet(words.clone(), cx)
                                .id("settings-file-said")
                                .role(gpui_kit::Role::Status)
                                .aria_label(words)
                                .mt_1()
                                .text_color(tone.colour(cx)),
                        )
                    })
                    .when(line.what == What::KindColours, |el| el.child(self.render_cable_colours(cx)))
                    .when_some(trouble, |el, trouble| {
                        el.child(quiet(trouble, cx).mt_1().text_color(Tone::Bad.colour(cx)))
                    }),
            )
            .when(why_not.is_none(), |el| el.child(div().flex_none().child(control)))
    }

    fn render_shortcuts(&self, words: &[String], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        for scope in Scope::ALL {
            let found: Vec<_> = Command::offered(cx)
                .filter(|c| c.scope == scope)
                .filter(|c| {
                    let text = format!("{} {} {}", c.title, c.also, scope.label()).to_lowercase();
                    words.iter().all(|w| text.contains(w.as_str()))
                })
                .collect();
            if !found.is_empty() {
                out.push(
                    div()
                        .pt_5()
                        .pb_1p5()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(eyebrow(scope.label(), cx))
                        .into_any_element(),
                );
                out.extend(found.into_iter().map(|c| self.render_command(c, cx).into_any_element()));
            }
        }
        out
    }

    /// Everything that answers a search, under the names of its sections.
    fn render_found(&self, words: &[String], narrow: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        for section in Section::ALL {
            let found: Vec<_> = section
                .lines()
                .filter(|l| {
                    let text =
                        format!("{} {} {} {}", l.label, l.hint, l.also, section.label()).to_lowercase();
                    words.iter().all(|w| text.contains(w.as_str()))
                })
                .collect();
            if !found.is_empty() {
                out.push(div().pt_5().pb_1().child(eyebrow(section.label(), cx)).into_any_element());
                out.extend(found.into_iter().map(|l| self.render_line(l, narrow, cx).into_any_element()));
            }
        }
        let shortcuts = self.render_shortcuts(words, cx);
        // One letter matches nearly every shortcut, which would bury the settings.
        if words.iter().any(|w| w.chars().count() > 1) {
            out.extend(shortcuts);
        }
        out
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(960.);
        let typed = self.search.read(cx).value().to_lowercase();
        let words: Vec<String> = typed.split_whitespace().map(str::to_owned).collect();
        let searching = !words.is_empty();
        let section = self.section;
        let rows = if searching {
            self.render_found(&words, narrow, cx)
        } else if section == Section::Shortcuts {
            self.render_shortcuts(&[], cx)
        } else {
            section.lines().map(|l| self.render_line(l, narrow, cx).into_any_element()).collect()
        };
        // These are facts and answers, which have no usual state to go back to.
        let fixed = matches!(section, Section::Library | Section::Updates);
        let usual = searching || fixed || super::with(cx, |s| s.is_usual(section));
        let title = if searching { "Search results" } else { section.label() };
        let reset = (!fixed && !searching).then(|| {
            Button::new("reset")
                .ghost()
                .small()
                .icon(icon(Icon::Undo))
                .label("Reset to defaults")
                .when(usual, |b| component::Disableable::disabled(b, true))
                .on_click(cx.listener(move |this, _, window, cx| this.reset(section, window, cx)))
        });
        let nav = Section::ALL.map(|to| {
            overlay::nav_item(
                format!("section-{}", to.label()),
                to.icon(),
                to.label(),
                to == section && !searching,
                cx,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.search.update(cx, |search, cx| search.set_value("", window, cx));
                this.show(to, cx);
            }))
            .into_any_element()
        });
        let empty = rows.is_empty();
        let body = div().px_6().pb_6().children(rows).when(empty, |el| {
            el.child(crate::home::pieces::nothing(
                nexmap_art::Scene::NoMatches,
                "No setting by that name",
                "Try another word for it, such as theme, grid or volume.",
                cx,
            ))
        });
        overlay::Panel {
            name: "settings",
            label: "Settings",
            title: title.into(),
            search: Some(self.search.clone()),
            nav: nav.into(),
            actions: reset.map(IntoElement::into_any_element),
            body: body.into_any_element(),
            focus: self.focus.clone(),
            scroll: self.scroll.clone(),
        }
        .render(cx)
    }
}
