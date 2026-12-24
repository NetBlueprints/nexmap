//! The racks of a design as pictures, for showing rather than changing.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{IntoElement, Styled as _, canvas, px};
use nexmap_model::{Document, Id};
use nexmap_rack::{Side, faceplate::Detail, layout::UNIT_MM};

use super::{
    floor::{Faces, Floor},
    paint::{self, Look},
};

pub struct Racks {
    floor: Rc<Floor>,
    faces: Rc<RefCell<Faces>>,
}

impl Racks {
    pub fn new(document: &Document) -> Self {
        Self { floor: Rc::new(Floor::new(document)), faces: Rc::default() }
    }

    /// The racks in the order they stand.
    pub fn ids(&self) -> &[Id] {
        &self.floor.racks
    }

    /// One rack, as large as fits, with the names of its gear beside it.
    pub fn picture(&self, index: usize, side: Side) -> impl IntoElement + use<> {
        let (floor, faces) = (self.floor.clone(), self.faces.clone());
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let mut look = Look { side, only: Some(index), names: true, cables: true, ..Look::plain() };
                // The designer leaves room below for its tools. There are none here.
                let mut room = bounds;
                room.size.height += px(44.);
                look.view = paint::fit(&floor, &look, room);
                look.detail = Detail::Low.for_zoom(look.view.scale * UNIT_MM);
                paint::paint(&floor, None, &look, &mut faces.borrow_mut(), bounds, window, cx);
            },
        )
        .size_full()
    }
}
