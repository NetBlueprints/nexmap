//! All rooms in one list, to manage them, and the buildings and floors they are in.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        menu::DropdownMenu as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Document, Id, Location, LocationKind};
use nexmap_plan::places;
use nexmap_rack::{
    areas::{self, AreaRow, without_racks_elsewhere},
    power::{kilos, kilowatts},
};

use super::{
    bits::{key, segments, tool},
    dialogs::Dialog,
    library::element_name,
    palette::hex,
    rooms::{Named, fill},
    view::RackDesigner,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::{MONO, Signal},
    ui::{eyebrow, name_field},
};

/// With fewer rooms than this there is nothing to search.
const FILTER_FROM: usize = 8;

pub struct RoomList {
    filter: Entity<InputState>,
    scroll: ScrollHandle,
    _events: Subscription,
}

/// The place round a room: one there is, or a new one.
pub struct Home {
    pub(super) inside: Option<Id>,
    /// Making a new one, and what it is.
    pub(super) new: Option<LocationKind>,
    pub(super) name: Entity<InputState>,
    _events: Subscription,
}

/// Putting a room in a building or on a floor.
pub struct HomeForm {
    room: Id,
    pub(super) home: Home,
}

/// The floor that a room is drawn on.
fn drawn_on<'a>(document: &'a Document, room: &Id) -> Option<&'a Id> {
    let outline = document.room_outlines.iter().find(|o| o.location_id.as_ref() == Some(room))?;
    let floor = document.floor_plans.get(outline.floor_plan_id.as_str())?.location_id.as_ref()?;
    document.locations.contains(floor.as_str()).then_some(floor)
}

/// A room that is said to be in nothing is at least on the floor whose plan it is drawn on.
fn on_its_floor(document: &Document, row: AreaRow) -> AreaRow {
    let floor = row.place.as_ref().filter(|_| row.within.is_empty()).and_then(|id| drawn_on(document, id));
    match floor {
        Some(floor) => {
            let mut within = areas::within(document, Some(floor));
            if !within.is_empty() {
                within.push_str(" / ");
            }
            within.push_str(&areas::name(document, Some(floor)));
            AreaRow { within, ..row }
        }
        None => row,
    }
}

pub(super) fn is_larger(place: &Location) -> bool {
    matches!(place.kind, LocationKind::Site | LocationKind::Building | LocationKind::Floor)
}

impl Home {
    pub fn new(inside: Option<Id>, window: &mut Window, cx: &mut Context<RackDesigner>) -> Self {
        let name = cx.new(|cx| name_field(InputState::new(window, cx).placeholder("Head office")));
        let events = cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => match &this.dialog {
                Some(Dialog::Area(_)) => this.make_area(window, cx),
                Some(Dialog::Home(_)) => this.keep_home(window, cx),
                _ => {}
            },
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        Self { inside, new: None, name, _events: events }
    }

    /// The new place to make, if there is one with a name.
    pub fn made(&self, cx: &App) -> Option<Location> {
        let name = self.name.read(cx).value().trim().to_owned();
        let kind = self.new.clone().filter(|_| !name.is_empty())?;
        Some(Location { parent_id: self.inside.clone(), ..Location::new(name, kind) })
    }

    /// Whether a new place is asked for that has no name yet.
    pub fn lacks_name(&self, cx: &App) -> bool {
        self.new.is_some() && self.made(cx).is_none()
    }
}

impl RackDesigner {
    fn home_in_hand(&mut self) -> Option<&mut Home> {
        match &mut self.dialog {
            Some(Dialog::Area(form)) => Some(&mut form.home),
            Some(Dialog::Home(form)) => Some(&mut form.home),
            _ => None,
        }
    }

    /// Asks which building or floor a room is in.
    pub(super) fn open_home(&mut self, room: &Id, window: &mut Window, cx: &mut Context<Self>) {
        let up = self.document().locations.get(room.as_str()).and_then(|l| l.parent_id.clone());
        let home = Home::new(up, window, cx);
        self.open_dialog(Dialog::Home(HomeForm { room: room.clone(), home }), window, cx);
    }

