//! The list of what the design takes, with what is there already, what lies in stock and what is
//! left to order. Stock, spares and notes are typed in their line.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
        input::{IndentInline, Input, InputEvent, InputState, OutdentInline},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::LengthUnit;
use nexmap_model::Id;
use nexmap_rack::{
    buying::{self, Buying, Key, Line, Sort, There, Typed},
    power::{kilos, kilowatts},
    schedules::Scope,
};

use super::{
    bits::tool,
    schedules::{Column, cell, code, typed, words},
    there::{self, Named, Pick},
    view::RackDesigner,
};
use crate::{
    theme::MONO,
    ui::{Held, Tone},
};

/// What of the list is no part of the design: how it is looked at, and what is being typed.
#[derive(Default)]
pub(super) struct Stock {
    versions: Vec<Named>,
    typing: Option<Typing>,
    pub(super) scroll: UniformListScrollHandle,
    _reading: Option<Task<()>>,
    _choosing: Option<Task<()>>,
}

/// Which line something is typed in. It is found again when the list has changed meanwhile.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    Line(Box<Key>),
    Own(Id),
    /// One that is on its way, and is only there once it has a name.
    New,
}

impl Place {
    fn of(line: &Line) -> Self {
        match (&line.purchase, line.key.sort) {
            (Some(id), Sort::Own) => Self::Own(id.clone()),
            _ => Self::Line(Box::new(line.key.clone())),
        }
    }
}

struct Typing {
    place: Place,
    what: Typed,
    input: Entity<InputState>,
    shown: Held,
    _events: Subscription,
}

/// Where to go on typing.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Nowhere,
    Below,
    Beside(bool),
}

/// The columns, the cells of each line, and what stands beside the list.
pub(super) fn columns(
    list: &Buying,
    unit: LengthUnit,
    whole: bool,
) -> (Vec<Column>, Vec<Vec<String>>, String) {
    let is_priced = list.priced > 0;
    let mut columns = vec![
        typed("Item", 3.6, Typed::Name),
        words("Kind", 1.1),
        code("To order", 1.),
        typed("Needed", 0.8, Typed::Needed),
        code("There", 0.7),
        typed("In stock", 1., Typed::Have),
        typed("Spare", 0.7, Typed::Spare),
        typed("Note", 1.2, Typed::Note),
        code("Power", 0.8),
        code("Weight", 0.8),
        code("Price", 0.7),
    ];
    let row = |line: &Line| {
        let amount = |amount: Option<f64>| amount.map(|n| line.amount(n, unit)).unwrap_or_default();
        let above = |n: f64, words: fn(f64) -> String| if n > 0. { words(n) } else { "–".into() };
        let name = match line.remark() {
            remark if remark.is_empty() => line.name(unit),
            remark => format!("{} · {remark}", line.name(unit)),
        };
        vec![
            name,
            line.key.kind.clone(),
            amount(Some(line.to_order())),
            amount(Some(line.needed)),
            amount(Some(line.there)),
            amount(line.have),
            amount(line.spare),
            line.note.clone(),
            above(line.watts, kilowatts),
            above(line.weight_kg, kilos),
            match line.price_usd {
                Some(price) => format!("${price:.0}"),
                None if is_priced => "–".into(),
                None => String::new(),
            },
        ]
    };
    let mut rows: Vec<Vec<String>> = list.lines.iter().map(row).collect();
    // Stock is kept for the project, and not for one rack of it.
    let mut gone = if whole { Vec::new() } else { vec!["In stock", "Spare", "To order", "Note"] };
    if list.there.is_none() {
        gone.push("There");
    }
    for name in gone {
        if let Some(at) = columns.iter().position(|c| c.name == name) {
            columns.remove(at);
            rows.iter_mut().for_each(|cells| drop(cells.remove(at)));
        }
    }
    (columns, rows, total(list, whole))
}

