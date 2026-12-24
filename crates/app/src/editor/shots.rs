use gpui_kit::AppContext as _;
use nexmap_model::{Device, DeviceType, Document, Id, Link};

use super::{Canvas, Session};
use crate::{frames::Shot, intro::Place, shell::starter};

pub fn shots() -> Vec<Shot> {
    let canvas = |document: fn() -> Document| {
        move |_: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
            let session = cx.new(|_| Session::new(document()));
            cx.new(|cx| Canvas::new(session, cx)).into()
        }
    };
    let mut shots = Vec::from(Shot::both("canvas-office", 1440., 900., canvas(|| starter(Place::Office))));
    shots.extend(Shot::both("canvas-5000", 1440., 900., canvas(large)));
    shots
}

/// A design at the size the app promises to stay smooth at.
fn large() -> Document {
    let mut document = Document::new("Large");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let id = |i: usize| Id::from(format!("d{i}"));
    for i in 0..5000 {
        let (x, y) = ((i % 100) as f64 * 130., (i / 100) as f64 * 110.);
        let device = Device::new(DeviceType::ALL[i % 34].clone(), x, y, layer.clone());
        document.devices.insert(Device { id: id(i), ..device });
    }
    for i in 0..10_000 {
        let (from, step) = (i % 4900, if i < 4900 { 1 } else { 100 });
        document.links.insert(Link::new(id(from), id(from + step), layer.clone()));
    }
    document
}
