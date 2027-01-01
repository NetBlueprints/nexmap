//! Lengths and labels for many cables at once. Everything is shown first, and what somebody typed
//! is named and stays unless it is ticked.

use std::{collections::HashSet, ops::Range, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_model::{Id, PortRef};
use nexmap_rack::{
    Fleet, areas,
    cabling::{estimate_anew, estimates},
    numbering::{self, Numbered, Part, Pattern, PatternError, ideas, label_of, number},
};

use super::{
    bits::{fact, key, row, section},
    dialogs::Dialog,
    view::RackDesigner,
};
use crate::{
    audio::{self, Sound},
    theme::MONO,
    ui::{Held, Tone, eyebrow},
};

const ROW: f32 = 28.;
/// What is held to add one more.
const HOLD: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
/// The most cables listed by name among the details.
const LONGEST: usize = 200;

pub struct ManyForm {
    cables: Vec<Id>,
    /// Those that are to change, if they can.
    on: HashSet<Id>,
    what: What,
    rows: Rc<Vec<Row>>,
    scroll: UniformListScrollHandle,
}

enum What {
    Lengths,
    Labels {
        input: Entity<InputState>,
        shown: Held,
        pattern: Result<Pattern, PatternError>,
        /// Patterns to start from, each with what the first cable would get.
        ideas: Vec<(String, String)>,
        _events: Subscription,
    },
}

/// One cable, and what would become of it.
struct Row {
    cable: Id,
    ends: SharedString,
    now: SharedString,
    new: SharedString,
    remark: Option<(Tone, SharedString)>,
    /// Whether somebody has said what is there.
    held: bool,
    /// Whether it could change.
    may: bool,
    changes: bool,
    double: bool,
}

fn cables(count: usize) -> String {
    if count == 1 { "1 cable".into() } else { format!("{count} cables") }
}

impl RackDesigner {
    /// The cables that are chosen, the last one first.
    pub fn chosen_cables(&self) -> Vec<Id> {
        self.cable.iter().chain(self.cable.as_ref().map_or(&[][..], |_| &self.beside)).cloned().collect()
    }

    pub(super) fn is_chosen(&self, cable: &Id) -> bool {
        self.cable.as_ref().is_some_and(|own| own == cable || self.beside.contains(cable))
    }

    /// Adds a cable to those that are chosen, or takes it out.
    pub fn toggle_cable(&mut self, cable: Id, cx: &mut Context<Self>) {
        let mut chosen = self.chosen_cables();
        match chosen.iter().position(|own| *own == cable) {
            Some(at) => drop(chosen.remove(at)),
            None => chosen.insert(0, cable),
        }
        self.choose_cables(chosen, cx);
    }

    /// Chooses every line of the open list from the cable that was chosen last to this one.
    pub(super) fn choose_cables_to(&mut self, cable: Id, cx: &mut Context<Self>) {
        let listed = self.listed_cables();
        let at = |id: &Id| listed.iter().position(|own| own == id);
        let (Some(to), Some(from)) = (at(&cable), self.cable.as_ref().and_then(at)) else {
            return self.toggle_cable(cable, cx);
        };
        // The one it began with stays the last one, so that the next press measures from there too.
        let mut chosen = vec![listed[from].clone()];
        chosen.extend(listed[from.min(to)..=from.max(to)].iter().filter(|id| **id != listed[from]).cloned());
        self.choose_cables(chosen, cx);
    }

    pub fn choose_cables(&mut self, chosen: Vec<Id>, cx: &mut Context<Self>) {
        let mut chosen = chosen.into_iter();
        match chosen.next() {
            None => self.clear_selection(cx),
            Some(first) => {
                self.choose_cable(first, cx);
                self.beside = chosen.collect();
                if !self.beside.is_empty() {
                    self.unfollow(cx);
                }
            }
        }
    }

    fn listed_cables(&self) -> Vec<Id> {
        self.table.iter().filter(|t| t.is_cables()).flat_map(|t| t.cables()).collect()
    }

    /// The cables to change together: several that are chosen, or else those in the open list, or
    /// else all that the lists cover. In the order of the list.
    fn many(&self) -> Vec<Id> {
        let chosen = if self.beside.is_empty() { Vec::new() } else { self.chosen_cables() };
        let mut all = self.listed_cables();
        if all.is_empty() || chosen.iter().any(|id| !all.contains(id)) {
            let rows = nexmap_rack::schedules::cable_rows(self.document(), self.scope().scope(), self.unit);
            all = match chosen.is_empty() {
                true => rows.into_iter().map(|r| r.cable).collect(),
                false => self.document().rack_cables.ids().cloned().collect(),
            };
        }
        if !chosen.is_empty() {
            all.retain(|id| chosen.contains(id));
        }
        all
    }

    /// The button over a list of cables, for all of them or for those that are chosen.
    pub(super) fn many_button(&self, all: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chosen = self.chosen_cables().len();
        let this = cx.entity().downgrade();
        Button::new("rack-many")
            .debug_selector(|| "rack-many".into())
            .outline()
            .small()
            .label(if chosen > 1 { format!("Change these {chosen}") } else { format!("Change all {all}") })
            .dropdown_caret(true)
            .disabled(all == 0)
            .tooltip(format!(
                "Lengths and labels for many cables. {HOLD} and Shift choose several in the list"
            ))
            .dropdown_menu(move |menu, _, _| {
                type Open = fn(&mut RackDesigner, &mut Window, &mut Context<RackDesigner>);
                let ways: [(&str, Open); 2] = [
                    ("Estimate the lengths anew\u{2026}", RackDesigner::open_lengths),
                    ("Number them\u{2026}", RackDesigner::open_numbers),
                ];
                ways.into_iter().fold(menu, |menu, (name, open)| {
                    let this = this.clone();
                    menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
                        let _ = this.update(cx, |this, cx| open(this, window, cx));
                    }))
                })
            })
    }

    pub(super) fn render_many_bar(&self, all: usize, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(42.))
            .px_3()
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(self.many_button(all, cx))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(format!("{HOLD} and Shift choose several cables in the list.")),
            )
    }

    /// Shows what NexMap would say of the lengths of many cables.
    pub fn open_lengths(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cables) = self.some_cables(cx) else { return };
        let found = estimates(self.document(), &cables, self.unit);
        let on = found.into_iter().filter(|e| e.typed == Some(false)).map(|e| e.cable).collect();
        self.open_many(cables, on, What::Lengths, window, cx);
    }

    /// Shows what many cables would be called by a pattern.
    pub fn open_numbers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cables) = self.some_cables(cx) else { return };
        let document = self.document();
        let bare = |id: &&Id| document.rack_cables.get(id.as_str()).is_some_and(|c| label_of(c).is_none());
        let on: HashSet<Id> = cables.iter().filter(bare).cloned().collect();
        let mut shown: Vec<(String, String)> = Vec::new();
        let mut seen: Vec<Vec<Numbered>> = Vec::new();
        for idea in ideas(document, &cables) {
            let all = Pattern::read(&idea).map(|p| number(document, &cables, &p)).unwrap_or_default();
            // Two ways to write the same labels are one idea.
            if !seen.contains(&all) {
                shown.push((idea, all.iter().find_map(|n| n.new.clone().ok()).unwrap_or_default()));
                seen.push(all);
            }
        }
        let first = shown.first().map_or(String::new(), |(idea, _)| idea.clone());
        let pattern = Pattern::read(&first);
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder("Such as {panel}-{port}").default_value(first));
        let events = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let text = input.read(cx).value();
                this.read_pattern(&text, cx);
            }
        });
        let shown_first = Held::in_field(&input, cx);
        let what =
            What::Labels { input: input.clone(), shown: shown_first, pattern, ideas: shown, _events: events };
        self.open_many(cables, on, what, window, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn some_cables(&mut self, cx: &mut Context<Self>) -> Option<Vec<Id>> {
        let cables = self.many();
        if cables.is_empty() {
            self.refuse("There are no cables here yet. Drag from one port to another to add one.", cx);
            return None;
        }
        Some(cables)
    }

    fn open_many(
        &mut self,
        cables: Vec<Id>,
        on: HashSet<Id>,
        what: What,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = ManyForm { cables, on, what, rows: Rc::default(), scroll: UniformListScrollHandle::new() };
        self.open_dialog(Dialog::Many(form), window, cx);
        self.look_at_many(cx);
    }

    fn read_pattern(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(Dialog::Many(ManyForm { what: What::Labels { pattern, .. }, .. })) = &mut self.dialog {
            *pattern = Pattern::read(text);
            self.look_at_many(cx);
        }
    }

    /// Takes a pattern for the one in the field. Used by tests and pictures too.
    pub fn put_pattern(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Many(ManyForm { what: What::Labels { input, .. }, .. })) = &self.dialog {
            let input = input.clone();
            input.update(cx, |input, cx| {
                input.set_value(text.to_owned(), window, cx);
                input.focus(window, cx);
            });
            self.read_pattern(text, cx);
        }
    }

    /// Ticks all those that somebody has said something of, or none.
    pub fn tick_held(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(Dialog::Many(form)) = &mut self.dialog {
            for row in form.rows.iter().filter(|r| r.held) {
                if on {
                    form.on.insert(row.cable.clone())
                } else {
                    form.on.remove(&row.cable)
                };
            }
            self.look_at_many(cx);
        }
    }

    pub fn tick_cable(&mut self, cable: &Id, on: bool, cx: &mut Context<Self>) {
        if let Some(Dialog::Many(form)) = &mut self.dialog {
            if on {
                form.on.insert(cable.clone())
            } else {
                form.on.remove(cable)
            };
            self.look_at_many(cx);
        }
    }

    /// Works out what every cable in the open window would get.
    fn look_at_many(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Many(form)) = &self.dialog else { return };
        let rows = match &form.what {
            What::Lengths => self.length_rows(form),
            What::Labels { pattern, .. } => self.label_rows(form, pattern.as_ref().ok()),
        };
        if let Some(Dialog::Many(form)) = &mut self.dialog {
            form.rows = Rc::new(rows);
        }
        cx.notify();
    }

    fn cable_ends(&self, cable: &Id) -> SharedString {
        let name = |at: &PortRef| {
            let (device, port) = self.port_name(at);
            format!("{device} {port}")
        };
        let cable = self.document().rack_cables.get(cable.as_str());
        cable.map_or(String::new(), |c| format!("{} to {}", name(&c.a_end), name(&c.b_end))).into()
    }

    fn length_rows(&self, form: &ManyForm) -> Vec<Row> {
        let document = self.document();
        let fleet = Fleet::new(document);
        let words = |feet: Option<f64>| feet.map_or("–".into(), |feet| self.unit.text(feet).into());
        let rows = estimates(document, &form.cables, self.unit).into_iter().map(|e| {
            let changes = e.changes();
            let is_between =
                document.rack_cables.get(e.cable.as_str()).is_some_and(|c| areas::is_between(&fleet, c));
            let remark = match (e.new, e.typed) {
                (None, _) if is_between => Some((Tone::Neutral, "Between rooms, so measure it")),
                (None, _) => Some((Tone::Neutral, "Not in a rack, so not known")),
                _ if !changes => Some((Tone::Good, "Right already")),
                (_, Some(true)) => Some((Tone::Warning, "Somebody typed this")),
                (_, None) => Some((Tone::Warning, "Perhaps typed")),
                _ => None,
            };
            Row {
                ends: self.cable_ends(&e.cable),
                now: words(e.now),
                new: words(e.new),
                remark: remark.map(|(tone, words)| (tone, words.into())),
                held: changes && e.typed != Some(false),
                may: changes,
                changes: changes && form.on.contains(&e.cable),
                double: false,
                cable: e.cable,
            }
        });
        let mut rows: Vec<Row> = rows.collect();
        // What somebody typed is seen first, and what stays anyway last.
        rows.sort_by_key(|r| (!r.held, !r.may));
        rows
    }

    fn label_rows(&self, form: &ManyForm, pattern: Option<&Pattern>) -> Vec<Row> {
        let document = self.document();
        let on: Vec<Id> = form.cables.iter().filter(|id| form.on.contains(*id)).cloned().collect();
        let mut found = pattern.map(|p| number(document, &on, p)).unwrap_or_default().into_iter().peekable();
        let cables = form.cables.iter().filter_map(|id| document.rack_cables.get(id.as_str()));
        cables
            .map(|cable| {
                let now = label_of(cable);
                let ours: Option<Numbered> = found.next_if(|n| n.cable == cable.id);
                let new = ours.as_ref().map(|n| n.new.clone());
                let double = ours.is_some_and(|n| n.double);
                let is_same = matches!(&new, Some(Ok(new)) if Some(new.as_str()) == now);
                let remark = match &new {
                    Some(Err(why)) => Some((Tone::Neutral, format!("Stays: {why}"))),
                    _ if double => Some((Tone::Warning, "Twice".to_owned())),
                    _ if is_same => Some((Tone::Good, "Has it already".to_owned())),
                    None if now.is_some() => Some((Tone::Neutral, "Keeps its label".to_owned())),
                    _ => None,
                };
                let word = |word: Option<&str>| SharedString::from(word.unwrap_or("–").to_owned());
                Row {
                    cable: cable.id.clone(),
                    ends: self.cable_ends(&cable.id),
                    now: word(now),
                    new: word(new.as_ref().and_then(|n| n.as_deref().ok())),
                    remark: remark.map(|(tone, words)| (tone, words.into())),
                    held: now.is_some(),
                    may: !matches!(new, Some(Err(_))),
                    changes: matches!(new, Some(Ok(_))) && !is_same,
                    double,
                }
            })
            .collect()
    }

    /// The lines of the open window, as a screen reader says them. Used by tests.
    pub fn many_words(&self) -> Vec<String> {
        let Some(Dialog::Many(form)) = &self.dialog else { return Vec::new() };
        let words = |row: &Row| {
            let remark = row.remark.as_ref().map_or(String::new(), |(_, words)| format!(" ({words})"));
            format!("{}: {}, {}{remark}", row.ends, row.now, row.new)
        };
        form.rows.iter().map(words).collect()
    }

    /// Writes what the open window shows, in one step.
    pub fn write_many(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changes = |form: &ManyForm| form.rows.iter().any(|r| r.changes);
        if !matches!(&self.dialog, Some(Dialog::Many(form)) if changes(form)) {
            return;
        }
        let Some(Dialog::Many(form)) = self.dialog.take() else { return };
        self.focus.focus(window, cx);
        let (unit, mut count) = (self.unit, 0);
        let on: Vec<Id> = form.cables.iter().filter(|id| form.on.contains(*id)).cloned().collect();
        let kept = form.rows.iter().filter(|r| r.held && !form.on.contains(&r.cable)).count();
        let (done, words, kept) = match form.what {
            What::Lengths => {
                let done = self.edit("Estimate lengths anew", cx, |d| count = estimate_anew(d, &on, unit));
                let kept = match kept {
                    0 => String::new(),
                    1 => " The one that somebody typed stays.".into(),
                    n => format!(" The {n} that somebody typed stay."),
                };
                (done, if count == 1 { "1 length".into() } else { format!("{count} lengths") }, kept)
            }
            What::Labels { input, shown, ideas, pattern, .. } => {
                let Ok(pattern) = pattern else { return };
                // The first idea is the one that is stored, where one is.
                let scheme = match (shown.typed(&input, cx), ideas.into_iter().next()) {
                    (None, Some((first, _))) => first,
                    _ => input.read(cx).value().trim().to_owned(),
                };
                let done = self.edit("Number cables", cx, |d| {
                    count = numbering::write(d, &on, &pattern);
                    d.project.label_scheme = Some(scheme);
                });
                let kept = match kept {
                    0 => String::new(),
                    1 => " 1 keeps the label it had.".into(),
                    n => format!(" {n} keep the label they had."),
                };
                (done, cables(count), kept)
            }
        };
        if done {
            audio::play(Sound::Success, cx);
            self.edited(cx);
            let verb = if words.contains("length") { "Estimated" } else { "Numbered" };
            self.say_done(format!("{verb} {words}.{kept}"), cx);
        }
    }

    pub(super) fn many_title(form: &ManyForm) -> (&'static str, String) {
        let count = cables(form.cables.len());
        match form.what {
            What::Lengths => (
                "Estimate the lengths anew",
                format!("{count}, from where the ports are now. Nothing changes before you say so."),
            ),
            What::Labels { .. } => (
                "Number the cables",
                format!("{count}, by a pattern that you choose. Nothing changes before you say so."),
            ),
        }
    }

    pub(super) fn many_action(form: &ManyForm, cx: &mut Context<Self>) -> Button {
        let count = form.rows.iter().filter(|r| r.changes).count();
        let what = match (&form.what, count) {
            (What::Lengths, 1) => "length",
            (What::Lengths, _) => "lengths",
            (_, 1) => "label",
            _ => "labels",
        };
        Button::new("rack-write-many")
            .debug_selector(|| "rack-write-many".into())
            .primary()
            .label(if count == 0 { "Nothing to write".into() } else { format!("Write {count} {what}") })
            .disabled(count == 0)
            .on_click(cx.listener(|this, _, window, cx| this.write_many(window, cx)))
    }

    pub(super) fn render_many(&self, form: &ManyForm, tall: f32, cx: &mut Context<Self>) -> Div {
        let held: Vec<&Row> = form.rows.iter().filter(|r| r.held && r.may).collect();
        let ticked = held.iter().filter(|r| form.on.contains(&r.cable)).count();
        let all = form.rows.len();
        let has = |words: &str| {
            form.rows.iter().filter(|r| r.remark.as_ref().is_some_and(|(_, w)| w.starts_with(words))).count()
        };
        let (held_words, stays) = match form.what {
            What::Lengths => {
                let unsure = has("Perhaps") > 0;
                let words = match (held.len(), unsure) {
                    (1, false) => "Also the length that somebody typed".to_owned(),
                    (n, false) => format!("Also the {n} lengths that somebody typed"),
                    (1, true) => "Also the length that somebody may have typed".to_owned(),
                    (n, true) => format!("Also the {n} lengths that somebody typed, or may have typed"),
                };
                (words, has("Right"))
            }
            What::Labels { .. } => (
                match held.len() {
                    1 => "Also the cable that has a label".to_owned(),
                    n => format!("Also the {n} cables that have a label"),
                },
                0,
            ),
        };
        let switch = (!held.is_empty()).then(|| {
            Checkbox::new("rack-many-held")
                .debug_selector(|| "rack-many-held".into())
                .checked(ticked == held.len())
                .label(held_words)
                .on_change(cx.listener(|this, on: &bool, _, cx| this.tick_held(*on, cx)))
        });
        let muted = cx.theme().muted_foreground;
        let right = (stays > 0).then(|| {
            let words =
                if stays == 1 { "1 is right already.".into() } else { format!("{stays} are right already.") };
            div().text_xs().text_color(muted).child(words)
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .children(self.render_pattern(form, cx))
            .when(switch.is_some() || right.is_some(), |el| {
                el.child(div().flex().flex_wrap().items_center().gap_4().children(switch).children(right))
            })
            .child(self.many_list(form, (all as f32 * ROW).min(tall), cx))
    }

    /// The pattern, what it can be made of, and what is wrong with it.
    fn render_pattern(&self, form: &ManyForm, cx: &mut Context<Self>) -> Option<Div> {
        let What::Labels { input, pattern, ideas, .. } = &form.what else { return None };
        let muted = cx.theme().muted_foreground;
        let now = input.read(cx).value();
        let chip = |id: ElementId, name: String| Button::new(id).outline().xsmall().label(name);
        let said = match pattern {
            Err(why) => Some((Tone::Warning, why.to_string())),
            Ok(_) => {
                let mut twice: Vec<&str> =
                    form.rows.iter().filter(|r| r.double).map(|r| r.new.as_ref()).collect();
                twice.sort_unstable();
                twice.dedup();
                let more = twice.len().saturating_sub(4);
                let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
                let names = twice.iter().take(4).copied().collect::<Vec<_>>().join(", ");
                (!twice.is_empty()).then(|| {
                    (
                        Tone::Warning,
                        format!("On more than one cable: {names}{rest}. You can still write them."),
                    )
                })
            }
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(eyebrow("Pattern", cx))
                        .child(Input::new(input).font_family(MONO).aria_label("Pattern"))
                        .children(said.map(|(tone, words)| {
                            div()
                                .debug_selector(|| "rack-pattern-said".into())
                                .text_xs()
                                .text_color(tone.colour(cx))
                                .child(words)
                        })),
                )
                .child(div().flex().flex_wrap().items_center().gap_1p5().children(
                    ideas.iter().enumerate().map(|(i, (idea, first))| {
                        let text = idea.clone();
                        let name = if first.is_empty() { idea.clone() } else { first.clone() };
                        chip(("rack-idea", i).into(), name)
                            .debug_selector(move || format!("rack-idea-{i}"))
                            .tooltip(idea.clone())
                            .when(*idea == *now.trim(), |b| b.primary())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.put_pattern(&text, window, cx);
                            }))
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(div().text_xs().text_color(muted).child("Put in"))
                        .children(Part::ALL.into_iter().map(|part| {
                            let (code, input) = (part.code(), input.clone());
                            chip(key("rack-part", &code), code.clone()).ghost().tooltip(part.hint()).on_click(
                                cx.listener(move |_, _, window, cx| {
                                    input.update(cx, |input, cx| {
                                        input.replace(code.clone(), window, cx);
                                        input.focus(window, cx);
                                    });
                                }),
                            )
                        })),
                ),
        )
    }

    fn many_list(&self, form: &ManyForm, tall: f32, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let head = |name: &'static str| eyebrow(name, cx);
        let (rows, on) = (form.rows.clone(), Rc::new(form.on.clone()));
        let list = uniform_list(
            "rack-many-list",
            rows.len(),
            cx.processor(move |_, range: Range<usize>, _, cx| {
                let line = cx.theme().table_row_border;
                let row = |row: &Row| {
                    let cable = row.cable.clone();
                    let label = format!("{}: {}, {}", row.ends, row.now, row.new);
                    let (new, ends) = (row.new.clone(), row.ends.clone());
                    let ticked = row.may && on.contains(&row.cable);
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .h(px(ROW))
                        .pr_3()
                        .border_b_1()
                        .border_color(line)
                        .text_xs()
                        .child(
                            Checkbox::new(key("rack-many-on", cable.as_str()))
                                .debug_selector({
                                    let name = cable.clone();
                                    move || format!("rack-many-on-{name}")
                                })
                                .checked(ticked)
                                .disabled(!row.may)
                                .aria_label(label)
                                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                                    this.tick_cable(&cable, *on, cx);
                                })),
                        )
                        .child(
                            div()
                                .id(key("rack-many-ends", row.cable.as_str()))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(ends.clone())
                                .tooltip(move |window, cx| {
                                    component::tooltip::Tooltip::new(ends.clone()).build(window, cx)
                                }),
                        )
                        .child(cell(110.).text_color(muted).child(row.now.clone()))
                        .child(
                            cell(130.)
                                .map(|el| if row.changes { el } else { el.text_color(muted) })
                                .when(row.changes, |el| el.font_weight(FontWeight::SEMIBOLD))
                                .child(new),
                        )
                        .child(div().w(px(190.)).flex_none().truncate().text_color(muted).children(
                            row.remark.as_ref().map(|(tone, words)| {
                                let quiet = matches!(tone, Tone::Neutral | Tone::Good);
                                div()
                                    .truncate()
                                    .when(!quiet, |el| el.text_color(tone.colour(cx)))
                                    .child(words.clone())
                            }),
                        ))
                };
                range.filter_map(|i| rows.get(i)).map(row).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&form.scroll)
        .h(px(tall));
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pr_3()
                    .pb_1()
                    .child(div().w(px(16.)).flex_none())
                    .child(div().flex_1().min_w_0().child(head("Cable")))
                    .child(div().w(px(110.)).flex_none().child(head("Now")))
                    .child(div().w(px(130.)).flex_none().child(head("New")))
                    .child(div().w(px(190.)).flex_none()),
            )
            .child(div().relative().h(px(tall)).child(list).vertical_scrollbar(&form.scroll))
    }

    /// Several cables, changed together.
    pub(super) fn render_cables(&mut self, ids: &[Id], cx: &mut Context<Self>) -> Div {
        let document = self.document();
        let found: Vec<_> = ids.iter().filter_map(|id| document.rack_cables.get(id.as_str())).collect();
        let feet: f64 = found.iter().filter_map(|c| c.length_ft).sum();
        let unknown = found.iter().filter(|c| c.length_ft.is_none()).count();
        let bare = found.iter().filter(|c| label_of(c).is_none()).count();
        let mut length = if feet > 0. { self.unit.text(feet) } else { "not known".into() };
        if feet > 0. && unknown > 0 {
            length += &format!(", {unknown} not known");
        }
        let lines: Vec<(Id, String, SharedString)> = found
            .iter()
            .take(LONGEST)
            .map(|c| (c.id.clone(), label_of(c).unwrap_or("–").to_owned(), self.cable_ends(&c.id)))
            .collect();
        let heading = match ids.len() {
            n if n > LONGEST => format!("Selected · {LONGEST} of {n}"),
            n => format!("Selected · {n}"),
        };
        let button = |id: &'static str, name: &'static str| {
            Button::new(id).debug_selector(move || id.into()).outline().small().w_full().label(name)
        };
        div()
            .flex()
            .flex_col()
            .child(self.title(nexmap_art::Icon::Cable, cables(ids.len()), "Changed together".into(), cx))
            .child(
                section("Together", cx)
                    .child(fact("Length", length, cx))
                    .child(fact("Without a label", bare.to_string(), cx))
                    .child(
                        button("rack-lengths", "Estimate the lengths anew\u{2026}")
                            .on_click(cx.listener(|this, _, window, cx| this.open_lengths(window, cx))),
                    )
                    .child(
                        button("rack-numbers", "Number them\u{2026}")
                            .on_click(cx.listener(|this, _, window, cx| this.open_numbers(window, cx))),
                    ),
            )
            .child(section(heading, cx).child(div().flex().flex_col().mx(px(-8.)).children(
                lines.into_iter().map(|(id, label, ends)| {
                    row(key("rack-one-of", id.as_str()), format!("{label}, {ends}"), false, cx)
                        .child(div().flex_none().font_family(MONO).text_xs().child(label))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(ends),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.choose_cable(id.clone(), cx)))
                }),
            )))
            .child(
                div().px_4().py_3().child(
                    Button::new("rack-delete-cables")
                        .outline()
                        .small()
                        .label("Delete")
                        .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                ),
            )
    }
}

/// A column of the list, with figures in it.
fn cell(width: f32) -> Div {
    div().w(px(width)).flex_none().truncate().font_family(MONO)
}