fn total(list: &Buying, whole: bool) -> String {
    let price = match list.priced {
        0 => String::new(),
        n if n < list.quantity => format!(" · ${:.0} for the {n} with a price", list.price_usd),
        _ => format!(" · ${:.0}", list.price_usd),
    };
    let said = |known: bool, words: String| if known { format!(" · {words}") } else { String::new() };
    // What nobody else says first, as a narrow window cuts the rest off.
    let order = match list.lines.iter().filter(|line| line.to_order() > 0.).count() {
        _ if !whole => String::new(),
        n => format!("{n} of {} lines to order · ", list.lines.len()),
    };
    let racks: usize = list.lines.iter().filter(|l| l.key.sort == Sort::Rack).map(|l| l.pieces).sum();
    format!(
        "{order}{} items{}{}{}{}{price}",
        list.quantity,
        said(racks > 0, if racks == 1 { "1 rack".into() } else { format!("{racks} racks") }),
        // First what is not in it, as a narrow window cuts the rest off.
        said(list.elsewhere > 0, format!("{} more outside it", list.elsewhere)),
        said(list.watts > 0., kilowatts(list.watts)),
        said(list.weight_kg > 0., kilos(list.weight_kg)),
    )
}

impl RackDesigner {
    fn bought(&self) -> Option<&Buying> {
        self.table.as_ref()?.buying.as_ref()
    }

    /// The line at a place, as the list has it now.
    fn bought_line(&self, place: &Place) -> Option<(usize, &Line)> {
        self.bought()?.lines.iter().enumerate().find(|(_, line)| Place::of(line) == *place)
    }

    /// Looks up which versions have a name, for the choice of what is there already.
    pub(super) fn look_up_versions(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.session.read(cx).project.clone() else { return };
        let versions = there::versions(&project, cx);
        self.stock._reading = Some(cx.spawn(async move |this, cx| {
            let versions = versions.await;
            let _ = this.update(cx, |this, cx| {
                this.stock.versions = versions;
                cx.notify();
            });
        }));
    }

    /// Says what counts as there already.
    pub(crate) fn count_as_there(&mut self, pick: Pick, cx: &mut Context<Self>) {
        let there = there::read(pick, self.session.read(cx).project.as_ref(), cx);
        self.stock._choosing = Some(cx.spawn(async move |this, cx| {
            let there = there.await;
            let _ = this.update(cx, |this, cx| match there {
                Some(there) => {
                    this.session.update(cx, |s, _| s.there = there);
                    this.think(cx);
                }
                None => this.refuse("This version could not be read, so nothing has changed.", cx),
            });
        }));
    }

