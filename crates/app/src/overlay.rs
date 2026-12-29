//! What opens over the whole window: the palette, the settings, help and the
//! outline. The shell holds one at a time and gives the keyboard back afterwards.

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Sizable as _, TITLE_BAR_HEIGHT,
        input::{Input, InputState},
        menu::PopupMenu,
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;

use crate::{
    assets::icon,
    home::pieces::{KitScale, icon_button},
    keys,
    motion::{MotionExt as _, dims},
    notes,
    theme::SANS,
    ui::eyebrow,
};

actions!(overlay, [Close]);

/// Sets up the keys that close what is on top. Call once, at start-up.
pub fn init(cx: &mut App) {
    for context in ["Overlay", "Overlay > Input"] {
        keys::bind(cx, context, [("escape", Box::new(Close))]);
    }
}

/// The space under the title bar, for what opens over the rest of the window. A window that
/// draws its own frame counts the shadow round it as its own size.
/// Notes that are up take their strip along the lower edge from it.
pub fn space(window: &Window, cx: &App) -> Size<Pixels> {
    let all = window.viewport_size();
    let whole = window.is_maximized() || window.is_fullscreen();
    let edge = if whole { px(0.) } else { window.client_inset().unwrap_or_default() };
    size(all.width - edge * 2., all.height - edge * 2. - TITLE_BAR_HEIGHT - notes::strip(cx))
}

/// Close this and go back to what was underneath.
pub struct Dismissed;

/// Closes a menu over a drawing when a key does something else. The keys that stand in it reach the
/// drawing past the menu, which hears only of its own.
pub fn closes_with_a_key<T: 'static>(
    menu: &Entity<PopupMenu>,
    back: &FocusHandle,
    cx: &mut Context<T>,
    close: impl Fn(&mut T) + 'static,
) -> Subscription {
    /// Those go up and down in it, choose and close. The last is what has just opened it.
    const OWN: [&str; 7] =
        ["SelectUp", "SelectDown", "SelectLeft", "SelectRight", "Confirm", "Cancel", "OpenMenu"];
    let (menu, back) = (menu.focus_handle(cx), back.clone());
    cx.observe_keystrokes(move |this, event, window, cx| {
        let Some(action) = &event.action else { return };
        if action.name().rsplit("::").next().is_some_and(|name| OWN.contains(&name)) {
            return;
        }
        close(this);
        // What the key has opened keeps the keyboard.
        if menu.contains_focused(window, cx) {
            back.focus(window, cx);
        }
        cx.notify();
    })
}

/// A window over the window: places down the left, and what is chosen on the right.
pub struct Panel {
    pub name: &'static str,
    pub label: &'static str,
    pub title: SharedString,
    pub search: Option<Entity<InputState>>,
    pub nav: Vec<AnyElement>,
    pub actions: Option<AnyElement>,
    pub body: AnyElement,
    pub focus: FocusHandle,
    pub scroll: ScrollHandle,
}

impl Panel {
    pub fn render<T: EventEmitter<Dismissed>>(self, cx: &mut Context<T>) -> AnyElement {
        let name = self.name;
        let (border, popover) = (cx.theme().border, cx.theme().popover);
        let rail = div()
            .w(rems(13.4))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .p_3()
            .border_r_1()
            .border_color(border)
            .child(div().h(px(28.)).px_2().flex().items_center().child(eyebrow(self.label, cx)))
            .children(self.search.map(|search| {
                let muted = cx.theme().muted_foreground;
                div().pb_2().child(
                    Input::new(&search)
                        .small()
                        .cleanable(true)
                        .aria_label("Search")
                        .prefix(div().text_color(muted).child(icon(Icon::Search).size(px(13.)))),
                )
            }))
            .children(self.nav);
        let head = div()
            .h(px(57.))
            .flex_none()
            .pl_6()
            .pr_4()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .id("panel-title")
                    .role(gpui_kit::Role::Heading)
                    .aria_label(self.title.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .children(self.actions)
            .child(
                icon_button("panel-close", Icon::Close, "Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("panel-body")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(self.body),
            )
            .vertical_scrollbar(&self.scroll);
        let card = card(name, self.label, cx)
            .w(rems(54.))
            .h(px(640.))
            .bg(popover)
            .flex()
            .child(rail)
            .child(div().flex_1().min_w_0().h_full().flex().flex_col().child(head).child(body));
        veil(name, card, &self.focus, cx)
    }
}

/// The box something over the window stands in.
pub fn card(name: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    div()
        .id(name)
        .debug_selector(move || name.into())
        .role(gpui_kit::Role::Dialog)
        .aria_label(label)
        .occlude()
        .max_w(relative(0.94))
        .max_h(relative(0.92))
        .overflow_hidden()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_xl()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Dims the window behind a card, holds the keyboard in it, and closes it on Escape
/// or a press outside.
pub fn veil<T: EventEmitter<Dismissed>>(
    name: &'static str,
    card: impl IntoElement + Styled + 'static,
    focus: &FocusHandle,
    cx: &mut Context<T>,
) -> AnyElement {
    let card = card.opens("over-arrives", 6.);
    KitScale(
        notes::window_ground(cx)
            .track_focus(focus)
            .key_context("Overlay")
            .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(Dismissed)))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Dismissed)))
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().foreground)
            .font_family(SANS)
            .text_sm()
            .child(dims("over-dims", cx))
            .child(card)
            .focus_trap(name, focus)
            .into_any_element(),
    )
    .into_any_element()
}

/// A place in the list down the left. The one that is open is filled with ink.
pub fn nav_item(
    id: impl Into<SharedString>,
    glyph: Icon,
    label: &'static str,
    here: bool,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let id = id.into();
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .role(gpui_kit::Role::Tab)
        .aria_label(label)
        .aria_selected(here)
        .tab_index(0)
        .h(px(34.))
        .px_2p5()
        .flex()
        .flex_none()
        .items_center()
        .gap_2p5()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.popover.opacity(0.))
        .font_weight(FontWeight::MEDIUM)
        .map(|el| {
            if here {
                el.bg(theme.primary).text_color(theme.primary_foreground)
            } else {
                el.text_color(theme.muted_foreground)
                    .hover(|s| s.bg(theme.muted).text_color(theme.foreground))
            }
        })
        .focus_visible(|s| s.border_color(theme.ring))
        .child(icon(glyph).size(px(15.)))
        .child(div().truncate().child(label))
}
