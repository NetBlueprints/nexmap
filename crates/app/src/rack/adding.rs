//! Adding racks: which room they go to, how many, and what they are called.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::Button,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Document, Id};
use nexmap_rack::{
    Width, areas,
    catalogue::RackKind,
    placement::{Fixing, Load, Slot, Space, mount_new, place},
    templates::Template,
};

use super::{
    bits::tool,
    dialogs::Dialog,
    view::{RackDesigner, What},
};
use crate::{
    audio::{self, Sound},
    theme::MONO,
    ui::{Tone, eyebrow},
};

/// The most racks added at once.
const MOST: usize = 50;

/// Where new racks go.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Where {
    Room(Id),
    New,
    Nowhere,
}

/// Racks on their way.
pub struct AddForm {
    pub(super) to: Where,
    /// The name of the new room.
    room: Entity<InputState>,
    count: usize,
    /// The name of the first. Without one they are numbered.
    name: Entity<InputState>,
    /// Gear that goes into the first of them.
    pub(super) then: Option<What>,
    _events: [Subscription; 2],
}

/// What a form asks for, or the usual when none is open.
struct Wanted {
    place: Option<Id>,
    /// The name of a room to make first.
    new: Option<String>,
    names: Vec<String>,
    /// Whether the person chose the name.
    named: bool,
    then: Option<What>,
}

/// The next free "Rack 1", "Rack 2" and so on.
fn next_name(document: &Document) -> String {
    let names: std::collections::HashSet<&str> = document.racks.iter().map(|r| r.name.as_str()).collect();
    (1..).map(|n| format!("Rack {n}")).find(|n| !names.contains(n.as_str())).unwrap_or_default()
}

/// Puts gear where it first fits in a rack. Returns whether it went in.
fn fit_in(document: &mut Document, what: &What, rack: &Id) -> bool {
    let load = match what {
        What::Gear(gear) => Load::of_gear(gear),
        What::Device(id) => {
            let Some(device) = document.devices.get(id.as_str()) else { return false };
            Load::of_device(document, device)
        }
    };
    let Some(space) = Space::in_document(document, rack.as_str()) else { return false };
    let span = if load.full_height { space.height() } else { load.slot.span };
    let slot = Slot { ru: 1, span, ..load.slot };
    let found = match slot.fixing {
        Fixing::Rail => space.nearest_free_rail(&Slot { width: Width::Full, ..slot }, 1, None),
        Fixing::Rack => space.nearest_free(&slot, 1, None).map(|ru| Slot { ru, ..slot }),
    };
    let Some(slot) = found else { return false };
    match what {
        What::Gear(gear) => mount_new(document, gear, rack.as_str(), &slot).is_ok(),
        What::Device(id) => place(document, id.as_str(), rack.as_str(), &slot).is_ok(),
    }
}

