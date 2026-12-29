//! Setting, changing and removing the project's password.

use gpui_kit::{
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_library::MIN_PASSWORD;
use zeroize::Zeroizing;

use super::{
    Close, Go,
    bits::{Frame, field, quiet, remark},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    motion,
    project::Project,
    store::Store,
    ui::Tone,
};

pub enum PasswordEvent {
    Close,
    Done(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// Asking the library whether there is a password now.
    Asking,
    Set,
    /// There is one. Change it or take it away.
    Choose,
    Change,
    Remove,
}

pub struct PasswordWindow {
    project: Entity<Project>,
    page: Page,
    first: Entity<InputState>,
    again: Entity<InputState>,
    understood: bool,
    busy: bool,
    problem: Option<SharedString>,
    focus: FocusHandle,
    _typed: Vec<Subscription>,
}

impl EventEmitter<PasswordEvent> for PasswordWindow {}

impl Focusable for PasswordWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PasswordWindow {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let first = cx.new(|cx| InputState::new(window, cx).masked(true));
        let again = cx.new(|cx| InputState::new(window, cx).masked(true));
        let typed = [&first, &again].map(|input| {
            cx.subscribe(input, |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.problem = None;
                    cx.notify();
                }
            })
        });
        let id = project.read(cx).id().clone();
        if let Some(store) = Store::global(cx) {
            let found = store.read(cx).read(cx, move |library| library.project(&id));
            cx.spawn_in(window, async move |this, cx| {
                let found = found.await;
                let _ = this.update_in(cx, |this, window, cx| match found {
                    Ok(project) => {
                        this.turn(if project.protected { Page::Choose } else { Page::Set }, window, cx)
                    }
                    Err(error) => {
                        this.problem = Some(error.to_string().into());
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        Self {
            project,
            page: Page::Asking,
            first,
            again,
            understood: false,
            busy: false,
            problem: None,
            focus: cx.focus_handle(),
            _typed: typed.into(),
        }
    }

    fn turn(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.problem = None;
        if matches!(page, Page::Set | Page::Change) {
            self.first.update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// What stands in the way of the password that has been typed.
    fn complaint(&self, cx: &App) -> Option<SharedString> {
        let (first, again) = (self.first.read(cx).value(), self.again.read(cx).value());
        if first.chars().count() < MIN_PASSWORD {
            Some(format!("Use at least {MIN_PASSWORD} characters.").into())
        } else if first != again {
            Some("The two do not match.".into())
        } else if !self.understood {
            Some("Tick the box to say you will keep it safe.".into())
        } else {
            None
        }
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (password, done) = match self.page {
            Page::Set | Page::Change => {
                if let Some(problem) = self.complaint(cx) {
                    self.problem = Some(problem);
                    audio::play(Sound::Error, cx);
                    return cx.notify();
                }
                let password = Zeroizing::new(self.first.read(cx).value().to_string());
                let done = if self.page == Page::Set {
                    "The project now has a password."
                } else {
                    "The password has been changed."
                };
                (Some(password), done)
            }
            Page::Remove => (None, "The project no longer has a password."),
            Page::Choose => return self.turn(Page::Change, window, cx),
            Page::Asking => return,
        };
        self.busy = true;
        self.problem = None;
        let set = self.project.update(cx, |project, cx| project.set_password(password, cx));
        cx.spawn_in(window, async move |this, cx| {
            let set = set.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match set {
                    Ok(()) => {
                        for input in [&this.first, &this.again] {
                            input.update(cx, |input, cx| input.set_value("", window, cx));
                        }
                        cx.emit(PasswordEvent::Done(done));
                    }
                    Err(error) => {
                        audio::play(Sound::Error, cx);
                        this.problem = Some(error.to_string().into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn render_form(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(field(
                "New password",
                Input::new(&self.first).mask_toggle().aria_label("New password"),
                cx,
            ))
            .child(field("The same again", Input::new(&self.again).mask_toggle().aria_label("The same again"), cx))
            .child(remark(
                Tone::Warning,
                "A lost password cannot be recovered. Without it nobody can open this project, not even NexMap.",
                cx,
            ))
            .child(
                Checkbox::new("password-understood")
                    .checked(self.understood)
                    .label("I have written it down somewhere safe")
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.understood = *on;
                        this.problem = None;
                        cx.notify();
                    })),
            )
            .child(quiet(
                "It covers the project file and what the library keeps about it. Files you export, and older copies of the project, stay as they are.",
                cx,
            ))
    }

    fn render_choice(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let row = |id: &'static str, glyph, name: &'static str, about: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .role(Role::Button)
                .aria_label(format!("{name}. {about}"))
                .tab_index(0)
                .p_3()
                .flex()
                .items_center()
                .gap_3()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .cursor_pointer()
                .hover(|el| el.bg(theme.muted))
                .focus_visible(|el| el.border_color(theme.ring))
                .child(icon(glyph).size(px(17.)).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name))
                        .child(quiet(about, cx)),
                )
                .child(icon(Icon::ChevronRight).size(px(14.)).text_color(theme.muted_foreground))
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                row("password-change", Icon::Key, "Change it", "The old one stops working for this file.")
                    .on_click(cx.listener(|this, _, window, cx| this.turn(Page::Change, window, cx))),
            )
            .child(
                row("password-remove", Icon::Unlock, "Remove it", "Anyone with the file can then open it.")
                    .on_click(cx.listener(|this, _, window, cx| this.turn(Page::Remove, window, cx))),
            )
    }
}

impl Render for PasswordWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, body) = match self.page {
            Page::Asking => ("Password", div().child(quiet("Looking up the project", cx))),
            Page::Set => ("Protect this project", self.render_form(cx)),
            Page::Change => ("Change the password", self.render_form(cx)),
            Page::Choose => ("This project has a password", self.render_choice(cx)),
            Page::Remove => (
                "Remove the password?",
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_sm().child("The project is saved again without protection."))
                    .child(remark(Tone::Warning, "Anyone who gets the file can then open it.", cx)),
            ),
        };
        let verb = match self.page {
            Page::Set => Some("Set password"),
            Page::Change => Some("Change password"),
            Page::Remove => Some("Remove password"),
            _ => None,
        };
        let footer = div()
            .w_full()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .when(self.busy, |el| el.child(quiet("Locking the file. This takes a moment.", cx).flex_1()))
            .child(
                Button::new("password-cancel-set")
                    .outline()
                    .label(if verb.is_some() { "Cancel" } else { "Close" })
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PasswordEvent::Close))),
            )
            .children(verb.map(|verb| {
                let button = motion::at_work(Button::new("password-submit"), verb, self.busy, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)));
                if self.page == Page::Remove {
                    button.danger().bg(rgb(0xe11d48)).text_color(rgb(0xffffff))
                } else {
                    button.primary()
                }
            }));
        let body = div().p_5().flex().flex_col().gap_4().flex_none().child(body).children(
            self.problem.clone().map(|p| {
                div()
                    .id("password-problem")
                    .debug_selector(|| "password-problem".into())
                    .role(Role::Alert)
                    .aria_label(p.clone())
                    .text_sm()
                    .text_color(Tone::Bad.colour(cx))
                    .child(p)
            }),
        );
        let close = cx.entity().downgrade();
        // In a low window the words give way, not the buttons.
        let body = div().id("password-body").min_h_0().overflow_y_scroll().child(body);
        Frame { id: "password-window", title: title.into(), about: "".into(), width: 448., height: None }
            .render(&self.focus, body, footer, window, cx, move |_, cx| {
                let _ = close.update(cx, |_, cx| cx.emit(PasswordEvent::Close));
            })
            .key_context("Transfer TransferPassword")
            .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(PasswordEvent::Close)))
            .on_action(cx.listener(|this, _: &Go, window, cx| this.submit(window, cx)))
    }
}