    /// Above the list: what counts as there already and why, what the list leaves out, and what can
    /// be chosen instead.
    pub(super) fn render_materials_bar(&self, cx: &mut Context<Self>) -> Div {
        let whole = self.scope().scope() == Scope::All;
        let mut said: Vec<String> = Vec::new();
        let mut buttons = Vec::new();
        let bought = self.bought();
        let lacking = bought.map(|list| list.to_estimate).filter(|n| *n > 0);
        // One thing at a time: what is there already can wait, and is in its own list too.
        let newest = self.stock.versions.first().filter(|_| lacking.is_none()).cloned();
        match (&self.session.read(cx).there, newest) {
            _ if !whole => {
                said.push("Stock and what to order are kept for all racks together.".into());
                let show = cx.listener(|this, _, _, cx| this.list_all_racks(cx));
                buttons.push(Button::new("rack-buy-for-all").label("Show all racks").on_click(show));
            }
            (There::Nothing, Some(newest)) => {
                said.push(format!("The newest version with a name is “{}”.", newest.name));
                let count =
                    cx.listener(move |this, _, _, cx| this.count_as_there(Pick::Version(newest.clone()), cx));
                let button = Button::new("rack-there-newest").debug_selector(|| "rack-there-newest".into());
                buttons.push(button.label("Count what it had").on_click(count));
            }
            _ => {}
        }
        // New gear has no status at first, and would be missing from what is to order.
        if let Some(unsaid) = bought.map(|list| list.unsaid.clone()).filter(|all| !all.is_empty()) {
            let count = unsaid.len();
            let mark = cx.listener(move |this, _, _, cx| this.mark_as_planned(&unsaid, cx));
            let button = Button::new("rack-buy-planned")
                .debug_selector(|| "rack-buy-planned".into())
                .label("Mark as planned")
                .tooltip(match count {
                    1 => "Sets its status to Planned, so that it is on the list to order".to_owned(),
                    n => format!(
                        "Sets the status of these {n} to Planned, so that they are on the list to order"
                    ),
                });
            buttons.push(button.on_click(mark));
        }
        // A list to order from without lengths is of little use, and one press fills them in.
        if let Some(count) = lacking {
            let have = if count == 1 { "cable has" } else { "cables have" };
            said.insert(0, format!("{count} {have} no length yet."));
            let fill = cx.listener(|this, _, _, cx| this.estimate_lengths(cx));
            buttons.insert(0, Button::new("rack-buy-lengths").label("Estimate lengths").on_click(fill));
        }
        if let Some(list) = self.bought() {
            said.extend(list.there.iter().chain(&list.left_out).cloned());
        }
        let words: SharedString = said.join(" ").into();
        let whole_words = words.clone();
        let this = cx.entity().downgrade();
        let choose = move |pick: Pick, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.count_as_there(pick, cx));
        };
        let theme = cx.theme();
        div()
            .relative()
            .child(crate::tour::mark("rack-materials-bar"))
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
            .child(div().flex_none().child(there::button(
                &self.session.read(cx).there,
                &self.stock.versions,
                choose,
            )))
            .child(
                div()
                    .id("rack-materials-said")
                    .flex_1()
                    .min_w_0()
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(words)
                    .tooltip(move |window, cx| Tooltip::new(whole_words.clone()).build(window, cx)),
            )
            .children(buttons.into_iter().map(|b| div().flex_none().child(b.outline().small())))
            .child(
                Button::new("rack-add-line")
                    .debug_selector(|| "rack-add-line".into())
                    .outline()
                    .small()
                    .label("Add a line")
                    .tooltip("For what the design cannot know, such as screws and cable ties")
                    .on_click(cx.listener(|this, _, window, cx| this.add_bought_line(window, cx))),
            )
    }

    /// Says that gear without a status is still to come.
    pub(crate) fn mark_as_planned(&mut self, devices: &[Id], cx: &mut Context<Self>) {
        let mut count = 0;
        self.edit("Mark as planned", cx, |d| count = buying::mark_as_planned(d, devices));
        if count > 0 {
            let words = match count {
                1 => "1 device is planned now.".to_owned(),
                n => format!("{n} devices are planned now."),
            };
            self.say_done(words, cx);
        }
    }

    pub fn list_all_racks(&mut self, cx: &mut Context<Self>) {
        (self.every_rack, self.whole_area) = (true, false);
        self.think(cx);
        cx.notify();
    }

    /// Opens an empty line at the end of the list, which is there once it has a name.
    pub fn add_bought_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.every_rack {
            self.list_all_racks(cx);
        }
        self.type_bought(Place::New, Typed::Name, String::new(), window, cx);
        self.show_typing();
    }

    /// Brings the line that is being typed into view, also when the list has changed around it.
    pub(super) fn show_typing(&self) {
        let Some(typing) = &self.stock.typing else { return };
        let last = self.bought().map_or(0, |list| list.lines.len());
        let at = self.bought_line(&typing.place).map_or(last, |(at, _)| at);
        self.stock.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
    }

    fn type_bought(
        &mut self,
        place: Place,
        what: Typed,
        was: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hint = match what {
            Typed::Name => "Such as Cage nuts, M6",
            Typed::Note => "Note",
            _ => "0",
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(was));
        let shown = Held::in_field(&input, cx);
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.keep_bought(Next::Below, window, cx),
            InputEvent::Blur => this.keep_bought(Next::Nowhere, window, cx),
            _ => {}
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.stock.typing = Some(Typing { place, what, input, shown, _events: events });
        cx.notify();
    }

    /// What a cell of a line holds, as somebody types it.
    fn text_of(&self, line: &Line, what: Typed) -> String {
        let amount = |amount: Option<f64>| match amount {
            Some(feet) if line.is_by_length() => self.unit.number(feet),
            Some(count) => count.to_string(),
            None => String::new(),
        };
        match what {
            Typed::Name => line.key.model.clone(),
            Typed::Needed => amount(Some(line.needed).filter(|n| *n > 0.)),
            Typed::Have => amount(line.have),
            Typed::Spare => amount(line.spare),
            Typed::Note => line.note.clone(),
        }
    }

    /// Types in the cell of a line.
    pub(super) fn open_bought(
        &mut self,
        at: usize,
        what: Typed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_bought(Next::Nowhere, window, cx);
        let Some(line) = self.bought().and_then(|l| l.lines.get(at)).filter(|l| what.is_for(l)) else {
            return;
        };
        let (place, was) = (Place::of(line), self.text_of(line, what));
        self.type_bought(place, what, was, window, cx);
    }

    /// Whether something is typed in the list. Escape leaves it as it was.
    pub fn is_typing_stock(&self) -> bool {
        self.stock.typing.is_some()
    }

    pub(super) fn leave_stock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stock.typing = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Stores what is typed, before the design is saved or left.
    pub(super) fn keep_stock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_bought(Next::Nowhere, window, cx);
    }

    /// Writes down what is typed, and goes on to the cell that comes next.
    fn keep_bought(&mut self, next: Next, window: &mut Window, cx: &mut Context<Self>) {
        let Some(typing) = self.stock.typing.take() else { return };
        cx.notify();
        let text = typing.input.read(cx).value().trim().to_owned();
        if typing.place == Place::New {
            if text.is_empty() {
                return;
            }
            let mut id = None;
            self.edit("Add a line", cx, |d| id = Some(buying::add_line(d, &text)));
            if let Some(id) = id.filter(|_| next != Next::Nowhere) {
                self.type_bought(Place::Own(id), Typed::Needed, String::new(), window, cx);
            }
            return;
        }
        // Whoever types on may be faster than the list, which is made anew in the background.
        let is_late = matches!(typing.place, Place::Own(_)) && self.bought_line(&typing.place).is_none();
        let now = is_late.then(|| {
            let session = self.session.read(cx);
            buying::buying(session.document(), Scope::All, &session.there, self.unit)
        });
        let find = |list: &Buying| {
            let mut all = list.lines.iter().enumerate();
            all.find(|(_, line)| Place::of(line) == typing.place).map(|(at, line)| (at, line.clone()))
        };
        let Some((at, line)) = now.as_ref().or(self.bought()).and_then(find) else { return };
        if typing.shown.typed(&typing.input, cx).is_some() {
            let (unit, mut is_read) = (self.unit, true);
            let label = match typing.what {
                Typed::Name => "Rename a line",
                Typed::Needed => "Set how many are needed",
                Typed::Have => "Set what is in stock",
                Typed::Spare => "Set how many to have over",
                Typed::Note => "Write a note",
            };
            self.edit(label, cx, |d| is_read = buying::write(d, &line, typing.what, &text, unit));
            if !is_read {
                let words = match typing.what {
                    _ if buying::is_unclear(&text) => {
                        format!(
                            "\"{text}\" can be read in two ways. Type it without the comma or the point. Nothing has changed."
                        )
                    }
                    Typed::Name => "A line needs a name. The old one is kept.".to_owned(),
                    _ if line.is_by_length() => {
                        format!("Type a length in {}, such as 100. Nothing has changed.", self.unit.short())
                    }
                    _ => "Type a whole number, such as 12. Nothing has changed.".to_owned(),
                };
                return self.say(words, Tone::Warning, cx);
            }
        }
        let order = [Typed::Name, Typed::Needed, Typed::Have, Typed::Spare, Typed::Note];
        let to = match next {
            Next::Nowhere => return,
            Next::Below => Some((at + 1, typing.what)),
            Next::Beside(back) => {
                let mut own = order.into_iter().filter(|what| what.is_for(&line));
                let here = own.clone().position(|what| what == typing.what).unwrap_or(0);
                let to = if back { here.checked_sub(1) } else { Some(here + 1) };
                to.and_then(|to| own.nth(to)).map(|what| (at, what))
            }
        };
        let to = to.and_then(|(at, what)| {
            let list = now.as_ref().or(self.bought())?;
            let line = list.lines.get(at).filter(|line| what.is_for(line))?;
            Some((Place::of(line), what, self.text_of(line, what)))
        });
        match to {
            Some((place, what, was)) => {
                self.type_bought(place, what, was, window, cx);
                self.show_typing();
            }
            None => self.focus.focus(window, cx),
        }
    }

    /// A cell of the list that can be typed in: its words, or the field.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn typed_cell(
        &self,
        at: usize,
        line: Option<&Line>,
        column: &Column,
        what: Typed,
        text: &SharedString,
        this: &WeakEntity<Self>,
        cx: &App,
    ) -> Stateful<Div> {
        let cell = cell(column.share).id((column.name, at)).flex().items_center().text_xs();
        if let Some(input) = self.typed_here(line, what) {
            return cell.when(column.mono, |el| el.font_family(MONO)).child(field(
                &input,
                column.name,
                this,
                cx,
            ));
        }
        let cell = cell.when(column.mono, |el| el.font_family(MONO));
        let can_type = line.is_some_and(|line| what.is_for(line));
        // What is to be known of a line, such as "not drawn yet", stays in sight when its name is cut.
        let remark = line.filter(|_| what == Typed::Name).map(Line::remark).filter(|r| !r.is_empty());
        let words = div().min_w_0().truncate().child(match (text.is_empty(), can_type, &remark) {
            // An empty cell that can be typed in looks like a field, and one that cannot does not.
            (true, false, _) if line.is_some() => "–".into(),
            (_, _, Some(_)) => line.map(|line| line.name(self.unit)).unwrap_or_default().into(),
            _ => text.clone(),
        });
        let words = div()
            .flex()
            .min_w_0()
            .gap_2()
            .child(words)
            .children(remark.map(|r| div().flex_none().text_color(cx.theme().muted_foreground).child(r)));
        let whole = text.clone();
        let cell = cell.when(matches!(what, Typed::Name | Typed::Note) && !text.is_empty(), |el| {
            el.tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
        });
        if !can_type {
            return cell.child(words);
        }
        let (this, name) = (this.clone(), column.name);
        let theme = cx.theme();
        let (edge, over) = (theme.border, theme.ring);
        cell.child(
            div()
                .id(("rack-type-in", at))
                .debug_selector(move || format!("rack-{}-{at}", name.to_lowercase().replace(' ', "-")))
                .role(Role::Button)
                .aria_label(format!("{name}: {}", if text.is_empty() { "empty" } else { text }))
                .tab_index(0)
                .flex()
                .items_center()
                .w_full()
                .min_w_0()
                .h(px(22.))
                .px_1p5()
                .rounded(px(4.))
                .border_1()
                .border_color(edge)
                .cursor_text()
                .hover(|el| el.border_color(over))
                .focus_visible(|el| el.border_color(over))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    let _ = this.update(cx, |this, cx| this.open_bought(at, what, window, cx));
                })
                .child(words),
        )
    }

    /// The field in place of a cell, where something is typed in it.
    fn typed_here(&self, line: Option<&Line>, what: Typed) -> Option<Entity<InputState>> {
        let typing = self.stock.typing.as_ref().filter(|t| t.what == what)?;
        let is_here = match line {
            Some(line) => Place::of(line) == typing.place,
            None => self.has_new_line(),
        };
        is_here.then(|| typing.input.clone())
    }

    /// Whether the list has a line at its end that it does not know yet.
    pub(super) fn has_new_line(&self) -> bool {
        self.stock.typing.as_ref().is_some_and(|t| self.bought_line(&t.place).is_none())
    }

    pub(super) fn drop_bought(&mut self, purchase: &Id, cx: &mut Context<Self>) {
        self.edit("Remove a line", cx, |d| drop(d.purchases.remove(purchase.as_str())));
        self.say_done("The line is removed.", cx);
    }

    /// What is said beside the open list. Used by tests.
    pub fn list_says(&self) -> Vec<String> {
        self.bought().map_or_else(Vec::new, |l| l.there.iter().chain(&l.left_out).cloned().collect())
    }
}