impl RackDesigner {
    /// Asks what rack to add, starting with the room in view.
    pub fn open_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let room = self.room_in_view();
        self.open_add(room, None, window, cx);
    }

    /// Asks what rack to add to a room. `then` goes into it.
    pub(super) fn open_add(
        &mut self,
        room: Option<Id>,
        then: Option<What>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = |hint: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
            let events = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            (input, events)
        };
        let ((room_name, a), (name, b)) =
            (field("Name of the new room", window, cx), field("Numbered, if you leave it empty", window, cx));
        let to = room.map_or(Where::Nowhere, Where::Room);
        let form = AddForm { to, room: room_name, count: 1, name, then, _events: [a, b] };
        self.placing = None;
        self.open_dialog(Dialog::Templates(form), window, cx);
    }

    fn wanted(&self, cx: &App) -> Wanted {
        let Some(Dialog::Templates(form)) = &self.dialog else {
            let names = vec![next_name(self.document())];
            return Wanted { place: self.room_in_view(), new: None, names, named: false, then: None };
        };
        let typed: String = form.name.read(cx).value().trim().chars().take(120).collect();
        let first = if typed.is_empty() { next_name(self.document()) } else { typed.clone() };
        let new: String = form.room.read(cx).value().trim().chars().take(120).collect();
        let (place, new) = match &form.to {
            Where::Room(id) => (Some(id.clone()), None),
            Where::New => (None, Some(if new.is_empty() { self.free_room_name() } else { new })),
            Where::Nowhere => (None, None),
        };
        let names = areas::names_from(self.document(), &first, form.count);
        Wanted { place, new, names, named: !typed.is_empty(), then: form.then.clone() }
    }

    /// The next free "Room 1", "Room 2" and so on.
    pub(super) fn free_room_name(&self) -> String {
        let taken = |n: &String| self.document().locations.iter().any(|l| l.name == *n);
        (1..).map(|n| format!("Room {n}")).find(|n| !taken(n)).unwrap_or_default()
    }

    /// Adds empty racks of a kind, as the open form says.
    pub fn add_rack(&mut self, kind: &'static RackKind, cx: &mut Context<Self>) {
        self.add_as_wanted(None, cx, |d, names, place, after| areas::add_racks(d, kind, names, place, after));
    }

    /// Adds a ready-made rack, or several, as the open form says. A whole site brings rooms
    /// of its own.
    pub fn add_template(&mut self, template: &'static Template, cx: &mut Context<Self>) {
        if template.area.is_some() {
            let mut added = None;
            if self.edit("Add rack from template", cx, |d| {
                added = areas::keeping_order(d, |d| template.add_to(d));
            }) && let Some(id) = added
            {
                // Its rooms would be hidden behind the one that is looked at.
                self.zone = None;
                self.arrive(id, cx);
                self.say_done(format!("Added {}, with its rooms.", template.label), cx);
            }
            return;
        }
        self.add_as_wanted(Some(template), cx, |d, names, place, after| {
            let mut made = Vec::with_capacity(names.len());
            for _ in &names {
                made.extend(template.add_to(d));
            }
            let row = nexmap_rack::racks_in_order(d);
            let at = after.and_then(|a| row.iter().position(|r| r.id == *a));
            let next = at.and_then(|i| row.get(i + 1)).map(|r| r.id.clone()).filter(|r| !made.contains(r));
            areas::put(d, &made, place, next.as_ref());
            made
        });
    }

    fn add_as_wanted(
        &mut self,
        template: Option<&'static Template>,
        cx: &mut Context<Self>,
        add: impl FnOnce(&mut Document, Vec<String>, Option<&Id>, Option<&Id>) -> Vec<Id>,
    ) {
        let wanted = self.wanted(cx);
        let count = wanted.names.len();
        let after = self.rack.clone();
        let (mut made, mut room, mut fits) = (Vec::new(), wanted.place.clone(), true);
        let label = match (template.is_some(), count) {
            (true, 1) => "Add rack from template",
            (true, _) => "Add racks from template",
            (_, 1) => "Add rack",
            _ => "Add racks",
        };
        let done = self.edit(label, cx, |d| {
            if let Some(name) = &wanted.new {
                room = Some(areas::make(d, name, None, None));
            }
            let names = wanted.names.clone();
            made = add(d, names, room.as_ref(), after.as_ref());
            if template.is_some() && wanted.named {
                for (id, name) in made.iter().zip(&wanted.names) {
                    d.racks.update(id.as_str(), |r| r.name = name.clone());
                }
            }
            if let (Some(what), Some(rack)) = (&wanted.then, made.first()) {
                fits = fit_in(d, what, rack);
            }
        });
        let Some(first) = made.first().cloned().filter(|_| done) else { return };
        // It must not vanish behind another room that is looked at alone.
        if self.zone.as_ref().is_some_and(|zone| *zone != room) {
            self.zone = None;
        }
        self.arrive(first.clone(), cx);
        if made.len() > 1 {
            self.picked = made;
        }
        let name = |id: &Id| self.document().racks.get(id.as_str()).map(|r| r.name.clone());
        let what = if count == 1 { name(&first).unwrap_or_default() } else { format!("{count} racks") };
        let to = room.map_or(String::new(), |id| format!(" to {}", areas::name(self.document(), Some(&id))));
        if fits {
            self.say_done(format!("Added {what}{to}."), cx);
        } else {
            self.say_done(format!("Added {what}{to}. The gear does not fit in it, so it was left out."), cx);
        }
    }

    /// Fills in the open form. Used by tests and pictures.
    pub fn ask_for_racks(&mut self, count: usize, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Templates(form)) = &mut self.dialog {
            form.count = count.clamp(1, MOST);
            let (input, name) = (form.name.clone(), name.to_owned());
            input.update(cx, |input, cx| input.set_value(name, window, cx));
            cx.notify();
        }
    }

    fn change_count(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(Dialog::Templates(form)) = &mut self.dialog {
            form.count = form.count.saturating_add_signed(by).clamp(1, MOST);
            audio::play(Sound::Toggle, cx);
            cx.notify();
        }
    }

    /// Which room, how many and what name, over the racks on offer.
    pub(super) fn render_add_form(&self, form: &AddForm, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let rooms = self.rooms();
        let label: SharedString = match &form.to {
            Where::Room(id) => areas::name(self.document(), Some(id)).into(),
            Where::New => "A new room".into(),
            Where::Nowhere => "No room".into(),
        };
        let names = self.wanted(cx).names;
        let says = match names.as_slice() {
            [one] => one.clone(),
            [first, .., last] => format!("{first} to {last}"),
            [] => String::new(),
        };
        let this = cx.entity().downgrade();
        let now = form.to.clone();
        let chooser = Button::new("add-room")
            .debug_selector(|| "add-room".into())
            .outline()
            .small()
            .w_full()
            .justify_between()
            .accessibility_label(format!("Room: {label}"))
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let choose = |to: Where, name: String| {
                    let (this, on) = (this.clone(), to == now);
                    PopupMenuItem::new(name).checked(on).on_click(move |_, window, cx| {
                        let to = to.clone();
                        let _ = this.update(cx, |this, cx| {
                            if let Some(Dialog::Templates(form)) = &mut this.dialog {
                                form.to = to;
                                if form.to == Where::New {
                                    form.room.update(cx, |room, cx| room.focus(window, cx));
                                }
                                cx.notify();
                            }
                        });
                    })
                };
                let menu = menu.min_w(px(230.)).max_h(px(340.)).scrollable(true);
                let menu = menu
                    .item(choose(Where::New, "New room\u{2026}".into()))
                    .item(choose(Where::Nowhere, "No room".into()))
                    .separator();
                rooms.iter().fold(menu, |menu, (id, name, within)| {
                    let name = if within.is_empty() { name.clone() } else { format!("{name}, {within}") };
                    menu.item(choose(Where::Room(id.clone()), name))
                })
            });
        let field = |label: &'static str| div().flex().flex_col().gap_1().child(eyebrow(label, cx));
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_4()
            .pb_4()
            .border_b_1()
            .border_color(border)
            .child(field("Room").flex_1().min_w(px(180.)).child(chooser).when(form.to == Where::New, |el| {
                el.child(Input::new(&form.room).small().aria_label("Name of the new room"))
            }))
            .child(
                field("How many").w(px(112.)).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(24.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(theme.input)
                        .child(
                            tool("add-fewer", Icon::Minus, "One less", false)
                                .xsmall()
                                .disabled(form.count <= 1)
                                .on_click(cx.listener(|this, _, _, cx| this.change_count(-1, cx))),
                        )
                        .child(div().font_family(MONO).text_xs().child(form.count.to_string()))
                        .child(
                            tool("add-more", Icon::Plus, "One more", false)
                                .debug_selector(|| "add-more".into())
                                .xsmall()
                                .disabled(form.count >= MOST)
                                .on_click(cx.listener(|this, _, _, cx| this.change_count(1, cx))),
                        ),
                ),
            )
            .child(
                field("Name")
                    .flex_1()
                    .min_w(px(200.))
                    .child(Input::new(&form.name).small().aria_label("Name of the first rack"))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{says}. A ready-made one has a name of its own.")),
                    ),
            )
            .when(form.then.is_some(), |el| {
                let what = match &form.then {
                    Some(What::Gear(gear)) => format!("The {}", gear.label.to_lowercase()),
                    Some(What::Device(id)) => {
                        self.floor.device(id).map_or("The gear".into(), |d| d.name.clone())
                    }
                    None => String::new(),
                };
                el.child(
                    div()
                        .w_full()
                        .text_sm()
                        .text_color(Tone::Info.colour(cx))
                        .child(format!("This room has no rack yet. {what} goes into the one you choose.")),
                )
            })
    }
}
