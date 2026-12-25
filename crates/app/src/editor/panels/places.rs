//! The tree of places: sites, buildings, floors, rooms and rows, and what is in
//! each of them.

use std::{collections::HashSet, ops::Range, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_engine::topology::display_name;
use nexmap_model::{Document, Id, Location, LocationKind};
use nexmap_plan::places;
use nexmap_rack::cabling::COLOURS;

use super::{Panel, bar, nothing};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{
        fields::{self, Field, Pick, choice, icon_button},
        library::art,
    },
    theme::{MONO, Signal},
    ui::eyebrow,
};

const ROW: f32 = 28.;
/// The most racks and devices of one place that are listed.
const LONGEST: usize = 100;

#[derive(Default)]
pub struct State {
    closed: HashSet<Id>,
    /// The place that is chosen, whose details are shown.
    pub at: Option<Id>,
    /// Asked to be deleted, and waiting for the answer.
    deleting: bool,
    /// The name field gets the keyboard when it is next drawn.
    naming: bool,
    scroll: UniformListScrollHandle,
    /// The rows shown and what is written in words, with the revision they are of.
    known: Option<(u64, Rc<Known>)>,
    question: Option<FocusHandle>,
}

struct Known {
    rows: Vec<places::Row>,
    words: places::FromWords,
    /// The places that were closed when the rows were worked out.
    closed: HashSet<Id>,
}

/// Something on its way to another place.
#[derive(Clone)]
enum Carried {
    Place(Id, SharedString),
    Rack(Id, SharedString),
    Device(Id, SharedString),
}

impl Carried {
    fn name(&self) -> &SharedString {
        let (Self::Place(_, name) | Self::Rack(_, name) | Self::Device(_, name)) = self;
        name
    }
}

/// What is shown under the pointer while it is carried.
struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .text_xs()
            .text_color(theme.foreground)
            .child(self.0.clone())
    }
}

fn kind_name(kind: &LocationKind) -> SharedString {
    match kind {
        LocationKind::Site => "Site".into(),
        LocationKind::Building => "Building".into(),
        LocationKind::Floor => "Floor".into(),
        LocationKind::Room => "Room".into(),
        LocationKind::Row => "Row".into(),
        LocationKind::Other(word) => word.to_string().into(),
    }
}

fn kind_icon(kind: &LocationKind) -> Icon {
    match kind {
        LocationKind::Site => Icon::Location,
        LocationKind::Building => Icon::Building,
        LocationKind::Floor => Icon::Layers,
        LocationKind::Row => Icon::Rack,
        _ => Icon::Zone,
    }
}

impl Panel {
    /// Shows the details of a place in the tree.
    #[cfg(feature = "frames")]
    pub fn choose_place(&mut self, id: Id) {
        self.places.at = Some(id);
    }

    /// Adds a place inside another, or at the top, ready to be named.
    fn add_place(&mut self, inside: Option<Id>, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document().clone();
        let within = inside.as_ref().and_then(|id| document.locations.get(id.as_str()));
        let kind = places::kind_inside(within.map(|l| &l.kind));
        // Named so that its path is not the same as that of one beside it.
        let word = kind_name(&kind);
        let taken = document.locations.iter().filter(|l| l.parent_id == inside).map(|l| l.name.as_str());
        let taken: HashSet<&str> = taken.collect();
        let name = (1..).map(|n| format!("{word} {n}")).find(|n| !taken.contains(n.as_str()));
        let place = Location { parent_id: inside.clone(), ..Location::new(name.unwrap_or_default(), kind) };
        let id = place.id.clone();
        if self.edit("Add place", cx, |document| drop(document.locations.insert(place))) {
            audio::play(Sound::Place, cx);
            if let Some(inside) = &inside {
                self.places.closed.remove(inside);
            }
            self.places.at = Some(id);
            (self.places.naming, self.places.deleting) = (true, false);
        }
    }

    fn move_place(&mut self, id: &Id, parent: Option<&Id>, after: Option<&Id>, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document();
        if !places::can_go_in(document, id, parent) {
            let text = "A place cannot go inside itself, or inside something that is in it.";
            return self.session.update(cx, |session, cx| session.notice(text, cx));
        }
        if self.edit("Move place", cx, |document| places::move_place(document, id, parent, after)) {
            audio::play(Sound::Place, cx);
            if let Some(parent) = parent {
                self.places.closed.remove(parent);
            }
            self.places.at = Some(id.clone());
        }
    }