/// The field where something is typed in a line. Tab goes on to the next cell.
fn field(input: &Entity<InputState>, name: &'static str, this: &WeakEntity<RackDesigner>, cx: &App) -> Div {
    // The window has Tab for itself, so a key that is only heard here would come too late.
    let (on, back) = (this.clone(), this.clone());
    div()
        .w_full()
        .bg(cx.theme().background)
        .capture_action(move |_: &IndentInline, window, cx| {
            cx.stop_propagation();
            let _ = on.update(cx, |this, cx| this.keep_bought(Next::Beside(false), window, cx));
        })
        .capture_action(move |_: &OutdentInline, window, cx| {
            cx.stop_propagation();
            let _ = back.update(cx, |this, cx| this.keep_bought(Next::Beside(true), window, cx));
        })
        .child(Input::new(input).xsmall().aria_label(name))
}

/// The button that takes a line away: one of one's own, or what was typed for one that has left the
/// design.
pub(super) fn remover(at: usize, line: &Line, this: &WeakEntity<RackDesigner>) -> Option<Button> {
    let purchase = line.purchase.clone().filter(|_| line.is_gone || line.key.sort == Sort::Own)?;
    let this = this.clone();
    Some(tool(("rack-drop-line", at), Icon::Close, "Remove this line", false).xsmall().on_click(
        move |_, _, cx| {
            let _ = this.update(cx, |this, cx| this.drop_bought(&purchase, cx));
        },
    ))
}

