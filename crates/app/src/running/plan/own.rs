//! Pictures that people gave their services, in place of our symbol. Any shape and any
//! colours: each is shown whole on a plate of the same size. They come through the one way
//! there is for pictures, [`crate::pictures`], and nothing here opens one.

use std::collections::HashMap;

use gpui_kit::{
    App, BorderStyle, Bounds, Corners, Div, Hsla, Pixels, Window, component::ActiveTheme as _, div, fill,
    point, prelude::*, px, quad, size,
};
use nexmap_model::{Document, Id, Picture};

use crate::{
    pictures::{self, Place, Small},
    theme::Signal,
};

/// Sides that small copies are made at. One in between is drawn from the next larger, so that
/// a zoom does not have a copy made for each of its steps.
const SIDES: [f32; 7] = [16., 24., 32., 48., 72., 112., 160.];

/// The pictures of a design, by their ids.
#[derive(Default)]
pub struct Pictures {
    known: HashMap<Id, Picture>,
    /// The list they were read from, to know when it is another.
    from: Option<std::sync::Arc<Vec<serde_json::Value>>>,
    used: usize,
}

impl Pictures {
    /// Reads them again if there may be others.
    pub fn follow(&mut self, document: &Document) {
        let used = document.services.iter().filter(|s| s.picture_id.is_some()).count();
        let same = self.from.as_ref().is_some_and(|from| std::sync::Arc::ptr_eq(from, &document.assets));
        if !same || used != self.used {
            self.known = document.pictures_of_services();
            (self.from, self.used) = (Some(document.assets.clone()), used);
        }
    }

    /// A picture for a place of this side, once there is a copy of it.
    pub fn get(&self, id: &Id, side: f32, window: &mut Window, cx: &mut App) -> Option<Own> {
        let picture = self.known.get(id)?;
        let side = SIDES.into_iter().find(|s| *s >= side).unwrap_or(SIDES[SIDES.len() - 1]);
        let ground = pictures::ground(cx.theme().popover);
        let place = Place { room: (side, side), ground: Some(ground) };
        pictures::look(picture, place, window, cx).ready().map(Own)
    }
}

/// A picture ready to draw.
#[derive(Clone)]
pub struct Own(Small);

impl Own {
    /// Paints it where a symbol would be. `show` is how far it stands out; one that is off is grey.
    pub fn paint(
        &self,
        area: Bounds<Pixels>,
        show: f32,
        node: Hsla,
        off: bool,
        window: &mut Window,
        cx: &App,
    ) {
        let theme = cx.theme();
        let area = area.dilate(px(1.));
        let radius = px((f32::from(area.size.width) * 0.2).clamp(2., 8.));
        let plate = self.0.plate().unwrap_or(theme.popover);
        window.paint_quad(quad(area, radius, plate, px(1.), theme.input, BorderStyle::Solid));
        let (w, h) = self.0.shape();
        let fit = f32::from(area.size.width) * 0.8 / w.max(h).max(1.);
        let (w, h) = (px(w * fit), px(h * fit));
        let within = Bounds { origin: area.center() - point(w / 2., h / 2.), size: size(w, h) };
        let _ = window.paint_image(within, within, Corners::default(), self.0.image().clone(), 0, off);
        let veil = if off { 0.45 } else { 1. - show };
        if veil > 0. {
            window.paint_quad(fill(area, theme.popover.opacity(veil * 0.9)).corner_radii(radius));
        }
        // The light our own symbols have in them.
        let r = (area.size.width * 0.1).max(px(1.6));
        let at = area.bottom_right() - point(r * 0.9, r * 0.9);
        let spot = |r: Pixels| Bounds { origin: at - point(r, r), size: size(r * 2., r * 2.) };
        window.paint_quad(fill(spot(r + px(1.2)), theme.popover).corner_radii(r + px(1.2)));
        window.paint_quad(fill(spot(r), node).corner_radii(r));
    }

    /// The same as an element, for the panels.
    pub fn element(&self, side: f32, cx: &App) -> Div {
        let theme = cx.theme();
        let (w, h) = self.0.shape();
        let fit = side * 0.8 / w.max(h).max(1.);
        let r = (side * 0.1).max(1.6);
        div()
            .relative()
            .flex_none()
            .size(px(side))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px((side * 0.2).clamp(2., 8.)))
            .border_1()
            .border_color(theme.input)
            .bg(self.0.plate().unwrap_or(theme.popover))
            .child(gpui_kit::img(self.0.image().clone()).w(px(w * fit)).h(px(h * fit)))
            .child(
                div()
                    .absolute()
                    .right(px(-r * 0.4))
                    .bottom(px(-r * 0.4))
                    .size(px(r * 2. + 2.4))
                    .rounded_full()
                    .bg(theme.popover)
                    .p(px(1.2))
                    .child(div().size_full().rounded_full().bg(Signal::of(cx).spark)),
            )
    }
}
