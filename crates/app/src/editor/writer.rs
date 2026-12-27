//! An editor for formatted text that shows it as it will be drawn. Notes on the
//! canvas, notes in the inspector and device descriptions all use it.

use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    rc::Rc,
    sync::Mutex,
};

use gpui_kit::{
    base::actions::{SelectDown, SelectLeft, SelectRight, SelectUp},
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::Button,
        input::{self as keys_of},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Align, Block, Document, Id, Mark, ObjectContent};

use super::{
    description,
    fields::icon_button,
    notes::{self, Laid},
    rich::{Kind, Prose},
    session::{Event, Session},
};
use crate::secrets;
use crate::ui::eyebrow;

actions!(writer, [Bold, Italic, Underline, InlineCode]);

/// Undo steps kept while one piece of text is edited.
const MOST_STEPS: usize = 200;
/// The most text that goes in at once, in bytes.
const MOST_PASTED: usize = 200_000;

/// The last text copied, to paste it with its formatting. Other apps see only words.
static COPIED: Mutex<Option<(String, Vec<Block>)>> = Mutex::new(None);

pub fn init(cx: &mut App) {
    crate::keys::bind(
        cx,
        "Writer",
        [
            ("secondary-b", Box::new(Bold)),
            ("secondary-i", Box::new(Italic)),
            ("secondary-u", Box::new(Underline)),
            ("secondary-e", Box::new(InlineCode)),
            ("secondary-shift-z", Box::new(keys_of::Redo)),
        ],
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriterEvent {
    Changed,
    /// The keyboard went elsewhere.
    Left,
    Escaped,
    /// Lines of a paste look like passwords and were left out. A step back brings them in.
    LeftOut,
}

/// Which formatting the text can keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formats {
    /// Everything a note can hold.
    Note,
    /// Paragraphs, lists and a few marks, as descriptions have.
    Description,
}

#[derive(Clone)]
struct Step {
    prose: Prose,
    at: (usize, usize),
}

/// Where the text was last drawn.
#[derive(Default)]
struct Drawn {
    laid: Vec<Laid>,
    origin: Point<Pixels>,
}

pub struct Writer {
    prose: Prose,
    opened: Prose,
    /// Where a selection was begun, and where the caret is.
    at: (usize, usize),
    /// Marks for the next letters, chosen with nothing selected.
    pen: Option<Vec<Mark>>,
    /// Letters still being composed, such as accents and Chinese.
    composing: Option<Range<usize>>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Letters typed one after another are one step.
    typing: bool,
    /// The caret keeps to this column while it moves up and down.
    column: Option<Pixels>,
    selecting: bool,
    drawn: Rc<RefCell<Drawn>>,
    formats: Formats,
    label: SharedString,
    pub size: Pixels,
    pub ink: Option<Hsla>,
    focus: FocusHandle,
    /// Holds the text and its buttons, so going from one to the other is not leaving.
    left_out: Option<secrets::Pasted>,
    frame: FocusHandle,
    _leaving: Subscription,
}

impl EventEmitter<WriterEvent> for Writer {}

impl Focusable for Writer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The end of the letter that begins at a place, with any accents that follow it.
fn after(text: &str, at: usize) -> usize {
    let extends = |c: char| matches!(c, '\u{300}'..='\u{36f}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
    let mut letters = text.get(at..).unwrap_or_default().char_indices();
    let Some((_, first)) = letters.next() else { return text.len() };
    let mut last = first;
    for (i, c) in letters {
        if !extends(c) && last != '\u{200d}' {
            return at + i;
        }
        last = c;
    }
    text.len()
}

fn before(text: &str, at: usize) -> usize {
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    if line == at {
        return at.saturating_sub(1);
    }
    let mut here = line;
    loop {
        let next = after(text, here);
        if next >= at {
            return here;
        }
        here = next;
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word_after(text: &str, at: usize) -> usize {
    let mut inside = false;
    for (i, c) in text[at..].char_indices() {
        if is_word(c) {
            inside = true;
        } else if inside {
            return at + i;
        }
    }
    text.len()
}

fn word_before(text: &str, at: usize) -> usize {
    let mut last = at;
    for (i, c) in text[..at].char_indices().rev() {
        if is_word(c) {
            last = i;
        } else if last != at {
            return last;
        }
    }
    if last == at { 0 } else { last }
}

fn to_utf16(text: &str, at: usize) -> usize {
    text.get(..at).unwrap_or(text).encode_utf16().count()
}

fn from_utf16(text: &str, at: usize) -> usize {
    let mut seen = 0;
    for (i, c) in text.char_indices() {
        if seen >= at {
            return i;
        }
        seen += c.len_utf16();
    }
    text.len()
}

impl Writer {
    pub fn new(
        blocks: &[Block],
        formats: Formats,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let prose = Prose::read(blocks);
        let end = prose.len();
        let frame = cx.focus_handle();
        let leaving = cx.on_focus_out(&frame, window, |this, _, _, cx| {
            this.typing = false;
            this.composing = None;
            this.left_out = None;
            secrets::left_field(&this.prose.text(), cx);
            cx.emit(WriterEvent::Left);
            cx.notify();
        });
        Self {
            opened: prose.clone(),
            prose,
            at: (end, end),
            pen: None,
            composing: None,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: false,
            column: None,
            selecting: false,
            drawn: Rc::default(),
            formats,
            label: label.into(),
            size: px(13.),
            ink: None,
            focus: cx.focus_handle().tab_stop(true),
            left_out: None,
            frame,
            _leaving: leaving,
        }
    }

    pub fn blocks(&self) -> Vec<Block> {
        self.prose.blocks()
    }

    pub fn is_blank(&self) -> bool {
        self.prose.is_blank()
    }

    /// Whether the text or its formatting is not what it was at first.
    pub fn is_changed(&self) -> bool {
        self.prose != self.opened
    }

    /// Whether the keyboard is in the text or on its buttons.
    pub fn is_in_use(&self, window: &Window, cx: &App) -> bool {
        self.frame.contains_focused(window, cx)
    }

    /// Shows other text, such as after an undo elsewhere.
    pub fn load(&mut self, blocks: &[Block], cx: &mut Context<Self>) {
        self.prose = Prose::read(blocks);
        self.opened = self.prose.clone();
        let end = self.prose.len();
        self.at = (self.at.0.min(end), self.at.1.min(end));
        (self.undo, self.redo, self.pen, self.typing) = (Vec::new(), Vec::new(), None, false);
        cx.notify();
    }

    fn range(&self) -> Range<usize> {
        self.at.0.min(self.at.1)..self.at.0.max(self.at.1)
    }

    /// Keeps the text as it is now, for undo. Call before changing it.
    fn remember(&mut self, typing: bool) {
        if !(typing && self.typing) {
            if self.undo.len() == MOST_STEPS {
                self.undo.remove(0);
            }
            self.undo.push(Step { prose: self.prose.clone(), at: self.at });
        }
        self.redo.clear();
        self.typing = typing;
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.column = None;
        cx.emit(WriterEvent::Changed);
        cx.notify();
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        let (from, to) =
            if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(step) = from.pop() {
            to.push(Step { prose: std::mem::replace(&mut self.prose, step.prose), at: self.at });
            self.at = step.at;
            (self.typing, self.pen, self.composing) = (false, None, None);
            self.changed(cx);
        }
    }

    /// Puts words in place of a range, in the formatting that was there.
    fn put(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let typing = !text.is_empty() && text.len() < 9 && !text.contains('\n') && range.is_empty();
        self.remember(typing);
        let mut from = range.start;
        if !range.is_empty() {
            // The marks of the first letter taken out go to what takes its place.
            from = after(&self.prose.text(), from);
        }
        let marks = self.pen.take().unwrap_or_else(|| self.prose.marks_at(from));
        self.prose.remove(range.clone());
        let end = self.prose.insert(range.start, text, &marks);
        self.at = (end, end);
        // Undo goes back a word at a time.
        self.typing &= !text.ends_with(' ');
        self.changed(cx);
    }

    fn enter(&mut self, _: &keys_of::Enter, _: &mut Window, cx: &mut Context<Self>) {
        self.remember(false);
        let range = self.range();
        self.prose.remove(range.clone());
        let end = self.prose.break_at(range.start);
        self.at = (end, end);
        self.changed(cx);
    }

    /// Takes out what is selected, or from the caret to where `to` says.
    fn take_out(&mut self, to: fn(&Self, &str) -> usize, cx: &mut Context<Self>) {
        let mut range = self.range();
        let text = self.prose.text();
        if range.is_empty() {
            let far = to(self, &text);
            range = range.start.min(far)..range.end.max(far);
            if far <= self.at.1 {
                self.remember(false);
                let end = self.prose.back(self.at.1, far);
                self.at = (end, end);
                return self.changed(cx);
            }
        }
        if !range.is_empty() {
            self.remember(false);
            self.prose.remove(range.clone());
            self.at = (range.start, range.start);
            self.changed(cx);
        }
    }

    fn go(&mut self, to: usize, select: bool, cx: &mut Context<Self>) {
        self.at = if select { (self.at.0, to) } else { (to, to) };
        (self.typing, self.pen, self.column) = (false, None, None);
        cx.notify();
    }

    /// Left and right go to the end of a selection before they go on from it.
    fn sideways(&mut self, to: fn(&str, usize) -> usize, by_letter: bool, cx: &mut Context<Self>) {
        let (range, text) = (self.range(), self.prose.text());
        if by_letter && !range.is_empty() {
            let back = to(&text, range.end) < range.end;
            return self.go(if back { range.start } else { range.end }, false, cx);
        }
        self.go(to(&text, self.at.1), false, cx);
    }

    /// The place nearest a point in the text, counted from its top left corner.
    fn hit(&self, at: Point<Pixels>) -> usize {
        let drawn = self.drawn.borrow();
        let line = drawn.laid.iter().position(|l| at.y < l.bounds().bottom());
        let line = line.unwrap_or(drawn.laid.len().saturating_sub(1));
        let along = drawn.laid.get(line).map_or(0, |l| l.nearest(at));
        (self.prose.start_of(line) + along).min(self.prose.len())
    }

    /// Where a place in the text is drawn, counted from its top left corner.
    fn place(&self, at: usize) -> Bounds<Pixels> {
        let (line, along) = self.prose.find(at);
        self.drawn.borrow().laid.get(line).map(|l| l.place(along)).unwrap_or_default()
    }

    fn upright(&mut self, rows: f32, select: bool, cx: &mut Context<Self>) {
        let here = self.place(self.at.1);
        let column = self.column.unwrap_or(here.origin.x);
        let y = here.center().y + here.size.height * rows;
        let to = match y {
            y if y < px(0.) => 0,
            y if y > self.drawn.borrow().laid.last().map_or(px(0.), |l| l.bounds().bottom()) => {
                self.prose.len()
            }
            y => self.hit(point(column, y)),
        };
        self.go(to, select, cx);
        self.column = Some(column);
    }

    fn row_end(&self, last: bool) -> usize {
        let here = self.place(self.at.1);
        self.hit(point(if last { px(1e6) } else { px(-1e6) }, here.center().y))
    }

    pub fn mark(&mut self, mark: Mark, cx: &mut Context<Self>) {
        let known = match mark.as_str() {
            "code" => self.formats == Formats::Note,
            "underline" | "strike" => self.formats == Formats::Description,
            _ => true,
        };
        if !known {
            return;
        }
        let range = self.range();
        if range.is_empty() {
            // Nothing to change yet: it is for what is typed next.
            let mut pen = self.pen.take().unwrap_or_else(|| self.prose.marks_at(range.start));
            match pen.iter().position(|m| *m == mark) {
                Some(at) => drop(pen.remove(at)),
                None => pen.push(mark),
            }
            self.pen = Some(pen);
            cx.notify();
        } else {
            self.remember(false);
            self.prose.toggle_mark(range, &mark);
            self.changed(cx);
        }
    }

    pub fn set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.remember(false);
        let range = self.range();
        self.prose.set_kind(range, kind);
        self.changed(cx);
    }

    pub fn set_align(&mut self, align: Align, cx: &mut Context<Self>) {
        self.remember(false);
        let range = self.range();
        self.prose.set_align(range, align);
        self.changed(cx);
    }

    fn has(&self, mark: &Mark) -> bool {
        match (&self.pen, self.range()) {
            (Some(pen), _) => pen.contains(mark),
            (None, range) if range.is_empty() => self.prose.marks_at(range.start).contains(mark),
            (None, range) => self.prose.has_mark(&range, mark),
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let range = self.range();
        let text = self.prose.text();
        let Some(words) = text.get(range.clone()).filter(|t| !t.is_empty()) else { return false };
        if let Ok(mut copied) = COPIED.lock() {
            *copied = Some((words.to_owned(), self.prose.slice(range)));
        }
        cx.write_to_clipboard(ClipboardItem::new_string(words.to_owned()));
        true
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else { return };
        let text = &text[..text.floor_char_boundary(MOST_PASTED)];
        let ours = COPIED.lock().ok().and_then(|c| c.clone()).filter(|(words, _)| words == text);
        match ours {
            Some((_, blocks)) => {
                self.remember(false);
                let range = self.range();
                self.prose.remove(range.clone());
                let end = self.prose.insert_blocks(range.start, &blocks);
                self.at = (end, end);
                self.changed(cx);
            }
            None => {
                let start = self.range().start;
                self.put(self.range(), text, cx);
                let whole = text.replace("\r\n", "\n");
                self.left_out = secrets::look_through(&whole);
                if let Some(own) = &self.left_out {
                    let clean = own.clean.clone();
                    self.typing = false;
                    self.put(start..self.at.0, &clean, cx);
                    cx.emit(WriterEvent::LeftOut);
                }
            }
        }
    }

    /// The lines that the last paste did not bring in.
    pub fn left_out(&self) -> Option<&secrets::Pasted> {
        self.left_out.as_ref()
    }

    /// Takes out what looks like a password.
    fn take_out_secrets(&mut self, cx: &mut Context<Self>) {
        let text = self.prose.text();
        let mut cuts: Vec<Range<usize>> =
            secrets::waiting(&text, cx).into_iter().flat_map(|s| s.cuts).collect();
        cuts.sort_by_key(|c| std::cmp::Reverse(c.start));
        self.remember(false);
        for cut in cuts {
            self.prose.remove(cut);
        }
        let end = self.prose.len();
        self.at = (self.at.0.min(end), self.at.1.min(end));
        self.changed(cx);
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        cx.stop_propagation();
        window.prevent_default();
        let to = self.hit(event.position - self.drawn.borrow().origin);
        let text = self.prose.text();
        match event.click_count {
            1 => {
                self.go(to, event.modifiers.shift, cx);
                self.selecting = true;
            }
            2 => {
                let end =
                    text[to..].char_indices().find(|(_, c)| !is_word(*c)).map_or(text.len(), |(i, _)| to + i);
                let start = text[..to].char_indices().rev().find(|(_, c)| !is_word(*c));
                self.at = (start.map_or(0, |(i, c)| i + c.len_utf8()), end);
                cx.notify();
            }
            _ => {
                let line = self.prose.find(to).0;
                let start = self.prose.start_of(line);
                self.at = (start, start + self.prose.lines()[line].len());
                cx.notify();
            }
        }
    }

    /// The buttons that format what is selected.
    pub fn tools(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        type Act = Rc<dyn Fn(&mut Writer, &mut Context<Writer>)>;
        let (kind, align) = (self.prose.kind(&self.range()), self.prose.align(&self.range()));
        let note = self.formats == Formats::Note;
        let mark = |glyph, name, mark: Mark| {
            let on = self.has(&mark);
            let act: Act = Rc::new(move |this, cx| this.mark(mark.clone(), cx));
            (glyph, name, on, act)
        };
        let lines = |glyph, name, wanted: Kind| {
            let act: Act = Rc::new(move |this, cx| this.set_kind(wanted, cx));
            (glyph, name, kind == Some(wanted), act)
        };
        let side = |glyph, name, wanted: Align| {
            let on = align.as_ref() == Some(&wanted);
            let act: Act = Rc::new(move |this, cx| this.set_align(wanted.clone(), cx));
            (glyph, name, on, act)
        };
        let mut groups =
            vec![vec![mark(Icon::Bold, "Bold", Mark::Bold), mark(Icon::Italic, "Italic", Mark::Italic)]];
        if note {
            groups[0].push(mark(Icon::InlineCode, "Code in the line", Mark::Code));
            groups.push(vec![
                lines(Icon::Heading, "Heading", Kind::Heading),
                lines(Icon::Subheading, "Small heading", Kind::Subheading),
            ]);
        } else {
            groups[0].push(mark(Icon::Underline, "Underline", description::underline()));
            groups[0].push(mark(Icon::Strike, "Struck through", description::strike()));
        }
        groups.push(vec![
            lines(Icon::Bullets, "Bullets", Kind::Bullet),
            lines(Icon::Numbers, "Numbers", Kind::Number),
        ]);
        if note {
            groups
                .last_mut()
                .into_iter()
                .for_each(|g| g.push(lines(Icon::Terminal, "Block of code", Kind::Code)));
            groups.push(vec![
                side(Icon::TextLeft, "Line up left", Align::Left),
                side(Icon::TextCentre, "Line up in the middle", Align::Center),
                side(Icon::TextRight, "Line up right", Align::Right),
            ]);
        }
        let rule = cx.theme().border;
        let mut bar = div().id("formatting").flex().flex_wrap().items_center().gap_y_0p5();
        for (i, group) in groups.into_iter().enumerate() {
            let buttons = group.into_iter().map(|(glyph, name, on, act)| {
                icon_button(name, glyph, name).xsmall().selected(on).toggled(on).on_click(cx.listener(
                    move |this, _, window, cx| {
                        act(this, cx);
                        this.focus.focus(window, cx);
                    },
                ))
            });
            let group = div().flex().items_center().children(buttons.map(Button::into_any_element));
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .when(i > 0, |el| el.child(div().w(px(1.)).h(px(14.)).mx_1().bg(rule)))
                    .child(group),
            );
        }
        bar.role(Role::Toolbar).aria_label("Formatting")
    }

    /// The handle to track on whatever holds the text and its buttons.
    pub fn frame(&self) -> &FocusHandle {
        &self.frame
    }
}

impl EntityInputHandler for Writer {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.prose.text();
        let range = from_utf16(&text, range.start)..from_utf16(&text, range.end);
        *adjusted = Some(to_utf16(&text, range.start)..to_utf16(&text, range.end));
        text.get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (range, text) = (self.range(), self.prose.text());
        let range = to_utf16(&text, range.start)..to_utf16(&text, range.end);
        Some(UTF16Selection { range, reversed: self.at.1 < self.at.0 })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let text = self.prose.text();
        self.composing.as_ref().map(|r| to_utf16(&text, r.start)..to_utf16(&text, r.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.prose.text();
        let range = range.map(|r| from_utf16(&now, r.start)..from_utf16(&now, r.end));
        let range = range.or(self.composing.take()).unwrap_or(self.range());
        self.composing = None;
        self.put(range, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.prose.text();
        let range = range.map(|r| from_utf16(&now, r.start)..from_utf16(&now, r.end));
        let range = range.or(self.composing.take()).unwrap_or(self.range());
        let start = range.start;
        self.put(range, text, cx);
        self.composing = (!text.is_empty()).then_some(start..self.at.1);
        if let Some(selected) = selected {
            self.at = (start + from_utf16(text, selected.start), start + from_utf16(text, selected.end));
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let mut place = self.place(from_utf16(&self.prose.text(), range.start));
        place.origin += bounds.origin;
        Some(place)
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.hit(at - self.drawn.borrow().origin);
        Some(to_utf16(&self.prose.text(), at))
    }
}

impl Render for Writer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        macro_rules! on {
            ($el:expr, $($action:path => $run:expr;)*) => {
                $el$(.on_action(cx.listener(|this: &mut Self, _: &$action, _, cx| {
                    #[allow(clippy::redundant_closure_call)]
                    ($run)(this, cx)
                })))*
            };
        }
        type Cx<'a, 'b> = &'a mut Context<'b, Writer>;
        let selector = format!("writer-{}", self.label);
        let el = div()
            .id("writer")
            .debug_selector(move || selector)
            // The keys that every text field knows, and a few of its own.
            .key_context("Input Writer")
            .track_focus(&self.focus)
            .role(Role::MultilineTextInput)
            .aria_label(self.label.clone())
            .aria_value(self.prose.text())
            .w_full()
            .cursor_text()
            .on_action(cx.listener(Self::enter));
        let el = on!(el,
            keys_of::Backspace => |this: &mut Self, cx: Cx| this.take_out(|s, t| before(t, s.at.1), cx);
            keys_of::Delete => |this: &mut Self, cx: Cx| this.take_out(|s, t| after(t, s.at.1).max(s.at.1), cx);
            keys_of::DeleteToPreviousWordStart => |this: &mut Self, cx: Cx| {
                this.take_out(|s, t| word_before(t, s.at.1), cx)
            };
            keys_of::DeleteToNextWordEnd => |this: &mut Self, cx: Cx| this.take_out(|s, t| word_after(t, s.at.1), cx);
            keys_of::DeleteToBeginningOfLine => |this: &mut Self, cx: Cx| this.take_out(|s, _| s.row_end(false), cx);
            keys_of::DeleteToEndOfLine => |this: &mut Self, cx: Cx| this.take_out(|s, _| s.row_end(true), cx);
            keys_of::MoveLeft => |this: &mut Self, cx: Cx| this.sideways(before, true, cx);
            keys_of::MoveRight => |this: &mut Self, cx: Cx| this.sideways(after, true, cx);
            keys_of::MoveToPreviousWord => |this: &mut Self, cx: Cx| this.sideways(word_before, false, cx);
            keys_of::MoveToNextWord => |this: &mut Self, cx: Cx| this.sideways(word_after, false, cx);
            keys_of::MoveUp => |this: &mut Self, cx: Cx| this.upright(-1., false, cx);
            keys_of::MoveDown => |this: &mut Self, cx: Cx| this.upright(1., false, cx);
            keys_of::MovePageUp => |this: &mut Self, cx: Cx| this.upright(-10., false, cx);
            keys_of::MovePageDown => |this: &mut Self, cx: Cx| this.upright(10., false, cx);
            keys_of::MoveHome => |this: &mut Self, cx: Cx| this.go(this.row_end(false), false, cx);
            keys_of::MoveEnd => |this: &mut Self, cx: Cx| this.go(this.row_end(true), false, cx);
            keys_of::MoveToStartOfLine => |this: &mut Self, cx: Cx| this.go(this.row_end(false), false, cx);
            keys_of::MoveToEndOfLine => |this: &mut Self, cx: Cx| this.go(this.row_end(true), false, cx);
            keys_of::MoveToStart => |this: &mut Self, cx: Cx| this.go(0, false, cx);
            keys_of::MoveToEnd => |this: &mut Self, cx: Cx| this.go(this.prose.len(), false, cx);
        );
        let el = on!(el,
            SelectLeft => |this: &mut Self, cx: Cx| this.go(before(&this.prose.text(), this.at.1), true, cx);
            SelectRight => |this: &mut Self, cx: Cx| this.go(after(&this.prose.text(), this.at.1), true, cx);
            SelectUp => |this: &mut Self, cx: Cx| this.upright(-1., true, cx);
            SelectDown => |this: &mut Self, cx: Cx| this.upright(1., true, cx);
            keys_of::SelectToPreviousWordStart => |this: &mut Self, cx: Cx| {
                this.go(word_before(&this.prose.text(), this.at.1), true, cx)
            };
            keys_of::SelectToNextWordEnd => |this: &mut Self, cx: Cx| {
                this.go(word_after(&this.prose.text(), this.at.1), true, cx)
            };
            keys_of::SelectToStartOfLine => |this: &mut Self, cx: Cx| this.go(this.row_end(false), true, cx);
            keys_of::SelectToEndOfLine => |this: &mut Self, cx: Cx| this.go(this.row_end(true), true, cx);
            keys_of::SelectToStart => |this: &mut Self, cx: Cx| this.go(0, true, cx);
            keys_of::SelectToEnd => |this: &mut Self, cx: Cx| this.go(this.prose.len(), true, cx);
            keys_of::SelectAll => |this: &mut Self, cx: Cx| {
                this.at.0 = 0;
                this.go(this.prose.len(), true, cx);
            };
            keys_of::Copy => |this: &mut Self, cx: Cx| { this.copy(cx); };
            keys_of::Cut => |this: &mut Self, cx: Cx| if this.copy(cx) { this.put(this.range(), "", cx) };
            keys_of::Paste => |this: &mut Self, cx: Cx| this.paste(cx);
            keys_of::Undo => |this: &mut Self, cx: Cx| this.step(true, cx);
            keys_of::Redo => |this: &mut Self, cx: Cx| this.step(false, cx);
            keys_of::Escape => |_: &mut Self, cx: Cx| cx.emit(WriterEvent::Escaped);
            Bold => |this: &mut Self, cx: Cx| this.mark(Mark::Bold, cx);
            Italic => |this: &mut Self, cx: Cx| this.mark(Mark::Italic, cx);
            Underline => |this: &mut Self, cx: Cx| this.mark(description::underline(), cx);
            InlineCode => |this: &mut Self, cx: Cx| this.mark(Mark::Code, cx);
        );
        el.on_action(cx.listener(|_, _: &keys_of::IndentInline, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &keys_of::OutdentInline, window, cx| window.focus_prev(cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.selecting = false;
                } else if this.selecting {
                    let to = this.hit(event.position - this.drawn.borrow().origin);
                    this.go(to, true, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.selecting = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.selecting = false))
            .child(Page(cx.entity()))
    }
}

/// The text itself, as tall as it needs to be.
struct Page(Entity<Writer>);

impl Page {
    fn lay_out(&self, width: Pixels, window: &Window, cx: &App) -> (Vec<Laid>, Pixels) {
        let writer = self.0.read(cx);
        let theme = cx.theme();
        let inks = (writer.ink.unwrap_or(theme.foreground), theme.muted_foreground);
        notes::lay_out(&writer.prose, writer.size, width, inks, window)
    }
}

impl Element for Page {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let page = Self(self.0.clone());
        let id = window.request_measured_layout(style, move |known, room, window, cx| {
            let width = known.width.unwrap_or(match room.width {
                AvailableSpace::Definite(width) => width,
                _ => px(200.),
            });
            size(width, page.lay_out(width, window, cx).1)
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        let laid = self.lay_out(bounds.size.width, window, cx).0;
        *self.0.read(cx).drawn.borrow_mut() = Drawn { laid, origin: bounds.origin };
        Some(window.insert_hitbox(bounds, HitboxBehavior::Normal))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(hitbox) = hitbox {
            window.set_cursor_style(CursorStyle::IBeam, hitbox);
        }
        let writer = self.0.read(cx);
        let (focus, range, composing) = (writer.focus.clone(), writer.range(), writer.composing.clone());
        let (drawn, caret) = (writer.drawn.clone(), writer.place(writer.at.1));
        let starts: Vec<usize> = (0..writer.prose.lines().len()).map(|i| writer.prose.start_of(i)).collect();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
        let theme = cx.theme();
        let (selection, ink, muted) = (theme.selection, theme.caret, theme.muted_foreground);
        let focused = focus.is_focused(window);
        for (line, start) in drawn.borrow().laid.iter().zip(starts) {
            let moved = |mut b: Bounds<Pixels>| {
                b.origin += bounds.origin;
                b
            };
            if line.code {
                let area = moved(line.bounds()).dilate(px(3.));
                window.paint_quad(fill(area, muted.opacity(0.08)).corner_radii(px(3.)));
            }
            let end = start + line.long;
            if !range.is_empty() && range.start <= end && range.end > start {
                let part = range.start.saturating_sub(start)..(range.end - start).min(line.long);
                for area in line.boxes(&part, range.end > end) {
                    window.paint_quad(fill(moved(area), selection));
                }
            }
            if let Some(part) = &composing
                && part.start <= end
                && part.end > start
            {
                let part = part.start.saturating_sub(start)..(part.end - start).min(line.long);
                for area in line.boxes(&part, false) {
                    let mut area = moved(area);
                    area.origin.y = area.bottom() - px(2.);
                    area.size.height = px(1.);
                    window.paint_quad(fill(area, ink));
                }
            }
            line.paint(bounds.origin, window, cx);
        }
        if focused && range.is_empty() {
            let at = bounds.origin + caret.origin;
            let tall = caret.size.height;
            let area = Bounds { origin: at + point(px(0.), tall * 0.12), size: size(px(1.5), tall * 0.76) };
            window.paint_quad(fill(area, ink));
        }
    }
}

/// Which text of the design a field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Note,
    /// A note beside a rack. Its box grows with its text.
    RackNote,
    Description,
}

impl Source {
    /// The text now, and whether some of it is left out. `None` when it is gone, or
    /// too long to show.
    fn read(self, document: &Document, id: &Id) -> Option<(Vec<Block>, bool)> {
        match self {
            Self::Note | Self::RackNote => match &document.objects.get(id.as_str())?.content {
                ObjectContent::Text { blocks, .. } => Some((blocks.clone(), false)),
                _ => None,
            },
            Self::Description => {
                let html = document.devices.get(id.as_str())?.description_html.as_deref().unwrap_or_default();
                description::read(html).map(|r| (r.blocks, r.leaves_out))
            }
        }
    }

    fn write(self, document: &mut Document, id: &Id, new: Vec<Block>) {
        match self {
            Self::Note => drop(document.objects.update(id.as_str(), |o| {
                if let ObjectContent::Text { blocks, .. } = &mut o.content {
                    *blocks = new;
                }
            })),
            Self::RackNote => nexmap_rack::notes::set_blocks(document, id, new),
            Self::Description => {
                document.devices.update(id.as_str(), |d| d.description_html = description::write(&new));
            }
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Note | Self::RackNote => "Text",
            Self::Description => "Description",
        }
    }
}

/// Formatted text of the design, in the inspector.
pub struct ProseField {
    session: Entity<Session>,
    source: Source,
    id: Id,
    key: String,
    writer: Entity<Writer>,
    leaves_out: bool,
    too_long: bool,
    _subscriptions: [Subscription; 2],
}

impl ProseField {
    pub fn new(
        session: Entity<Session>,
        source: Source,
        id: Id,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let key = key(source, &id);
        let read = source.read(session.read(cx).document(), &id);
        let too_long = read.is_none();
        let (blocks, leaves_out) = read.unwrap_or_default();
        let formats = if source == Source::Description { Formats::Description } else { Formats::Note };
        let writer = cx.new(|cx| Writer::new(&blocks, formats, source.label(), window, cx));
        let heard = cx.subscribe_in(&writer, window, |this, writer, event, window, cx| match event {
            WriterEvent::Changed => {
                let blocks = writer.read(cx).blocks();
                let (source, id) = (this.source, this.id.clone());
                this.session.update(cx, |session, cx| {
                    session.type_in(&this.key, source.label(), cx, |document| {
                        source.write(document, &id, blocks)
                    });
                });
            }
            WriterEvent::Left => {
                this.session.update(cx, |session, cx| session.finish_typing(cx));
                this.reload(true, window, cx);
            }
            WriterEvent::Escaped => window.blur(cx),
            WriterEvent::LeftOut => cx.notify(),
        });
        let edits = cx.subscribe_in(&session, window, |this, _, event, window, cx| {
            if matches!(event, Event::Edited) {
                this.reload(false, window, cx);
            }
        });
        Self { session, source, id, key, writer, leaves_out, too_long, _subscriptions: [heard, edits] }
    }

    /// Puts the keyboard in the text with all of it selected.
    pub fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.writer.update(cx, |writer, cx| {
            writer.at = (0, writer.prose.len());
            writer.focus.focus(window, cx);
            cx.notify();
        });
    }

    /// Replaces all of the text, as typing over it does. Used by tests.
    pub fn type_over(&mut self, words: &str, cx: &mut Context<Self>) {
        self.writer.update(cx, |writer, cx| writer.put(0..writer.prose.len(), words, cx));
    }

    /// Shows the design's text, unless the person is in the middle of typing.
    fn reload(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.source.read(self.session.read(cx).document(), &self.id);
        self.too_long = read.is_none();
        let (blocks, leaves_out) = read.unwrap_or_default();
        self.leaves_out = leaves_out;
        let writer = self.writer.read(cx);
        if (force || !writer.is_in_use(window, cx)) && Prose::read(&blocks).blocks() != writer.blocks() {
            self.writer.update(cx, |writer, cx| writer.load(&blocks, cx));
        }
        cx.notify();
    }
}

impl Render for ProseField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, muted) = (self.source.label(), cx.theme().muted_foreground);
        let hint = |text: &'static str| div().text_xs().text_color(muted).child(text);
        let field = div().flex().flex_col().gap_1().child(eyebrow(name, cx));
        if self.too_long {
            return field.child(hint("This text is too long to change here. It is kept as it is."));
        }
        let (border, ring, radius, page) =
            (cx.theme().input, cx.theme().ring, cx.theme().radius, cx.theme().background);
        let writer = self.writer.read(cx);
        let (frame, used) = (writer.frame().clone(), writer.is_in_use(window, cx));
        let (text, left_out) = (writer.prose.text(), writer.left_out().cloned());
        let (writer, again) = (self.writer.downgrade(), self.writer.downgrade());
        let told = left_out.map(|own| {
            secrets::pasted(&own, cx, move |_, cx| {
                let _ = writer.update(cx, |writer, cx| {
                    writer.left_out = None;
                    writer.step(true, cx);
                });
            })
        });
        let told = told.or_else(|| {
            let waits = !used && !secrets::waiting(&text, cx).is_empty();
            waits.then(|| {
                secrets::line("take-out", cx, move |_, cx| {
                    let _ = again.update(cx, |writer, cx| writer.take_out_secrets(cx));
                })
            })
        });
        let tools = self.writer.update(cx, |writer, cx| writer.tools(cx));
        field
            .child(
                div()
                    .track_focus(&frame)
                    .border_1()
                    .border_color(if used { ring } else { border })
                    .rounded(radius)
                    .bg(page)
                    .child(div().px_1().py_0p5().border_b_1().border_color(cx.theme().border).child(tools))
                    .child(
                        div()
                            .id("words")
                            .min_h(px(56.))
                            .max_h(px(260.))
                            .overflow_y_scroll()
                            .px_2()
                            .py_1p5()
                            .child(self.writer.clone()),
                    ),
            )
            .children(told)
            .when(self.leaves_out, |el| {
                el.child(hint(
                    "Some of it cannot be shown here, such as links, pictures or styles. It stays in the file until you change this text.",
                ))
            })
    }
}

/// What typing in a field is known as, so that all of it is one step.
fn key(source: Source, id: &Id) -> String {
    let mut hasher = DefaultHasher::new();
    (source, id).hash(&mut hasher);
    format!("prose/{:x}", hasher.finish())
}

/// A field for formatted text of the design.
pub fn field(
    session: &Entity<Session>,
    source: Source,
    id: &Id,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ProseField> {
    window.use_keyed_state(ElementId::Name(key(source, id).into()), cx, |window, cx| {
        ProseField::new(session.clone(), source, id.clone(), window, cx)
    })
}

#[cfg(test)]
mod tests {
    use super::{after, before, from_utf16, to_utf16, word_after, word_before};

    #[test]
    fn letters_and_words_are_stepped_over_whole() {
        let text = "Ne\u{301}w 👩‍💻 port\nGi0/1";
        assert_eq!(after(text, 1), 4);
        assert_eq!(before(text, 4), 1);
        let woman = text.find('👩').unwrap();
        assert_eq!(&text[woman..after(text, woman)], "👩‍💻");
        assert_eq!(before(text, text.find(" port").unwrap()), woman);
        let line = text.find('\n').unwrap() + 1;
        assert_eq!(before(text, line), line - 1);
        assert_eq!(word_before(text, line), text.find("port").unwrap());
        assert_eq!(word_after(text, line), line + 3);
        assert_eq!((before(text, 0), after(text, text.len())), (0, text.len()));
        assert_eq!(from_utf16(text, to_utf16(text, line)), line);
    }
}
