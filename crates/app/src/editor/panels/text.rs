//! The design as text that can be edited and put back.

use std::collections::HashSet;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, Textarea, TextareaState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_library::VersionReason;
use nexmap_model::{Care, secrets as find};
use nexmap_plan::nextext::{self, NexTextPlan, Parsed, Severity};

use super::{Panel, bar};
use crate::{
    audio::{self, Sound},
    secrets::{self, Row},
    theme::MONO,
    ui::{Tone, badge, eyebrow, tab_leaves},
};

pub struct State {
    typed: Entity<TextareaState>,
    /// The text no longer says what the design does, because the design changed.
    pub stale: bool,
    /// The text as it was last written from the design.
    written: SharedString,
    parsed: Parsed,
    plan: Option<NexTextPlan>,
    /// The person has seen what will be lost.
    confirming: bool,
    /// Lines that look like passwords and are not in the design. They stay out until ticked.
    withheld: Vec<Row>,
    kept: HashSet<String>,
    _typing: Subscription,
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<Panel>) -> Self {
        let typed = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(
                "router R1 vendor=Cisco\nswitch SW1\nR1 - SW1 vlan=10\nsubnet 10.0.0.0/24 name=Office",
            )
        });
        let typing = cx.subscribe(&typed, |this: &mut Panel, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.read_text(cx);
            }
        });
        Self {
            typed,
            stale: true,
            written: SharedString::default(),
            parsed: Parsed::default(),
            plan: None,
            confirming: false,
            withheld: Vec::new(),
            kept: HashSet::new(),
            _typing: typing,
        }
    }
}

