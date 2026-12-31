//! Parts of the screen that keep what they drew.
//!
//! Turning the room changes the picture for every frame, but not the library or
//! the inspector beside it. As views of their own they are drawn again only
//! when the designer has changed.

use std::{collections::HashSet, rc::Rc, sync::Arc, time::Instant};

use gpui_kit::{prelude::FluentBuilder as _, *};

use nexmap_model::Id;
use nexmap_rack::{Feed, Side, solid::Room};

use super::super::{
    floor::{Floor, Work},
    paint::Lit,
    view::{Lens, RackDesigner},
};
use crate::helps::Proposed;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Room,
    Library,
    Inspector,
}

struct Part {
    designer: WeakEntity<RackDesigner>,
    which: Which,
    shown: Option<Shown>,
}

/// Everything in the picture that is not the camera. While it stays the same,
/// so does the picture.
#[derive(PartialEq)]
struct Shown {
    room: Known<Arc<Room>>,
    floor: Known<Rc<Floor>>,
    work: Option<Known<Rc<Work>>>,
    lit: Option<Known<Rc<Lit>>>,
    trace: Option<Instant>,
    failure: Option<(Feed, Instant)>,
    proposed: Option<Known<Arc<Proposed>>>,
    helps_open: bool,
    selection: HashSet<Id>,
    found: Vec<Id>,
    chosen: Vec<Id>,
    rack: Option<Id>,
    side: Side,
    lens: Lens,
    flags: [bool; 5],
}

/// Something shared, compared by which one it is. Held on to, so that a new one
/// cannot turn up at the address of an old one.
struct Known<T>(T);

impl<T: std::ops::Deref> PartialEq for Known<T> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(&raw const *self.0, &raw const *other.0)
    }
}

impl Shown {
    fn of(this: &RackDesigner, cx: &App) -> Self {
        Self {
            room: Known(this.space.room.clone()),
            floor: Known(this.floor.clone()),
            work: this.work.clone().map(Known),
            lit: this.placing.as_ref().map(|p| Known(p.lit.clone())),
            trace: this.trace.as_ref().map(|(.., at)| *at),
            failure: this.failure,
            proposed: this.proposed.now().cloned().map(Known),
            helps_open: this.helps.read(cx).is_open(),
            selection: this.session.read(cx).selection().clone(),
            found: this.found.iter().map(|f| f.device.clone()).collect(),
            chosen: this.chosen_cables(),
            rack: this.rack.clone(),
            side: this.side,
            lens: this.lens,
            flags: [this.names, this.cables, this.single, this.space.panels, this.space.doors],
        }
    }
}

impl Render for Part {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let which = self.which;
        let drawn = self.designer.update(cx, |this, cx| match which {
            Which::Room => this.picture(cx).into_any_element(),
            Which::Library => this.render_library(cx).into_any_element(),
            Which::Inspector => this.render_inspector(cx).into_any_element(),
        });
        // Tests tell by this whether the inspector is up to date.
        let chosen = match (which, self.designer.upgrade()) {
            (Which::Inspector, Some(designer)) => designer.read(cx).chosen(cx).len(),
            _ => 0,
        };
        div()
            .size_full()
            .when(which == Which::Inspector, |el| {
                el.debug_selector(move || format!("rack-inspector-{chosen}"))
            })
            .when_some(drawn.ok(), |el, drawn| el.child(drawn))
    }
}

/// The three parts, made when the room is first shown.
pub(super) struct Parts {
    room: Entity<Part>,
    library: Entity<Part>,
    inspector: Entity<Part>,
}

impl Parts {
    fn new(cx: &mut Context<RackDesigner>) -> Self {
        let designer = cx.entity();
        let mut part = |which| {
            cx.new(|cx| {
                // What is kept is out of date as soon as the designer changes. The
                // picture takes longer to draw, so it looks at what changed.
                cx.observe(&designer, |this: &mut Part, designer, cx| {
                    if this.which == Which::Room {
                        let shown = Some(Shown::of(designer.read(cx), cx));
                        if shown == this.shown {
                            return;
                        }
                        this.shown = shown;
                    }
                    cx.notify();
                })
                .detach();
                Part { designer: designer.downgrade(), which, shown: None }
            })
        };
        Self { room: part(Which::Room), library: part(Which::Library), inspector: part(Which::Inspector) }
    }
}

fn kept(part: &Entity<Part>) -> AnyElement {
    part.clone().cached(StyleRefinement::default().size_full()).into_any_element()
}

impl RackDesigner {
    fn parts(&mut self, cx: &mut Context<Self>) -> &Parts {
        self.space.parts.get_or_insert_with(|| Parts::new(cx))
    }

    pub(super) fn kept_picture(&mut self, cx: &mut Context<Self>) -> AnyElement {
        kept(&self.parts(cx).room)
    }

    pub(in crate::rack) fn show_library(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.space.on { kept(&self.parts(cx).library) } else { self.render_library(cx).into_any_element() }
    }

    pub(in crate::rack) fn show_inspector(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.space.on {
            kept(&self.parts(cx).inspector)
        } else {
            self.render_inspector(cx).into_any_element()
        }
    }

    /// Only the picture has changed.
    pub(super) fn redraw_room(&self, cx: &mut Context<Self>) {
        match &self.space.parts {
            Some(parts) => parts.room.update(cx, |_, cx| cx.notify()),
            None => cx.notify(),
        }
    }
}