    /// Puts the room where the open form says.
    pub(super) fn keep_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Home(form)) = &self.dialog else { return };
        if form.home.lacks_name(cx) {
            return self.refuse("Give the new place a name first, such as Head office.", cx);
        }
        let (room, made, inside) = (form.room.clone(), form.home.made(cx), form.home.inside.clone());
        if self.edit("Move room", cx, |d| {
            let up = made.map(|place| {
                let id = place.id.clone();
                d.locations.insert(place);
                id
            });
            let up = up.or(inside);
            if places::can_go_in(d, &room, up.as_ref()) {
                d.locations.update(room.as_str(), |l| l.parent_id = up);
            }
        }) {
            audio::play(Sound::Place, cx);
            let (name, within) = (
                areas::name(self.session.read(cx).document(), Some(&room)),
                areas::within(self.session.read(cx).document(), Some(&room)),
            );
            let text = if within.is_empty() {
                format!("{name} stands alone now.")
            } else {
                format!("{name} is in {within} now.")
            };
            self.say_done(text, cx);
        }
        self.finish_dialog(window, cx);
    }

    pub(super) fn render_home(&self, home: &Home, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let spark = Signal::of(cx).spark;
        let (border, muted) = (theme.border, theme.muted_foreground);
        let own = match &self.dialog {
            Some(Dialog::Home(form)) => Some(form.room.clone()),
            _ => None,
        };
        let d = self.document();
        let homes: Vec<(Id, String)> = places::paths(d)
            .into_iter()
            .filter(|(id, _)| d.locations.get(id.as_str()).is_some_and(is_larger))
            .filter(|(id, _)| own.as_ref().is_none_or(|own| places::can_go_in(d, own, Some(id))))
            .take(200)
            .collect();
        let none = [(None, "Nothing, it stands alone".to_owned())];
        let all = none.into_iter().chain(homes.into_iter().map(|(id, path)| (Some(id), path)));
        let choices = all.enumerate().map(|(i, (id, path))| {
            let on = home.inside == id;
            div()
                .id(("room-home", i))
                .debug_selector(|| format!("room-home-{path}"))
                .role(Role::RadioButton)
                .aria_label(path.clone())
                .aria_selected(on)
                .tab_index(0)
                .cursor_pointer()
                .flex_none()
                .px_2p5()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(if on { spark } else { border })
                .focus_visible(|el| el.border_color(spark))
                .text_xs()
                .child(path)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(home) = this.home_in_hand() {
                        home.inside = id.clone();
                        cx.notify();
                    }
                }))
        });
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(eyebrow("Inside", cx))
            .child(
                div()
                    .id("room-homes")
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .max_h(px(150.))
                    .overflow_y_scroll()
                    .children(choices),
            )
            .map(|el| match &home.new {
                None => el.child(
                    div().flex().child(
                        Button::new("room-new-home")
                            .debug_selector(|| "room-new-home".into())
                            .ghost()
                            .small()
                            .icon(icon(Icon::Plus))
                            .label("New building, floor or site")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(home) = this.home_in_hand() {
                                    home.new = Some(LocationKind::Building);
                                    let name = home.name.clone();
                                    name.update(cx, |name, cx| name.focus(window, cx));
                                    cx.notify();
                                }
                            })),
                    ),
                ),
                Some(kind) => {
                    let kinds = [(0u8, "Building"), (1, "Floor"), (2, "Site")].map(|(i, name)| (i, name));
                    let at = match kind {
                        LocationKind::Floor => 1,
                        LocationKind::Site => 2,
                        _ => 0,
                    };
                    let round = home.inside.as_ref().map(|id| places::path(self.document(), id));
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(border)
                            .child(segments(
                                "room-home-kind",
                                "What it is",
                                &kinds,
                                Some(at),
                                cx,
                                move |at, window, cx| {
                                    let _ = this.update(cx, |this, cx| {
                                        if let Some(home) = this.home_in_hand() {
                                            home.new = Some(match at {
                                                1 => LocationKind::Floor,
                                                2 => LocationKind::Site,
                                                _ => LocationKind::Building,
                                            });
                                            // On to its name.
                                            let name = home.name.clone();
                                            name.update(cx, |name, cx| name.focus(window, cx));
                                            cx.notify();
                                        }
                                    });
                                },
                            ))
                            .child(Input::new(&home.name).small().aria_label("Name of the new place"))
                            .children(round.map(|path| {
                                div().text_xs().text_color(muted).child(format!("It is made inside {path}."))
                            })),
                    )
                }
            })
    }

    pub(super) fn render_home_form(&self, form: &HomeForm, cx: &mut Context<Self>) -> Div {
        self.render_home(&form.home, cx)
    }

    pub(super) fn home_words(&self, form: &HomeForm) -> String {
        let name = areas::name(self.document(), Some(&form.room));
        format!("Where {name} is. Labels and lists show it, and rooms in one building stay together.")
    }

    pub(super) fn home_action(&self, form: &HomeForm, cx: &mut Context<Self>) -> Button {
        Button::new("room-home-keep")
            .debug_selector(|| "room-home-keep".into())
            .primary()
            .label("Put it there")
            .disabled(form.home.lacks_name(cx))
            .on_click(cx.listener(|this, _, window, cx| this.keep_home(window, cx)))
    }

    // ---- the list --------------------------------------------------------

    /// Shows all rooms in one list.
    pub fn open_rooms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Find a room"));
        let events = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let many = self.rooms().len() >= FILTER_FROM;
        let list = RoomList { filter: filter.clone(), scroll: ScrollHandle::new(), _events: events };
        self.listing = true;
        self.open_dialog(Dialog::Rooms(list), window, cx);
        if many {
            filter.update(cx, |filter, cx| filter.focus(window, cx));
        }
    }

    /// The list is not to come back once what it led to is done.
    pub(super) fn finish_list(&mut self) {
        self.listing = false;
        if matches!(self.dialog, Some(Dialog::Rooms(_))) {
            self.dialog = None;
        }
    }

    /// Closes what is open. If it was opened from the list of rooms, that comes back.
    pub(super) fn finish_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.dialog, Some(Dialog::Rooms(_))) {
            return cx.notify();
        }
        self.dialog = None;
        if self.listing {
            // It shows what has just been done.
            self.edited(cx);
            return self.open_rooms(window, cx);
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn matching(&self, list: &RoomList, cx: &App) -> (Vec<AreaRow>, Vec<AreaRow>) {
        let text = list.filter.read(cx).value().trim().to_lowercase();
        let d = self.document();
        let has = |r: &AreaRow| {
            text.is_empty() || format!("{} {} {}", r.within, r.name, r.note).to_lowercase().contains(&text)
        };
        let rows = areas::area_rows(d).into_iter().map(|row| on_its_floor(d, row)).filter(has).collect();
        let drawn = without_racks_elsewhere(d).into_iter().map(|id| AreaRow {
            name: areas::name(d, Some(&id)),
            within: areas::within(d, Some(&id)),
            place: Some(id),
            ..AreaRow::default()
        });
        let drawn = drawn.map(|row| on_its_floor(d, row));
        (rows, drawn.filter(has).collect())
    }

    /// The rooms the open list shows. Used by tests.
    pub fn listed_rooms(&self, cx: &App) -> Vec<String> {
        let Some(Dialog::Rooms(list)) = &self.dialog else { return Vec::new() };
        let (rows, drawn) = self.matching(list, cx);
        rows.into_iter().chain(drawn).map(|r| r.name).collect()
    }

    /// The same with where each of them is. Used by tests.
    pub fn listed_places(&self, cx: &App) -> Vec<(String, String)> {
        let Some(Dialog::Rooms(list)) = &self.dialog else { return Vec::new() };
        let (rows, drawn) = self.matching(list, cx);
        rows.into_iter().chain(drawn).map(|r| (r.name, r.within)).collect()
    }

    pub(super) fn render_rooms(&self, list: &RoomList, wide: f32, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let (rows, drawn) = self.matching(list, cx);
        let total = self.rooms().len();
        let filtered = !list.filter.read(cx).value().trim().is_empty();
        let roomy = wide >= 900.;
        let head = |name: &'static str, width: f32, cx: &App| {
            div().w(px(width)).flex_none().child(eyebrow(name, cx))
        };
        let homes: Vec<(Id, String, usize)> = {
            let d = self.document();
            let held = |id: &Id| {
                let on = |l: &&Location| l.parent_id.as_ref().or_else(|| drawn_on(d, &l.id)) == Some(id);
                d.locations.iter().filter(on).count()
            };
            let larger = |id: &Id| d.locations.get(id.as_str()).is_some_and(is_larger);
            places::paths(d)
                .into_iter()
                .filter(|(id, _)| larger(id))
                .map(|(id, p)| (id.clone(), p, held(&id)))
                .collect()
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(total >= FILTER_FROM, |el| {
                        el.child(
                            div()
                                .w(px(240.))
                                .child(Input::new(&list.filter).small().aria_label("Find a room")),
                        )
                    })
                    .child(div().flex_1().text_xs().text_color(muted).child(if filtered {
                        format!("{} of {total} rooms", rows.len() + drawn.len())
                    } else if total == 1 {
                        "1 room".into()
                    } else {
                        format!("{total} rooms")
                    }))
                    .child(
                        Button::new("rooms-new")
                            .debug_selector(|| "rooms-new".into())
                            .outline()
                            .small()
                            .icon(icon(Icon::Plus))
                            .label("New room")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_new_room(None, window, cx)),
                            ),
                    ),
            )
            .when(rows.is_empty() && drawn.is_empty(), |el| {
                el.child(div().py_6().text_sm().text_color(muted).text_center().child(if filtered {
                    "No room is called that."
                } else {
                    "No rooms yet. Make one, then add racks to it."
                }))
            })
            .when(!rows.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .px_2()
                                .pb_1()
                                .border_b_1()
                                .border_color(border)
                                .child(div().flex_1().min_w_0().pl_5().child(eyebrow("Room", cx)))
                                .child(head("Racks", 46., cx))
                                .child(head("Space", 78., cx))
                                .child(head("Power", 66., cx))
                                .when(roomy, |el| el.child(head("Weight", 60., cx)))
                                .child(head("To other rooms", 92., cx))
                                .when(roomy, |el| el.child(head("Note", 170., cx)))
                                .child(div().w(px(116.)).flex_none()),
                        )
                        .child(
                            div()
                                .id("rooms-list")
                                .track_scroll(&list.scroll)
                                .flex()
                                .flex_col()
                                .children(rows.iter().map(|row| self.room_line(row, roomy, cx))),
                        ),
                )
            })
            .when(!rows.is_empty(), |el| {
                let line = div().text_xs().text_color(muted).debug_selector(|| "rooms-elsewhere".into());
                el.children(places::racks_elsewhere(self.document()).map(|words| line.child(words)))
            })
            .when(!drawn.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .pt_2()
                        .child(eyebrow("Without racks, on the diagram or a floor plan", cx))
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child("They have no rack. They show in the rack design once they have one."),
                        )
                        .children(drawn.iter().map(|row| self.room_line(row, roomy, cx))),
                )
            })
            .when(!homes.is_empty() && !filtered, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .pt_2()
                        .child(eyebrow("Sites, buildings and floors", cx))
                        .children(
                            homes.into_iter().map(|(id, path, held)| self.home_line(id, path, held, cx)),
                        ),
                )
            })
    }

    fn room_line(&self, row: &AreaRow, roomy: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted, line, hover) = (theme.muted_foreground, theme.table_row_border, theme.muted);
        let spark = Signal::of(cx).spark;
        let place = row.place.clone();
        let id = place.as_ref().map_or_else(|| "none".into(), |id| element_name(id).to_string());
        let tint = row.colour.as_deref().and_then(hex);
        let some = !row.racks.is_empty();
        let cell = |width: f32, text: String| {
            div().w(px(width)).flex_none().truncate().font_family(MONO).text_xs().child(text)
        };
        let or = |yes: bool, text: String| if yes { text } else { "–".to_owned() };
        let shown = self.floor.area_with(place.as_ref()).is_some();
        let last = self.floor.row.areas.iter().filter(|a| a.place.is_some()).count();
        let turn = self.floor.area_with(place.as_ref()).filter(|_| place.is_some());
        let (go, add, left, right, more) =
            (place.clone(), place.clone(), place.clone(), place.clone(), place.clone());
        let (name, this) = (row.name.clone(), cx.entity().downgrade());
        div()
            .id(key("room-line", &id))
            .debug_selector(|| format!("room-line-{name}"))
            .role(Role::Row)
            .aria_label(format!("{name}, {} racks", row.racks.len()))
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_3()
            .min_h(px(44.))
            .px_2()
            .border_b_1()
            .border_color(line)
            .hover(|el| el.bg(hover))
            .focus_visible(|el| el.bg(hover).border_color(spark))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div().size(px(8.)).flex_none().rounded(px(2.)).bg(tint.unwrap_or(muted.opacity(0.3))),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name.clone()),
                            )
                            .when(!row.within.is_empty(), |el| {
                                el.child(
                                    div().truncate().text_xs().text_color(muted).child(row.within.clone()),
                                )
                            }),
                    ),
            )
            .child(cell(46., row.racks.len().to_string()))
            .child(cell(78., or(some, format!("{}/{}U", row.used, row.height))))
            .child(cell(66., or(row.watts > 0., kilowatts(row.watts))))
            .when(roomy, |el| el.child(cell(60., or(row.weight_kg > 0., kilos(row.weight_kg)))))
            .child(cell(92., or(row.runs > 0, row.runs.to_string())))
            .when(roomy, |el| {
                let note = row.note.lines().collect::<Vec<_>>().join(" ");
                el.child(div().w(px(170.)).flex_none().truncate().text_xs().text_color(muted).child(note))
            })
            .child(
                div()
                    .w(px(116.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    // The buttons do what they say, and not what the line does.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        tool(key("room-add", &id), Icon::Plus, format!("Add a rack to {name}"), false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_add(add.clone(), None, window, cx);
                            })),
                    )
                    .when_some(turn, |el, turn| {
                        el.child(
                            tool(key("room-up", &id), Icon::ChevronUp, "Earlier in the row", false)
                                .disabled(turn == 0)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(id) = &left {
                                        this.move_room(id, -1, cx);
                                    }
                                })),
                        )
                        .child(
                            tool(key("room-down", &id), Icon::ChevronDown, "Later in the row", false)
                                .disabled(turn + 1 >= last)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(id) = &right {
                                        this.move_room(id, 1, cx);
                                    }
                                })),
                        )
                    })
                    .child(
                        tool(key("room-more", &id), Icon::More, format!("More for {name}"), false)
                            .debug_selector(|| format!("room-more-{name}"))
                            .dropdown_menu(move |menu, window, cx| {
                                let entries = this.upgrade().map(|t| t.read(cx).room_entries(&more, cx));
                                fill(menu.min_w(px(210.)), entries.unwrap_or_default(), &this, window, cx)
                            }),
                    ),
            )
            .when(shown, |el| {
                el.on_click(cx.listener(move |this, _, window, cx| {
                    this.finish_list();
                    this.focus.focus(window, cx);
                    this.go_to_room(go.clone(), cx);
                }))
            })
    }

    fn home_line(&self, id: Id, path: String, held: usize, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let (edit, gone, asks) = (id.clone(), id.clone(), places::what_deleting_does(self.document(), &id));
        let element = element_name(&id).to_string();
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_2()
            .min_h(px(32.))
            .child(div().flex_1().min_w_0().truncate().text_sm().child(path.clone()))
            .child(div().flex_none().text_xs().text_color(muted).child(match held {
                0 => "Empty".to_owned(),
                1 => "1 place in it".to_owned(),
                n => format!("{n} places in it"),
            }))
            .child(tool(key("home-rename", &element), Icon::Edit, format!("Rename {path}"), false).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.start_naming(Named::Home(edit.clone()), window, cx);
                }),
            ))
            .child(
                tool(key("home-delete", &element), Icon::Trash, format!("Delete {path}. {asks}"), false)
                    .debug_selector(|| format!("home-delete-{path}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.edit("Delete place", cx, |d| {
                            areas::keeping_order(d, |d| places::remove(d, &gone));
                        }) {
                            audio::play(Sound::Delete, cx);
                            this.say_done(format!("Deleted {path}. {asks}"), cx);
                        }
                    })),
            )
    }

    /// Scrolls the tabs to the name of a room.
    pub(super) fn show_tab_of(&self, area: usize) {
        if let Some(zone) = self.floor.area(area) {
            // Its own name and those before it are among the tabs of the racks.
            self.tabs.scroll_to_item(zone.racks.start + area);
        }
    }

    /// Shows a room and what is known about it.
    pub fn go_to_room(&mut self, place: Option<Id>, cx: &mut Context<Self>) {
        if self.zone.as_ref().is_some_and(|zone| *zone != place) || self.whole || self.single {
            (self.zone, self.whole, self.single) = (None, false, false);
            self.rearrange(cx);
        }
        if let Some(area) = self.floor.area_with(place.as_ref()) {
            self.show_tab_of(area);
        }
        self.choose_area(place, cx);
        self.bring_room_into_view();
    }
}
