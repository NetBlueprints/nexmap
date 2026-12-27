//! What a tour needs of the diagram: where things are, and a few things to open.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::{App, Bounds, Context, Div, Window, px, size};
use nexmap_model::{Id, Point};

use super::{panels::PanelEvent, workbench::Workbench};
use crate::tour::mark_at;

/// The device worth showing, and the revision and the veil it was looked for in.
pub(super) type Shown = Option<(u64, Rc<HashSet<Id>>, Option<Id>)>;

impl Workbench {
    /// Something is being dragged, so nothing should be in the way.
    pub(crate) fn has_hands_full(&self, cx: &App) -> bool {
        self.canvas().read(cx).is_dragging()
    }

    /// How many devices are switched off in a stress test.
    pub fn failures(&self, cx: &App) -> usize {
        self.canvas().read(cx).stress.as_ref().map_or(0, |stress| stress.failed.len())
    }

    /// The device with the most links, which is the one worth asking about.
    pub(crate) fn device_to_show(&self, cx: &App) -> Option<Id> {
        let session = self.session().read(cx);
        // Asked for in every frame, and a large design has many links to count.
        let (revision, veil) = (session.editor().revision(), session.veil());
        if let Some((known, under, id)) = &*self.shown.borrow()
            && *known == revision
            && Rc::ptr_eq(under, veil)
        {
            return id.clone();
        }
        let document = session.document();
        let mut links: HashMap<&Id, usize> = HashMap::new();
        for link in document.links.iter() {
            *links.entry(&link.source_id).or_default() += 1;
            if link.target_id != link.source_id {
                *links.entry(&link.target_id).or_default() += 1;
            }
        }
        let drawn = document.devices.iter().filter(|d| session.is_drawn(d));
        let most = drawn.max_by_key(|d| links.get(&d.id)).map(|d| d.id.clone());
        self.shown.replace(Some((revision, veil.clone(), most.clone())));
        most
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

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};
    use nexmap_model::{Device, DeviceType, Document, Id, Link};

    use super::Workbench;
    use crate::editor::Session;

    #[gpui_kit::test]
    fn the_device_with_the_most_links_is_shown_and_looked_for_again_after_an_edit(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::editor::init(cx);
        });
        let mut document = Document::new("Test");
        let layer = document.layers.iter().next().map(|l| l.id.clone()).expect("a layer");
        for id in ["a", "b", "c", "d"] {
            let device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            document.devices.insert(Device { id: id.into(), ..device });
        }
        let link = |to: &str| Link::new("b".into(), to.into(), layer.clone());
        document.links.extend([link("a"), link("c")]);
        let more = [("d", "a"), ("d", "c"), ("d", "b"), ("d", "a")];
        let more = more.map(|(a, b)| Link::new(a.into(), b.into(), layer.clone()));
        let session = cx.new(|_| Session::new(document));
        let (bench, cx) = cx.add_window_view(|window, cx| Workbench::new(session.clone(), window, cx));
        assert_eq!(bench.read_with(cx, |b, cx| b.device_to_show(cx)), Some(Id::from("b")));
        session.update(cx, |s, cx| s.edit("Connect", cx, |d| d.links.extend(more)));
        assert_eq!(bench.read_with(cx, |b, cx| b.device_to_show(cx)), Some(Id::from("d")));
    }
}
