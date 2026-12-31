//! The racks of a design as pictures, for showing rather than changing.

use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
};

use gpui_kit::{IntoElement, Styled as _, canvas, px};
use nexmap_model::{Document, Id};
use nexmap_rack::{Side, faceplate::Detail, layout::UNIT_MM};

use super::{
    floor::{Faces, Floor, Work},
    paint::{self, Look},
};

pub struct Racks {
    floor: Rc<Floor>,
    /// Where the cables run, once a rack is shown.
    work: OnceCell<Rc<Work>>,
    faces: Rc<RefCell<Faces>>,
}

impl Racks {
    pub fn new(document: &Document) -> Self {
        Self { floor: Rc::new(Floor::new(document)), work: OnceCell::new(), faces: Rc::default() }
    }

    /// The racks in the order they stand.
    pub fn ids(&self) -> &[Id] {
        &self.floor.racks
    }

    /// One rack with its cables, as large as fits, with the names of its gear beside it.
    pub fn picture(&self, index: usize, side: Side) -> impl IntoElement + use<> {
        let (floor, faces) = (self.floor.clone(), self.faces.clone());
        let work = self.work.get_or_init(|| Rc::new(Work::new(&floor.document, None, None))).clone();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                // Others are looking on, and a score is for whoever works on it.
                let mut look = Look {
                    side,
                    only: Some(index),
                    names: true,
                    health: false,
                    cables: true,
                    ..Look::plain()
                };
                // The designer leaves room below for its tools. There are none here.
                let mut room = bounds;
                room.size.height += px(44.);
                look.view = paint::fit(&floor, Some(&work), &look, room);
                look.detail = Detail::Low.for_zoom(look.view.scale * UNIT_MM);
                paint::paint(&floor, Some(&work), &look, &mut faces.borrow_mut(), bounds, window, cx);
            },
        )
        .size_full()
    }
}

/// The most racks a small picture shows. More could not be told apart.
const MOST: usize = 8;

/// A design cut down to what a small picture of its racks needs.
pub fn cut_down(document: &Document) -> Document {
    let racks: Vec<Id> =
        nexmap_rack::racks_in_order(document).into_iter().take(MOST).map(|r| r.id.clone()).collect();
    let mut small = Document::new("");
    small.racks.extend(document.racks.iter().filter(|r| racks.contains(&r.id)).cloned());
    small.devices.extend(
        document.devices.iter().filter(|d| d.rack_id.as_ref().is_some_and(|r| racks.contains(r))).cloned(),
    );
    // Racks in different areas stand apart in the picture too.
    small.locations = document.locations.clone();
    small
}

/// Racks standing in a row, small: the cover of a rack design, or a starting point.
pub struct RackRow {
    floor: Floor,
    /// Only when the cables are shown.
    work: Option<Work>,
    faces: RefCell<Faces>,
}

impl RackRow {
    pub fn new(document: &Document, cables: bool) -> Self {
        let work = cables.then(|| Work::new(document, None, None));
        Self { floor: Floor::new(document), work, faces: RefCell::default() }
    }

    /// The racks at the foot of the element, with a unit at most `most` pixels high.
    pub fn picture(self: Rc<Self>, most: f64) -> impl IntoElement + use<> {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let faces = &mut self.faces.borrow_mut();
                paint::row(&self.floor, self.work.as_ref(), faces, most, bounds, window, cx);
            },
        )
        .size_full()
    }
}
