//! Finding what stands somewhere, over all floors: what is typed, the list that answers, and the
//! way there.

use std::rc::Rc;

use gpui_kit::{
    component::{ActiveTheme as _, input::InputState},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_ground::{
    find::{self, Found, Target},
    placing,
};
use nexmap_model::{Id, Rect, SpotKind, SpotThing};
use nexmap_plan::text::plural;

use super::{
    shelf::{ROW, WIDE},
    stage::Eye,
    view::{Floors, Line, Tool},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor,
    home::pieces::tip,
    motion::{self, Beat, Motion, Run},
    theme::Signal,
    ui::Tone,
};

/// The view on its way from one place to another.
pub(super) struct Flight {
    from: Eye,
    to: Eye,
    run: Run,
    /// How it was left at the last frame. Whoever moves the drawing meanwhile ends it.
    was: Eye,
}

impl Floors {
    pub(super) fn is_finding(&self, cx: &App) -> bool {
        !self.find.read(cx).value().trim().is_empty()
    }

    /// Goes to the field, with what is written there ready to be typed over.
    pub(super) fn begin_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.library_open = Some(true);
        if f32::from(window.viewport_size().width) < super::screen::ROOMY {
            self.panel_open = Some(false);
        }
        self.find.update(cx, |input: &mut InputState, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    /// Works out what the list has: what waits to be placed, or all that answers what is typed.
    pub(super) fn sift(&mut self, cx: &App) {
        let typed = self.find.read(cx).value().trim().to_lowercase();
        // The order stays as it was while somebody goes from one answer to the next, though that
        // may open another floor.
        let same = self.asked.as_ref().is_some_and(|(asked, _)| *asked == typed);
        if !same {
            self.asked = Some((typed.clone(), self.plan.clone()));
        }
        let from = self.asked.as_ref().and_then(|(_, plan)| plan.clone());
        let words: Vec<&str> = typed.split_whitespace().collect();
        self.found = Rc::new(find::find(&self.doc, &typed, from.as_ref()));
        let answers = |what: &SpotThing| {
            self.found
                .iter()
                .any(|f| f.at.is_none() && matches!(&f.target, Target::Thing(own) if own.is(what)))
        };
        let fits = |w: &placing::Waiting| {
            let all = format!("{} {} {} {}", w.name, w.kind, w.reason, w.path).to_lowercase();
            words.iter().all(|word| all.contains(word)) || answers(&w.what)
        };
        let shown: Vec<usize> =
            self.waiting.iter().enumerate().filter(|(_, w)| fits(w)).map(|(i, _)| i).collect();
        let mut lines: Vec<Line> = Vec::new();
        if !typed.is_empty() {
            let placed: Vec<Line> =
                (0..self.found.len()).filter(|i| self.found[*i].at.is_some()).map(Line::Found).collect();
            if !placed.is_empty() {
                lines.push(Line::OnFloors(placed.len()));
                lines.extend(placed);
            }
            let is_shown = |f: &Found| match &f.target {
                Target::Thing(what) => {
                    shown.iter().any(|i| self.waiting[*i].what.is(what) && self.waiting[*i].name == f.name)
                }
                _ => false,
            };
            let others = (0..self.found.len())
                .filter(|i| self.found[*i].at.is_none() && !is_shown(&self.found[*i]))
                .map(Line::Found);
            let others: Vec<Line> = others.collect();
            if !shown.is_empty() || !others.is_empty() {
                lines.push(Line::NotPlaced(shown.len() + others.len()));
            }
            lines.extend(shown.iter().map(|i| Line::Thing(*i)));
            lines.extend(others);
        } else {
            lines.extend(shown.iter().map(|i| Line::Thing(*i)));
            if let Some(at) = shown.iter().position(|i| self.waiting[*i].nowhere) {
                lines.insert(at, Line::Nowhere);
            }
        }
        self.lines = Rc::new(lines);
        self.shown = Rc::new(shown);
        // The first that can be taken, or still the one that was.
        if !same || !matches!(self.lines.get(self.found_at), Some(Line::Thing(_) | Line::Found(_))) {
            self.found_at = self.next_line(None, true).unwrap_or(0);
        }
    }

    fn next_line(&self, from: Option<usize>, down: bool) -> Option<usize> {
        let takes = |i: &usize| matches!(self.lines.get(*i), Some(Line::Thing(_) | Line::Found(_)));
        match from {
            None => (0..self.lines.len()).find(takes),
            Some(at) if down => (at + 1..self.lines.len()).find(takes),
            Some(at) => (0..at).rev().find(takes),
        }
    }

    /// Up and down in the list while the keyboard is in the field over it.
    pub(super) fn finding_step(&mut self, down: bool, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.find.focus_handle(cx).is_focused(window) || !self.is_finding(cx) {
            return false;
        }
        if let Some(at) = self.next_line(Some(self.found_at), down) {
            self.found_at = at;
            // With its heading, where it is the first.
            let to = if at == 1 { 0 } else { at };
            self.list_scroll.scroll_to_item(to, ScrollStrategy::Nearest);
            cx.notify();
        }
        true
    }

    /// Enter in the field: goes to what is chosen there, or takes up what is not placed yet.
    pub(super) fn take_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.lines.get(self.found_at).copied() {
            Some(Line::Thing(i)) => {
                if let Some(what) = self.waiting.get(i).map(|w| w.what.clone()) {
                    self.take_up(what, window, cx);
                }
            }
            Some(Line::Found(i)) => {
                if let Some(found) = self.found.get(i).cloned() {
                    self.go_there(&found.target, &found.name, window, cx);
                }
            }
            _ => {}
        }
    }

    /// Shows where something is, on whichever floor. What is on none is offered to be put on one.
    pub fn reveal(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh(cx);
        let name = match target {
            Target::Thing(what) => placing::name(&self.doc, what),
            Target::Room(id) | Target::Floor(id) | Target::Person(id) => {
                self.doc.locations.get(id.as_str()).map(|l| l.name.clone()).unwrap_or_default()
            }
        };
        self.focus.focus(window, cx);
        self.go_there(target, &name, window, cx);
    }

    fn go_there(&mut self, target: &Target, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_what_is_under_way();
        match target {
            Target::Floor(plan) => {
                self.show_floor(plan, cx);
                self.fit(cx);
            }
            Target::Room(room) => {
                let own = |o: &&nexmap_model::RoomOutline| {
                    o.location_id.as_ref() == Some(room)
                        && self.doc.floor_plans.contains(o.floor_plan_id.as_str())
                };
                // A part of it on the floor that is open is nearer than another.
                let all = || self.doc.room_outlines.iter().filter(own);
                let here = all().find(|o| Some(&o.floor_plan_id) == self.plan.as_ref());
                let Some(outline) = here.or_else(|| all().next()) else {
                    return self.say(
                        format!("{name} is not drawn on a floor yet. Press R to draw it."),
                        Tone::Info,
                        cx,
                    );
                };
                let (id, plan, area) = (outline.id.clone(), outline.floor_plan_id.clone(), outline.bounds());
                self.show_floor(&plan, cx);
                self.choose_room(Some(id), cx);
                if let Some(area) = area {
                    self.fly_to(area, cx);
                }
            }
            Target::Person(_) => {
                self.say(format!("{name} is not at a device or in a room yet."), Tone::Info, cx);
            }
            Target::Thing(what) => self.go_to_thing(what, name, window, cx),
        }
    }

    fn go_to_thing(&mut self, what: &SpotThing, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let device = self.doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device);
        let in_rack = device.and_then(|d| Some((self.doc.rack_of(d)?.id.clone(), d.ru)));
        let rack = in_rack.map(|(id, unit)| {
            let rack = SpotThing::rack(id);
            (placing::name(&self.doc, &rack), rack, unit)
        });
        let Some(place) = placing::whereabouts(&self.doc, what) else {
            // Its rack is what one puts on a floor.
            let (thing, said) = match rack {
                Some((rack, thing, _)) => {
                    (thing, format!("{name} is in {rack}, which is not on a floor yet."))
                }
                None => (what.clone(), format!("{name} is not on a floor yet.")),
            };
            if self.open_plan().is_none() {
                return self.say(format!("{said} Add a floor plan first."), Tone::Info, cx);
            }
            self.take_up(thing, window, cx);
            return self.say(format!("{said} Click where it stands, or press Esc."), Tone::Info, cx);
        };
        self.show_floor(&place.plan, cx);
        self.choose(vec![place.spot], cx);
        if let Some((rack, _, unit)) = rack {
            let unit = unit.map(|u| format!(", at unit {u}")).unwrap_or_default();
            self.say(format!("{name} is in {rack}{unit}."), Tone::Info, cx);
        }
        // With its room, or else what is some steps round it.
        let room = self.doc.outline_at(&place.plan, place.at).and_then(|o| o.bounds());
        let body = self.body(what);
        let round = Rect {
            x: place.at.x - body * 8.,
            y: place.at.y - body * 6.,
            width: body * 16.,
            height: body * 12.,
        };
        // A hall is too large to see one thing in it.
        let area = room.filter(|r| r.width.max(r.height) < body * 40.).unwrap_or(round);
        self.fly_to(area, cx);
    }

    /// Puts away what the way there would be over.
    fn leave_what_is_under_way(&mut self) {
        (self.hand, self.naming, self.popup) = (None, None, None);
        if self.tool != Tool::Select {
            self.tool = Tool::Select;
        }
        self.drop_draft();
    }

    // ---- the way there --------------------------------------------------------------

    /// Shows a part of the floor, and lets one see the way to it.
    pub(super) fn fly_to(&mut self, area: Rect, cx: &mut Context<Self>) {
        if self.size.0 < 1. {
            // It has not been on screen yet, so nobody knows how much of it fits.
            (self.seek, self.fits) = (Some(area), false);
            return cx.notify();
        }
        // From all of a floor that was just opened.
        let from = if self.fits { self.fitted() } else { self.eye };
        self.go_to(area, cx);
        if Motion::of(cx).moves() {
            let (to, run) = (self.eye, Run::new(Beat::Camera, cx.background_executor().now()));
            self.eye = from;
            self.flight = Some(Flight { from, to, run, was: from });
        }
        audio::play(Sound::Select, cx);
    }

    /// Goes on by one frame.
    pub(super) fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(area) = self.seek.take() {
            self.go_to(area, cx);
        }
        let Some(flight) = &mut self.flight else { return };
        let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
        if flight.was != self.eye || self.fits {
            self.flight = None;
            return;
        }
        if flight.run.is_over(now, motion) {
            self.eye = flight.to;
            self.flight = None;
            return;
        }
        let way = flight.run.way(now, motion);
        let (from, to) = (flight.from, flight.to);
        let scale = from.scale * (to.scale / from.scale).powf(f64::from(way));
        let at = (motion::between(from.at.0, to.at.0, way), motion::between(from.at.1, to.at.1, way));
        self.eye = Eye { scale, at };
        flight.was = self.eye;
        motion::go_on(window);
    }

    // ---- the list -------------------------------------------------------------------

    pub(super) fn picture_of(&self, what: &SpotThing, window: &mut Window, cx: &mut App) -> Div {
        let place = div().size(px(26.)).flex_none().flex().items_center().justify_center();
        let look = self.doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device);
        match look.map(editor::look) {
            Some(look) => {
                let image = self.sprites.borrow_mut().get(look, 26., window, cx);
                place.children(image.map(|i| img(i).size_full()))
            }
            None => place.child(icon(Icon::Rack).size(px(18.))),
        }
    }

    pub(super) fn found_row(
        &mut self,
        line: usize,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let found = self.found.get(at)?.clone();
        let glyph = |glyph: Icon| {
            let place = div().size(px(26.)).flex_none().flex().items_center().justify_center();
            place.child(icon(glyph).size(px(16.)))
        };
        let person = !found.about.is_empty() && found.about.starts_with("At ");
        let picture = match &found.target {
            _ if person => glyph(Icon::People),
            Target::Thing(what) => self.picture_of(what, window, cx),
            Target::Room(_) if found.about.starts_with("Person") => glyph(Icon::People),
            Target::Room(_) => glyph(Icon::Shape),
            Target::Floor(_) => glyph(Icon::Layers),
            Target::Person(_) => glyph(Icon::People),
        };
        let theme = cx.theme();
        let (hover, ring, muted, spark) =
            (theme.accent, theme.ring, theme.muted_foreground, Signal::of(cx).spark);
        let chosen = self.found_at == line;
        let selector = match &found.target {
            Target::Thing(what) => what.id.to_string(),
            Target::Room(id) | Target::Floor(id) | Target::Person(id) => id.to_string(),
        };
        let (name, about) = (SharedString::from(found.name.clone()), SharedString::from(found.about.clone()));
        Some(
            div()
                .id(SharedString::from(format!("found-{line}")))
                .debug_selector(move || format!("found-{selector}"))
                .role(Role::ListItem)
                .aria_label(format!("{name}. {about}"))
                .aria_selected(chosen)
                .tab_index(0)
                .h(px(ROW))
                .w(px(WIDE - 15.))
                .flex()
                .items_center()
                .gap_2()
                .px_1p5()
                .rounded(px(4.))
                .border_1()
                .border_color(if chosen { spark.opacity(0.6) } else { transparent_black() })
                .when(chosen, |el| el.bg(spark.opacity(0.08)))
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .focus_visible(move |el| el.border_color(ring))
                .tooltip(tip(format!("{name}. {about}")))
                .child(picture)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().line_height(px(17.)).truncate().child(name))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .line_height(px(14.))
                                .text_color(muted)
                                .truncate()
                                .child(about),
                        ),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.found_at = line;
                    this.go_there(&found.target, &found.name, window, cx);
                }))
                .into_any_element(),
        )
    }

    /// How many answer, for the screen reader and under the field.
    pub(super) fn counted(&self) -> Option<String> {
        let of = |line: &Line| match line {
            Line::OnFloors(n) | Line::NotPlaced(n) => *n,
            _ => 0,
        };
        let n: usize = self.lines.iter().map(of).sum();
        (n > 0).then(|| if n >= find::MOST_FOUND { format!("The first {n}") } else { plural(n, "answer") })
    }

    /// What answers what is typed, for tests: the names in the order of the list.
    pub fn answers(&self) -> Vec<(String, bool)> {
        let of = |line: &Line| match line {
            Line::Found(i) => self.found.get(*i).map(|f| (f.name.clone(), f.at.is_some())),
            Line::Thing(i) => self.waiting.get(*i).map(|w| (w.name.clone(), false)),
            _ => None,
        };
        self.lines.iter().filter_map(of).collect()
    }

    pub fn is_on_its_way(&self) -> bool {
        self.flight.is_some()
    }

    /// Where it is looked at from, and that after a flight.
    pub fn shows(&self, spot: &Id) -> bool {
        let eye = self.flight.as_ref().map_or(self.eye, |f| f.to);
        self.spot(spot).is_some_and(|s| {
            let (x, y) = eye.over(s.at());
            (0. ..f64::from(self.size.0)).contains(&x) && (0. ..f64::from(self.size.1)).contains(&y)
        })
    }
}