#[cfg(test)]
mod tests {
    use nexmap_engine::LengthUnit;
    use nexmap_model::{Document, Id, Lifecycle};
    use nexmap_rack::{
        buying::{self, There, Typed},
        schedules::Scope,
    };

    use super::columns;

    /// The panel and the file that the export window makes are one list, whatever the design is, what is
    /// there and what somebody typed.
    #[test]
    fn the_panel_and_the_file_say_the_same() {
        let unit = LengthUnit::Metres;
        let mut seed = 7_u64;
        let mut dice = |sides: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % sides
        };
        for round in 0..30 {
            let mut design = nexmap_plan::templates::build("redundant-office").unwrap();
            let ids: Vec<Id> = design.devices.ids().cloned().collect();
            for id in ids {
                match dice(5) {
                    0 => drop(design.devices.remove(id.as_str())),
                    1 => drop(design.devices.update(id.as_str(), |d| d.status = Some(Lifecycle::Planned))),
                    2 => drop(design.devices.update(id.as_str(), |d| d.status = None)),
                    _ => {}
                }
            }
            let lines = buying::buying(&design, Scope::All, &There::Nothing, unit).lines;
            for line in &lines {
                for what in [Typed::Have, Typed::Spare] {
                    if dice(3) == 0 {
                        buying::write(&mut design, line, what, &dice(6).to_string(), unit);
                    }
                }
            }
            buying::add_line(&mut design, "Cage nuts");
            let then = There::Version { id: "v".into(), name: "Then".into(), design: shrunk(&design).into() };
            for there in [There::Nothing, There::Marked, then] {
                let list = buying::buying(&design, Scope::All, &there, unit);
                let (columns, rows, _) = columns(&list, unit, true);
                let at = columns.iter().position(|c| c.name == "To order").unwrap();
                let file = nexmap_export::csv::what_to_order(&design, Scope::All, &there, unit);
                let text = String::from_utf8(file.bytes).unwrap();
                let first = |line: &str| line.split(',').next().unwrap_or_default().to_owned();
                let said: Vec<String> = text.lines().skip(1).take(rows.len()).map(first).collect();
                let shown: Vec<String> =
                    rows.iter().map(|r| r[at].trim_end_matches(" m").replace(',', "")).collect();
                assert!(text.trim_start_matches('\u{feff}').starts_with("to_order,quantity,"), "{text}");
                assert_eq!(said, shown, "{round} {there:?}");
            }
        }
    }

    fn shrunk(design: &Document) -> Document {
        let mut then = design.clone();
        let half: Vec<Id> = then.devices.ids().step_by(2).cloned().collect();
        half.iter().for_each(|id| drop(then.devices.remove(id.as_str())));
        then
    }
}
