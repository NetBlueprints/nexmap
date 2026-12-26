//! Where things are in the window, by name, for a tour to point at.

use std::{cell::RefCell, collections::HashMap};

use gpui_kit::{prelude::FluentBuilder as _, *};

type Places = HashMap<SharedString, Bounds<Pixels>>;

/// The places of the last frame, and those of the one being drawn.
#[derive(Default)]
struct Marks(RefCell<(Places, Places)>);

impl Global for Marks {}

/// Begins a frame: what was found while drawing the last one is what there is.
pub fn turn(cx: &mut App) {
    let marks = cx.default_global::<Marks>().0.get_mut();
    marks.0 = std::mem::take(&mut marks.1);
}

/// Where something was in the last frame, in the window. `None` if none of it was in sight.
pub fn found(id: &str, cx: &App) -> Option<Bounds<Pixels>> {
    cx.try_global::<Marks>()?.0.borrow().0.get(id).copied()
}

/// Everything that has a mark in the last frame, for whoever writes a script.
pub fn names(cx: &App) -> Vec<SharedString> {
    let Some(marks) = cx.try_global::<Marks>() else { return Vec::new() };
    let mut names: Vec<_> = marks.0.borrow().0.keys().cloned().collect();
    names.sort();
    names
}

/// Where something is in the frame being drawn, as far as that has got.
pub(super) fn drawing(id: &str, cx: &App) -> Option<Bounds<Pixels>> {
    cx.try_global::<Marks>()?.0.borrow().1.get(id).copied()
}

/// Remembers where its parent is, for a tour and for the tests. It takes no room and no
/// clicks.
pub fn mark(id: impl Into<SharedString>) -> impl IntoElement {
    let id = id.into();
    let selector = id.to_string();
    let place = canvas(
        move |bounds, window, cx| {
            let seen = bounds.intersect(&window.content_mask().bounds);
            // A sliver at the edge of a list is nothing to point at, and half of a long list is.
            let enough = |seen: Pixels, all: Pixels| seen > px(0.) && (seen >= all * 0.6 || seen > px(80.));
            if enough(seen.size.width, bounds.size.width)
                && enough(seen.size.height, bounds.size.height)
                && let Some(marks) = cx.try_global::<Marks>()
            {
                marks.0.borrow_mut().1.insert(id, seen);
            }
        },
        |_, (), _, _| {},
    );
    div().absolute().inset_0().debug_selector(move || selector).child(place.size_full())
}

/// Puts a mark on something that takes no children.
pub fn marked(id: &'static str, what: impl IntoElement) -> Div {
    div().relative().flex_none().child(what).child(mark(id))
}

/// Marks a part of a drawing, by where it is within its parent.
pub fn mark_at(id: &'static str, at: Option<Bounds<Pixels>>) -> Div {
    div().absolute().when_some(at, |el, at| {
        el.left(at.origin.x).top(at.origin.y).w(at.size.width).h(at.size.height).child(mark(id))
    })
}
