//! The menu of what is chosen, and questions before something goes.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        menu::PopupMenu,
    },
    *,
};
use nexmap_art::Icon;
use nexmap_running::plan::{Is, Key};

use super::{super as act, view::Plan};
use crate::{assets::icon, overlay};

/// Asks before something is done that takes more with it than one can see.
pub fn confirm<T: 'static>(
    title: String,
    words: String,
    verb: &'static str,
    go: impl Fn(&mut T, &mut Context<T>) + 'static,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    let (view, go) = (cx.weak_entity(), Rc::new(go));
    window.open_dialog(cx, move |dialog, _, cx| {
        let done = {
            let (view, go) = (view.clone(), go.clone());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |view, cx| go(view, cx));
                true
            }
        };
        dialog
            .title(title.clone())
            .w(px(440.))
            .child(
                div()
                    .id("confirm-words")
                    .role(Role::Note)
                    .aria_label(words.clone())
                    .pt_2()
                    .text_sm()
                    .line_height(px(20.))
                    .text_color(cx.theme().muted_foreground)
                    .child(words.clone()),
            )
            .footer(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("confirm-cancel")
                            .debug_selector(|| "confirm-cancel".into())
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-go")
                            .debug_selector(|| "confirm-go".into())
                            .danger()
                            .label(verb)
                            .on_click({
                                let done = done.clone();
                                move |event, window, cx| {
                                    done(event, window, cx);
                                    window.close_dialog(cx);
                                }
                            }),
                    ),
            )
            .on_ok(done)
    });
}

impl Plan {
    pub(super) fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        let own = self.chosen.and_then(|i| self.design.get(i));
        let service = own.is_some_and(|t| t.key.service().is_some());
        let machine = own.is_some_and(|t| matches!(t.key, Key::Device(_)));
        let holds = own.is_none_or(|t| matches!(t.is, Is::Host | Is::Machine(_)));
        let some = own.is_some();
        let kept = own.is_some_and(|t| !matches!(t.key, Key::Mains | Key::Internet | Key::Nowhere));
        let person = own.is_some_and(|t| matches!(t.key, Key::Person(_)));
        let floors = crate::between::has_floors(self.session.read(cx).document(), cx);
        let stands = floors && (machine || service || person);
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let mut menu = menu.action_context(focus).min_w(px(230.));
            let add = if some && holds { "Add a service on it\u{2026}" } else { "Add a service\u{2026}" };
            menu = menu.menu_with_icon(add, icon(Icon::Plus), Box::new(act::AddService));
            if !some {
                menu = menu
                    .menu_with_icon("Add people", icon(Icon::People), Box::new(act::AddPeople))
                    .menu_with_icon("Paste", icon(Icon::Paste), Box::new(act::Paste))
                    .separator()
                    .menu_with_icon("Show all of it", icon(Icon::Fit), Box::new(act::Fit));
                return menu;
            }
            menu = menu
                .menu_with_icon("What stops without it?", icon(Icon::StressTest), Box::new(act::WhatStops))
                .separator();
            if kept {
                menu = menu.menu_with_icon("Rename", icon(Icon::Edit), Box::new(act::Rename));
            }
            if service {
                menu = menu
                    .menu_with_icon("Move to\u{2026}", icon(Icon::ArrowRight), Box::new(act::MoveTo))
                    .menu_with_icon("Copy", icon(Icon::Copy), Box::new(act::Copy));
            }
            if holds {
                menu = menu.menu_with_icon("Paste on it", icon(Icon::Paste), Box::new(act::Paste));
            }
            if service {
                menu = menu.menu_with_icon(
                    "Make another like it",
                    icon(Icon::Duplicate),
                    Box::new(act::Duplicate),
                );
            }
            if machine {
                menu = menu.menu_with_icon(
                    "Show where it is drawn",
                    icon(Icon::Topology),
                    Box::new(act::ShowDrawn),
                );
            }
            if stands {
                let words = crate::between::show_words();
                menu = menu.menu_with_icon(words, icon(Icon::Location), Box::new(crate::keys::ShowOnFloor));
            }
            if kept {
                menu = menu.separator().menu_with_icon("Delete", icon(Icon::Trash), Box::new(act::Delete));
            }
            menu
        });
        let gone = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.popup = None;
            // The choice may have opened something that now has the keyboard.
            if this.adding.is_none() && this.picking.is_none() && !window.has_active_dialog(cx) {
                this.focus.focus(window, cx);
            }
            cx.notify();
        });
        let key = overlay::closes_with_a_key(&menu, &self.focus, cx, |this| this.popup = None);
        menu.focus_handle(cx).focus(window, cx);
        self.popup = Some((at, menu, Subscription::join(gone, key)));
        self.hover = None;
        cx.notify();
    }

    /// Opens it beside what is chosen, for the keyboard.
    pub(super) fn open_menu_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spot = self.chosen.and_then(|i| self.places().find(i));
        let at = spot.map_or((self.size.0 / 2., self.size.1 / 2.), |s| {
            self.over(s.at[0] + s.at[2].min(120.), s.at[1] + s.at[3])
        });
        self.open_menu(self.origin + point(px(at.0), px(at.1)), window, cx);
    }

    pub(super) fn render_popup(&self) -> Option<AnyElement> {
        let (at, menu, _) = self.popup.as_ref()?;
        let floating = anchored().position(*at).snap_to_window_with_margin(px(8.));
        Some(
            deferred(
                floating.child(div().debug_selector(|| "plan-menu".into()).occlude().child(menu.clone())),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}
