//! What a tour needs of the diagram: where things are, and a few things to open.

use gpui_kit::{App, Bounds, Context, Div, Window, px, size};
use nexmap_model::{Id, Point};

use super::{panels::PanelEvent, workbench::Workbench};
use crate::tour::mark_at;

impl Workbench {
    /// Something is being dragged, so nothing should be in the way.
    pub(crate) fn has_hands_full(&self, cx: &App) -> bool {
        self.canvas().read(cx).is_dragging()
    }

    /// How many devices are switched off in a stress test.
    pub(crate) fn failures(&self, cx: &App) -> usize {
        self.canvas().read(cx).stress.as_ref().map_or(0, |stress| stress.failed.len())
    }

    /// The device with the most links, which is the one worth asking about.
    pub(crate) fn device_to_show(&self, cx: &App) -> Option<Id> {
        let session = self.session().read(cx);
        let document = session.document();
        let links =
            |id: &Id| document.links.iter().filter(|l| l.source_id == *id || l.target_id == *id).count();
        let drawn = document.devices.iter().filter(|d| session.is_drawn(d));
        drawn.max_by_key(|d| links(&d.id)).map(|d| d.id.clone())
    }

    /// Opens the library. In a small window the inspector makes room for it.
    pub(crate) fn open_library(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settle(window);
        self.open_left(window.viewport_size().width < px(1040.), cx);
    }

    pub(crate) fn close_panels(&mut self, cx: &mut Context<Self>) {
        self.panel().update(cx, |_, cx| cx.emit(PanelEvent::Close));
    }

    /// Marks on the drawing, in the coordinates of the canvas.
    pub(super) fn tour_marks(&self, cx: &App) -> Div {
        let canvas = self.canvas().read(cx);
        let tile = self.device_to_show(cx).and_then(|id| canvas.scene.node(&id).map(|n| n.tile));
        let view = canvas.viewport();
        mark_at(
            "tour-device",
            tile.map(|tile| {
                let at = view.to_screen(Point { x: tile.x, y: tile.y });
                let (w, h) = (tile.width * view.scale, tile.height * view.scale);
                Bounds {
                    origin: gpui_kit::point(px(at.x as f32), px(at.y as f32)),
                    size: size(px(w as f32), px(h as f32)),
                }
            }),
        )
    }
}