/// The text without what looks like a password and is not in the design as it is, and what
/// that is. What stands in quotes is looked at by itself, so that the rest of a line stays.
fn look_through(text: &str, written: &str, kept: &HashSet<String>) -> (String, Vec<Row>) {
    let (mut open, mut quotes, mut bare) = (None, Vec::new(), Vec::with_capacity(text.len()));
    let mut before = b' ';
    for (at, byte) in text.bytes().enumerate() {
        let is_mark = byte == b'"' && before != b'\\';
        match open {
            Some(from) if is_mark || byte == b'\n' => {
                quotes.push((from, at));
                open = None;
            }
            None if is_mark => open = Some(at + 1),
            _ => {}
        }
        before = byte;
        bare.push(if is_mark { b' ' } else { byte });
    }
    // Only quotes were changed, each for one space.
    let bare = String::from_utf8(bare).unwrap_or_default();
    let found = find(&bare, Care::Strict);
    if found.is_empty() {
        return (text.to_owned(), Vec::new());
    }
    let known: HashSet<&str> = written.lines().map(str::trim).collect();
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut rows, mut cuts) = (Vec::new(), Vec::new());
    for own in found {
        let line = lines.get(own.line).copied().unwrap_or_default().trim();
        if known.contains(line) {
            continue;
        }
        let keep = kept.contains(line);
        rows.push(Row {
            key: line.to_owned(),
            words: format!("Line {}, {}", own.line + 1, in_quotes(&own.begins)).into(),
            keep,
        });
        if !keep {
            cuts.extend(own.cuts.into_iter().map(|cut| {
                let next = quotes.partition_point(|(_, end)| *end < cut.start);
                let end = quotes.get(next).filter(|q| q.0 <= cut.start).map_or(cut.end, |q| cut.end.min(q.1));
                cut.start..end
            }));
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for cut in cuts {
        if cut.start >= at {
            out.push_str(&text[at..cut.start]);
            at = cut.end;
        }
    }
    out.push_str(&text[at..]);
    (out, rows)
}

/// Within quotes the rest goes up to the end of them, and not of the line.
fn in_quotes(begins: &str) -> String {
    begins.replace("the rest of the line", "the rest of this text")
}

impl Panel {
    fn read_text(&mut self, cx: &mut Context<Self>) {
        let text = self.text.typed.read(cx).value();
        let (text, withheld) = look_through(&text, &self.text.written, &self.text.kept);
        self.text.withheld = withheld;
        self.text.parsed = nextext::parse(&text);
        self.text.confirming = false;
        self.text.plan = (!self.text.parsed.has_errors())
            .then(|| nextext::plan(self.session.read(cx).document(), &self.text.parsed));
        cx.notify();
    }

    /// Writes the design out, unless the person has text of their own.
    fn write_text(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.text.stale = false;
        let untouched = self.text.typed.read(cx).value() == self.text.written;
        if untouched || force {
            let text: SharedString = nextext::serialise(self.session.read(cx).document()).into();
            self.text.written = text.clone();
            self.text.typed.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.read_text(cx);
    }

    /// Puts text in the editor, as if it had been typed.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.write_text(true, window, cx);
        self.text.typed.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        self.read_text(cx);
    }

    fn apply_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = &self.text.plan else { return };
        if !plan.describe_losses().is_empty() && !self.text.confirming {
            self.text.confirming = true;
            cx.notify();
            return;
        }
        let parsed = self.text.parsed.clone();
        let applied = self.session.update(cx, |session, cx| {
            session.edit_large(VersionReason::BeforeNexText, "Apply text", cx, |document| {
                drop(nextext::apply(document, &parsed));
            })
        });
        if applied {
            audio::play(Sound::Success, cx);
            self.canvas.update(cx, |canvas, cx| canvas.fit(cx));
        }
        self.write_text(true, window, cx);
    }

    pub(super) fn next_text(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.text.stale {
            self.write_text(false, window, cx);
        }
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let state = &self.text;
        let losses = state.plan.as_ref().map(NexTextPlan::describe_losses).unwrap_or_default();
        let ready = state.plan.as_ref().is_some_and(|p| !p.is_empty());
        let (tone, summary) = match &state.plan {
            None => (Tone::Bad, "Some lines cannot be read".to_owned()),
            Some(plan) if plan.is_empty() => (Tone::Good, "The same as the drawing".to_owned()),
            Some(plan) => (Tone::Info, plan.summary()),
        };
        let problems = state.parsed.problems.iter().take(100).map(|p| {
            let tone = if p.severity == Severity::Error { Tone::Bad } else { Tone::Warning };
            div()
                .flex()
                .gap_2p5()
                .py_1()
                .text_xs()
                .child(
                    div()
                        .flex_none()
                        .w(px(48.))
                        .font_family(MONO)
                        .text_color(tone.colour(cx))
                        .child(if p.line == 0 { "Text".to_owned() } else { format!("Line {}", p.line) }),
                )
                .child(div().min_w_0().child(nexmap_model::hidden(&p.message)))
        });
        let confirming = state.confirming && !losses.is_empty();
        let help = [
            ("switch SW1 vendor=Cisco", "adds a device"),
            ("R1 - SW1 vlan=10", "connects two"),
            ("subnet 10.0.0.0/24 name=Office", "adds a range"),
            ("vlan 10 name=Staff", "names a VLAN"),
        ];
        let side = div()
            .id("text-side")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(330.))
            .h_full()
            .overflow_y_scroll()
            .p_4()
            .gap_2()
            .border_l_1()
            .border_color(border)
            .when(!state.withheld.is_empty(), |el| {
                let this = cx.entity().downgrade();
                el.child(secrets::list(&state.withheld, cx, move |line, keep, _, cx| {
                    let line = line.to_owned();
                    let _ = this.update(cx, |this, cx| {
                        if keep {
                            this.text.kept.insert(line);
                        } else {
                            this.text.kept.remove(&line);
                        }
                        this.read_text(cx);
                    });
                }))
            })
            .when(confirming, |el| {
                el.child(eyebrow("This removes", cx))
                    .children(losses.iter().take(60).map(|l| div().text_xs().child(l.clone())))
            })
            .when(!confirming && !state.parsed.problems.is_empty(), |el| {
                el.child(eyebrow("To put right", cx)).children(problems)
            })
            .when(!confirming && state.parsed.problems.is_empty(), |el| {
                el.child(eyebrow("One thing on each line", cx)).children(help.map(|(line, what)| {
                    div()
                        .flex()
                        .flex_col()
                        .text_xs()
                        .child(div().font_family(MONO).child(line))
                        .child(div().text_color(muted).child(what))
                }))
            });
        let label = match (confirming, losses.len()) {
            (true, _) => "Remove these and apply",
            _ => "Apply to the drawing",
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                bar(cx)
                    .child(badge(tone, summary, cx))
                    .child(div().flex_1())
                    .child(
                        Button::new("rewrite")
                            .ghost()
                            .small()
                            .label("Start again from the drawing")
                            .on_click(cx.listener(|this, _, window, cx| this.write_text(true, window, cx))),
                    )
                    .child(
                        Button::new("apply")
                            .small()
                            .map(|b| if confirming { b.danger() } else { b.primary() })
                            .label(label)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| this.apply_text(window, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div().flex_1().min_w_0().h_full().p_2().child(
                            tab_leaves(
                                Textarea::new(&self.text.typed)
                                    .h(relative(1.))
                                    .font_family(MONO)
                                    .text_xs()
                                    .aria_label("The design as text"),
                            )
                            .h_full(),
                        ),
                    )
                    .child(side),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{look_through, nextext};

    #[test]
    fn what_looks_like_a_password_leaves_the_rest_of_its_line() {
        let text = "router r1 ip=192.0.2.1 password=Zq7mark look=dome\nswitch s1 notes=\"Hall, pw Zq7mark\" ip=192.0.2.2\nap a1 notes=\"password: old7mark\"";
        let look = |kept: &[&str]| {
            let kept = kept.iter().map(|k| (*k).to_owned()).collect();
            look_through(text, "ap a1 notes=\"password: old7mark\"", &kept)
        };
        let (left, rows) = look(&[]);
        assert_eq!(
            left,
            "router r1 ip=192.0.2.1  look=dome\nswitch s1 notes=\"Hall, \" ip=192.0.2.2\nap a1 notes=\"password: old7mark\""
        );
        let words: Vec<&str> = rows.iter().map(|r| r.words.as_ref()).collect();
        assert_eq!(words, ["Line 1, password=…", "Line 2, pw … (and the rest of this text)"]);
        assert!(!nextext::parse(&left).has_errors());
        let line = text.lines().nth(1).unwrap();
        assert!(look(&[line]).0.contains("pw Zq7mark"));
    }
}