    /// Moves the chosen place with the keyboard: among those beside it, into the one
    /// above it, or out of the one it is in.
    fn shift_place(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(id) = self.places.at.clone() else { return };
        let document = self.session.read(cx).document().clone();
        let beside = places::beside(&document, &id);
        let Some(here) = beside.iter().position(|b| **b == id) else { return };
        let up = places::parent(&document, &id);
        let say = |this: &mut Self, text: &'static str, cx: &mut Context<Self>| {
            this.session.update(cx, |session, cx| session.notice(text, cx));
        };
        match key {
            "up" if here > 0 => {
                let after = here.checked_sub(2).and_then(|i| beside.get(i)).copied();
                self.move_place(&id, up, after, cx);
            }
            "down" if here + 1 < beside.len() => self.move_place(&id, up, beside.get(here + 1).copied(), cx),
            "right" => match here.checked_sub(1).and_then(|i| beside.get(i)).copied() {
                Some(into) => {
                    let mut inside = document.locations.iter().filter(|l| l.parent_id.as_ref() == Some(into));
                    self.move_place(&id, Some(into), inside.next_back().map(|l| &l.id), cx);
                }
                None => say(self, "There is nothing above it on this level to go into.", cx),
            },
            "left" => match up {
                Some(up) => self.move_place(&id, places::parent(&document, up), Some(up), cx),
                None => say(self, "It is at the top already.", cx),
            },
            _ => {}
        }
    }

    fn drop_on(&mut self, carried: &Carried, place: Option<&Id>, cx: &mut Context<Self>) {
        match carried {
            Carried::Place(id, _) if Some(id) == place => {}
            Carried::Place(id, _) => {
                let document = self.session.read(cx).document().clone();
                let mut inside =
                    document.locations.iter().filter(|l| l.parent_id.as_ref() == place && l.id != *id);
                self.move_place(id, place, inside.next_back().map(|l| &l.id), cx);
            }
            Carried::Rack(id, _) => {
                self.edit("Move rack", cx, |d| {
                    nexmap_rack::areas::set_place(d, id.as_str(), place);
                });
            }
            Carried::Device(id, _) => {
                self.edit("Move device", cx, |d| {
                    d.devices.update(id.as_str(), |d| d.location_id = place.cloned());
                });
            }
        }
    }

    /// Puts whatever is selected on the drawing into a place, as one step.
    fn put_selected_in(&mut self, place: &Id, cx: &mut Context<Self>) {
        let ids: Vec<Id> = self.session.read(cx).selected_devices().map(|d| d.id.clone()).collect();
        let changed = self.edit("Put in place", cx, |document| {
            for id in &ids {
                document.devices.update(id.as_str(), |d| d.location_id = Some(place.clone()));
            }
        });
        if changed {
            audio::play(Sound::Place, cx);
        }
    }

    fn ask_to_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.places.at.is_some() {
            self.places.deleting = true;
            self.places.question.get_or_insert_with(|| cx.focus_handle()).focus(window, cx);
            cx.notify();
        }
    }

    fn answer(&mut self, delete: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.places.deleting = false;
        let Some(id) = self.places.at.clone().filter(|_| delete) else { return cx.notify() };
        let document = self.session.read(cx).document();
        let rows = places::tree(document, &self.places.closed);
        let here = rows.iter().position(|r| r.id == id);
        let next = here.and_then(|i| rows.get(i + 1).or(i.checked_sub(1).and_then(|i| rows.get(i))));
        let next = next.map(|r| r.id.clone());
        if self.edit("Delete place", cx, |document| {
            nexmap_rack::areas::keeping_order(document, |document| places::remove(document, &id));
        }) {
            audio::play(Sound::Delete, cx);
            self.places.at = next;
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn turn_words_into_places(&mut self, cx: &mut Context<Self>) {
        let plan = places::from_words(self.session.read(cx).document());
        let (subject, new) = (plan.subject(), plan.new.len());
        if self.edit("Turn locations into places", cx, |document| plan.apply(document)) {
            audio::play(Sound::Success, cx);
            let made = match new {
                0 => "the places you have".to_owned(),
                1 => "one new site".to_owned(),
                n => format!("{n} new sites"),
            };
            let text = format!("Put {subject} into {made}. One undo takes it all back.");
            self.session.update(cx, |session, cx| session.notice(text, cx));
        }
    }

    fn place_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.alt {
            if matches!(key, "up" | "down" | "left" | "right") {
                self.shift_place(key, cx);
                cx.stop_propagation();
            }
            return;
        }
        let document = self.session.read(cx).document().clone();
        let rows = places::tree(&document, &self.places.closed);
        let here = self.places.at.as_ref().and_then(|id| rows.iter().position(|r| r.id == *id));
        let last = rows.len().saturating_sub(1);
        let to = match (key, here) {
            ("down", at) => at.map_or(0, |i| (i + 1).min(last)),
            ("up", at) => at.map_or(last, |i| i.saturating_sub(1)),
            ("home", _) => 0,
            ("end", _) => last,
            ("right", Some(i)) => {
                if self.places.closed.remove(&rows[i].id) {
                    i
                } else {
                    (i + usize::from(rows[i].has_places)).min(last)
                }
            }
            ("left", Some(i)) => {
                if rows[i].has_places && self.places.closed.insert(rows[i].id.clone()) {
                    i
                } else {
                    let up = places::parent(&document, &rows[i].id);
                    up.and_then(|up| rows.iter().position(|r| r.id == *up)).unwrap_or(i)
                }
            }
            ("enter" | "f2", Some(i)) => {
                self.places.naming = true;
                i
            }
            ("insert", _) => {
                self.add_place(self.places.at.clone(), cx);
                cx.stop_propagation();
                return;
            }
            ("delete" | "backspace", Some(_)) => {
                self.ask_to_delete(window, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.places.at = rows.get(to).map(|r| r.id.clone());
        self.places.deleting = false;
        self.places.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }

    /// Kept as it is while something is dragged on the drawing, which changes no place.
    fn known_places(&mut self, cx: &App) -> Rc<Known> {
        let session = self.session.read(cx);
        let revision = session.editor().revision();
        let dragging = !self.canvas.read(cx).at_rest();
        let state = &self.places;
        if let Some((of, known)) = &state.known
            && (*of == revision || dragging)
            && known.closed == state.closed
        {
            return known.clone();
        }
        let document = session.document();
        let known = Rc::new(Known {
            rows: places::tree(document, &state.closed),
            words: places::from_words(document),
            closed: state.closed.clone(),
        });
        self.places.known = Some((revision, known.clone()));
        known
    }

    pub(super) fn places(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let document = self.session.read(cx).document().clone();
        let known = self.known_places(cx);
        let words = &known.words;
        let convert = (!words.is_empty()).then(|| {
            Button::new("words")
                .outline()
                .small()
                .label("Turn written locations into places")
                .tooltip(format!(
                    "{} say where they are only in words. The words stay as they are.",
                    words.subject()
                ))
                .on_click(cx.listener(|this, _, _, cx| this.turn_words_into_places(cx)))
        });
        if document.locations.is_empty() {
            let add = Button::new("add-site")
                .outline()
                .small()
                .icon(icon(Icon::Plus))
                .label("Add a site")
                .on_click(cx.listener(|this, _, _, cx| this.add_place(None, cx)));
            return nothing(
                Scene::NoMatches,
                "No places yet",
                "Add your sites, buildings, floors, rooms and rows, then say what stands in each. Ports, labels and schedules show the full path.",
                Some(div().flex().flex_wrap().gap_2().child(add).children(convert).into_any_element()),
                cx,
            );
        }
        if self.places.at.as_ref().is_none_or(|id| !document.locations.contains(id.as_str())) {
            self.places.at = document.locations.ids().next().cloned();
            self.places.deleting = false;
        }
        let at = self.places.at.clone();
        let chosen = at.as_ref().and_then(|id| document.locations.get(id.as_str()));
        let selected = self.session.read(cx).selected_devices().count();
        let inside = kind_name(&places::kind_inside(chosen.map(|l| &l.kind))).to_lowercase();
        let (into, put) = (at.clone(), at.clone());
        let header = bar(cx)
            .child(
                Button::new("add-site")
                    .outline()
                    .small()
                    .icon(icon(Icon::Plus))
                    .label("Add a site")
                    .on_click(cx.listener(|this, _, _, cx| this.add_place(None, cx))),
            )
            .child(
                Button::new("add-inside")
                    .outline()
                    .small()
                    .icon(icon(Icon::Plus))
                    .label(format!("Add a {inside} inside"))
                    .on_click(cx.listener(move |this, _, _, cx| this.add_place(into.clone(), cx))),
            )
            .child(
                Button::new("put-here")
                    .outline()
                    .small()
                    .label(match selected {
                        0 => "Put devices here".to_owned(),
                        1 => "Put the selected device here".to_owned(),
                        n => format!("Put {n} selected devices here"),
                    })
                    .tooltip("Select devices on the drawing first")
                    .disabled(selected == 0)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(place) = &put {
                            this.put_selected_in(place, cx);
                        }
                    })),
            )
            .child(div().flex_1())
            .children(convert);

        let theme = cx.theme();
        let (ring, muted, border) = (theme.ring, theme.muted_foreground, theme.border);
        let spark = Signal::of(cx).spark;
        let count = known.rows.len();
        let list = uniform_list(
            "place-rows",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let document = this.session.read(cx).document().clone();
                range
                    .filter_map(|i| {
                        Some(this.place_row(known.rows.get(i)?, &document, cx).into_any_element())
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.places.scroll)
        .flex_1()
        .min_h_0();
        let tree = div()
            .id("place-tree")
            .role(Role::Tree)
            .aria_label("Places")
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|el| el.border_color(ring))
            .on_key_down(cx.listener(Self::place_key))
            .child(list)
            .child(
                // Dropped here, a place goes to the top.
                div()
                    .id("place-top")
                    .flex_none()
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .px_3()
                    .text_xs()
                    .text_color(muted)
                    .child(
                        "Drag a place onto another, or here for the top. Alt and the arrow keys move it too.",
                    )
                    .drag_over::<Carried>(move |style, _, _, _| style.bg(spark.opacity(0.08)))
                    .on_drop(cx.listener(|this, carried: &Carried, _, cx| this.drop_on(carried, None, cx))),
            );
        let details = chosen.map(|place| self.place_details(place, &document, window, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div().flex_1().min_h_0().flex().child(tree).child(
                    div()
                        .id("place-details")
                        .w(px(340.))
                        .flex_none()
                        .h_full()
                        .overflow_y_scroll()
                        .border_l_1()
                        .border_color(border)
                        .children(details),
                ),
            )
            .into_any_element()
    }

    fn place_row(&self, row: &places::Row, document: &Document, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (hover, muted, spark) = (theme.table_hover, theme.muted_foreground, Signal::of(cx).spark);

        let place = document.locations.get(row.id.as_str());
        let (name, kind) = place
            .map_or_else(Default::default, |l| (SharedString::from(l.name.clone()), Some(l.kind.clone())));
        let glyph = kind.as_ref().map_or(Icon::Location, kind_icon);
        let code = place.and_then(|l| l.code.clone()).filter(|c| !c.trim().is_empty());
        let here = self.places.at.as_ref() == Some(&row.id);
        let closed = self.places.closed.contains(&row.id);
        let held: Vec<String> = [(row.racks, "rack"), (row.devices, "device")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, one)| format!("{n} {one}{}", if n == 1 { "" } else { "s" }))
            .collect();
        let (pick, fold, onto) = (row.id.clone(), row.id.clone(), row.id.clone());
        let carried = Carried::Place(row.id.clone(), name.clone());
        let selector = format!("place-{}", row.id);
        div()
            .id(ElementId::Name(selector.clone().into()))
            .debug_selector(move || selector)
            .role(Role::TreeItem)
            .aria_label(name.clone())
            .aria_level(row.depth + 1)
            .aria_selected(here)
            .when(row.has_places, |el| el.aria_expanded(!closed))
            .relative()
            .flex()
            .w_full()
            .items_center()
            .gap_1p5()
            .h(crate::settings::row(ROW, cx))
            .pl(px(8. + 18. * row.depth as f32))
            .pr_3()
            .cursor_pointer()
            .when(here, |el| {
                el.bg(hover).child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(spark))
            })
            .hover(|el| el.bg(hover))
            .child(if row.has_places {
                let glyph = if closed { Icon::ChevronRight } else { Icon::ChevronDown };
                div()
                    .id("fold")
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph).xsmall().text_color(muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if !this.places.closed.remove(&fold) {
                            this.places.closed.insert(fold.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                div().size(px(16.)).into_any_element()
            })
            .child(icon(glyph).small().text_color(muted))
            .child(div().min_w_0().truncate().text_sm().child(name))
            .children(code.map(|c| div().flex_none().font_family(MONO).text_xs().text_color(muted).child(c)))
            .child(
                div()
                    .ml_auto()
                    .flex_none()
                    .font_family(MONO)
                    .text_xs()
                    .text_color(muted)
                    .child(held.join(", ")),
            )
            .on_drag(carried, |carried, _, _, cx| {
                let name = carried.name().clone();
                cx.new(|_| Ghost(name))
            })
            .drag_over::<Carried>(move |style, _, _, _| style.bg(spark.opacity(0.14)))
            .on_drop(cx.listener(move |this, carried: &Carried, _, cx| {
                cx.stop_propagation();
                this.drop_on(carried, Some(&onto), cx);
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.places.at = Some(pick.clone());
                this.places.deleting = false;
                this.places.naming = event.click_count() == 2;
                cx.notify();
            }))
    }

    fn place_details(
        &mut self,
        place: &Location,
        document: &Document,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = place.id.clone();
        let ids = std::slice::from_ref(&id);
        let name = fields::field(&self.session, Field::PlaceName, ids, window, cx);
        if std::mem::take(&mut self.places.naming) {
            name.focus_handle(cx).focus(window, cx);
        }
        let code = fields::field(&self.session, Field::PlaceCode, ids, window, cx);
        let notes = fields::field(&self.session, Field::PlaceNotes, ids, window, cx);
        let edit = {
            let (session, id) = (self.session.clone(), id.clone());
            move |label: &'static str, cx: &mut App, change: &dyn Fn(&mut Document, &Id)| {
                session.update(cx, |session, cx| session.edit(label, cx, |d| change(d, &id)));
            }
        };
        let kinds =
            LocationKind::ALL.iter().map(|k| Pick::new(k.as_str().to_owned(), kind_name(k))).collect();
        let paint = edit.clone();
        let colours = [Pick::new("", "None")];
        let colours = colours.into_iter().chain(COLOURS.map(|(hex, name)| Pick::new(hex, name))).collect();
        let now = place.color.clone().unwrap_or_default().to_lowercase();
        let colour = choice("place-colour", "Colour", Some(now.into()), colours, cx, move |key, _, cx| {
            let colour = (!key.is_empty()).then(|| key.to_string());
            paint("Colour place", cx, &|d, id| {
                d.locations.update(id.as_str(), |l| l.color = colour.clone());
            });
        });
        let retype = edit.clone();
        let kind = choice(
            "place-kind",
            "Kind",
            Some(place.kind.as_str().to_owned().into()),
            kinds,
            cx,
            move |key, _, cx| {
                retype("Kind of place", cx, &|d, id| {
                    d.locations.update(id.as_str(), |l| l.kind = key.as_ref().into());
                })
            },
        );
        // Only where it can go, so that no choice is refused.
        let homes =
            places::paths(document).into_iter().filter(|(p, _)| places::can_go_in(document, &id, Some(p)));
        let homes = [Pick::new("", "Nothing, it is at the top")]
            .into_iter()
            .chain(homes.map(|(p, path)| Pick::new(p.to_string(), path)))
            .collect();
        let up = places::parent(document, &id).map(|p| p.to_string()).unwrap_or_default();
        let inside = choice("place-in", "Inside", Some(up.into()), homes, cx, move |key, _, cx| {
            let parent = (!key.is_empty()).then(|| Id::from(key.as_ref()));
            edit("Move place", cx, &|d, id| places::move_place(d, id, parent.as_ref(), None));
        });
        let muted = cx.theme().muted_foreground;
        let bad = Signal::of(cx).bad;
        let question =
            self.places.deleting.then(|| {
                let focus = self.places.question.get_or_insert_with(|| cx.focus_handle()).clone();
                div()
                    .id("delete-place")
                    .track_focus(&focus)
                    .role(Role::AlertDialog)
                    .aria_label(format!("Delete {}?", place.name))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2p5()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(bad.opacity(0.5))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "escape" => this.answer(false, window, cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                    }))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Delete {}?", place.name)),
                    )
                    .child(div().text_xs().child(places::what_deleting_does(document, &id)))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("delete-yes").danger().small().label("Delete").on_click(
                                    cx.listener(|this, _, window, cx| this.answer(true, window, cx)),
                                ),
                            )
                            .child(
                                Button::new("delete-no").outline().small().label("Keep it").on_click(
                                    cx.listener(|this, _, window, cx| this.answer(false, window, cx)),
                                ),
                            ),
                    )
            });
        let racks = document.racks.iter().filter(|r| r.location_id.as_ref() == Some(&id)).map(|r| {
            let name = SharedString::from(r.name.clone());
            (Icon::Rack, r.id.clone(), Carried::Rack(r.id.clone(), name))
        });
        let devices = document.devices.iter().filter(|d| d.location_id.as_ref() == Some(&id)).map(|d| {
            let name = SharedString::from(display_name(d).to_owned());
            (art(&d.device_type).icon(), d.id.clone(), Carried::Device(d.id.clone(), name))
        });
        let held: Vec<_> = racks.chain(devices).collect();
        let more = held.len().saturating_sub(LONGEST);
        let empty = held.is_empty();
        let (hover, ring) = (cx.theme().accent, cx.theme().ring);
        let held: Vec<AnyElement> = held
            .into_iter()
            .take(LONGEST)
            .map(|(glyph, thing, carried)| {
                let (name, out) = (carried.name().clone(), carried.clone());
                let is_rack = matches!(carried, Carried::Rack(..));
                let open = thing.clone();
                div()
                    .id(ElementId::Name(format!("held-{thing}").into()))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(format!("Show {name}"))
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(26.))
                    .px_1()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .hover(|el| el.bg(hover))
                    .focus_visible(|el| el.border_color(ring))
                    .child(icon(glyph).small().text_color(muted))
                    .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                    .child(
                        icon_button(
                            ElementId::Name(format!("out-{thing}").into()),
                            Icon::Close,
                            "Take it out of this place",
                        )
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.drop_on(&out, None, cx);
                        })),
                    )
                    .on_drag(carried, |carried, _, _, cx| {
                        let name = carried.name().clone();
                        cx.new(|_| Ghost(name))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_rack {
                            this.open_rack(open.clone(), cx)
                        } else {
                            this.reveal(vec![open.clone()], cx)
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        // Racks that stand somewhere else, or nowhere, to bring here.
        let others = document.racks.iter().filter(|r| r.location_id.as_ref() != Some(&id));
        let others: Vec<Pick> = others
            .map(|r| match &r.location_id {
                Some(at) => {
                    Pick::new(r.id.to_string(), format!("{} (now in {})", r.name, places::path(document, at)))
                }
                None => Pick::new(r.id.to_string(), r.name.clone()),
            })
            .collect();
        let bring = (!others.is_empty()).then(|| {
            let (session, id) = (self.session.clone(), id.clone());
            let picks = [Pick::new("", "Choose a rack")].into_iter().chain(others).collect();
            choice("bring-rack", "Bring a rack here", Some("".into()), picks, cx, move |key, _, cx| {
                session.update(cx, |session, cx| {
                    session.edit("Move rack", cx, |d| {
                        nexmap_rack::areas::set_place(d, key.as_ref(), Some(&id));
                    })
                });
            })
        });
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .p_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(MONO)
                            .text_xs()
                            .text_color(muted)
                            .child(places::path(document, &id)),
                    )
                    .child(
                        icon_button("ask-delete", Icon::Trash, "Delete this place")
                            .xsmall()
                            .on_click(cx.listener(|this, _, window, cx| this.ask_to_delete(window, cx))),
                    ),
            )
            .children(question)
            .child(div().flex().items_start().gap_2().child(name).child(div().w(px(110.)).flex_none().child(code)))
            .child(div().flex().gap_2().child(kind).child(inside).child(colour))
            .child(eyebrow("Here", cx))
            .when(empty, |el| {
                el.child(div().text_xs().text_color(muted).child(
                    "Nothing yet. Select devices on the drawing and put them here, or choose the place in the inspector.",
                ))
            })
            .child(div().flex().flex_col().children(held))
            .when(more > 0, |el| {
                el.child(div().text_xs().text_color(muted).child(format!("And {more} more.")))
            })
            .children(bring)
            .child(notes)
    }
}
