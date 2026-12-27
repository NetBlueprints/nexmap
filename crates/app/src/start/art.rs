//! The pictures on the choices. They are drawn from the designs themselves, so what is
//! on a card is what is in the project.

use std::{cell::RefCell, collections::HashMap, fmt::Write as _, rc::Rc, sync::Arc};

use gpui_kit::{
    AnyElement, App, Image, ImageFormat, IntoElement as _, ObjectFit, ParentElement as _, Styled as _,
    StyledImage as _, component::ActiveTheme as _, div, img, px,
};
use nexmap_art::{Detail, Device, Theme, VIEW, hex, model, model_svg_parts};
use nexmap_engine::LengthUnit;
use nexmap_export::services::{self, PlanOptions};
use nexmap_plan::templates;
use nexmap_rack::{
    catalogue::RackKind,
    rooms::{self, Ready},
};
use nexmap_running::examples::Example;

use super::view::both_sides;
use crate::{
    home::sketch::{Sketch, sketch},
    rack::RackRow,
};

/// By what it is of, since a network and a room can go by one name.
type Cached<T> = RefCell<HashMap<(Of, &'static str), Rc<T>>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Of {
    Template,
    Ready,
    Empty,
}

thread_local! {
    /// Each made once, when it is first shown.
    static SKETCHES: Cached<Sketch> = RefCell::default();
    static ROWS: Cached<RackRow> = RefCell::default();
    static SCENES: RefCell<HashMap<bool, Arc<Image>>> = RefCell::default();
}

fn row(key: (Of, &'static str), make: impl FnOnce() -> RackRow) -> Rc<RackRow> {
    ROWS.with_borrow_mut(|all| all.entry(key).or_insert_with(|| Rc::new(make())).clone())
}

fn drawn(key: (Of, &'static str), make: impl FnOnce() -> Option<Sketch>) -> AnyElement {
    let found = SKETCHES.with_borrow_mut(|all| {
        if let Some(sketch) = all.get(&key) {
            return Some(sketch.clone());
        }
        let sketch = Rc::new(make()?);
        all.insert(key, sketch.clone());
        Some(sketch)
    });
    found.map_or_else(|| div().into_any_element(), |s| sketch(s).into_any_element())
}

/// The large picture of a rack design: a row of racks.
pub fn hall(most: f64) -> AnyElement {
    rooms::room("data-centre-row").map_or_else(|| div().into_any_element(), |r| room(Ready::Room(r), most))
}

/// By name, and whether it is for a dark page. Nothing for one that could not be drawn.
type Pictures = RefCell<HashMap<(&'static str, bool), Option<Arc<Image>>>>;

thread_local! {
    static RUNS: Pictures = RefCell::default();
}

/// The plan of an example that says what runs on its machines.
pub fn runs(example: Example, cx: &App) -> AnyElement {
    let dark = cx.theme().is_dark();
    let made = || {
        let ground = if dark { [0x17; 3] } else { [0xfa; 3] };
        let options = PlanOptions { ground: Some(ground), ..PlanOptions::default() };
        let made = services::png(&example.document(), &options, 0.8).ok()?;
        Some(Arc::new(Image::from_bytes(ImageFormat::Png, made.bytes)))
    };
    let picture = RUNS.with_borrow_mut(|all| all.entry((example.name(), dark)).or_insert_with(made).clone());
    div()
        .size_full()
        .p_2()
        .flex()
        .justify_center()
        .overflow_hidden()
        .children(picture.map(|image| img(image).h(px(184.)).object_fit(ObjectFit::Contain)))
        .into_any_element()
}

/// A ready-made network.
pub fn template(key: &'static str) -> AnyElement {
    drawn((Of::Template, key), || Sketch::of(&templates::build(key)?))
}

/// The diagram of a room.
pub fn diagram_of(ready: Ready) -> AnyElement {
    drawn((Of::Ready, ready.key()), || Sketch::of(&both_sides(ready, LengthUnit::default())?))
}

/// The racks of something ready-made, `most` pixels to a unit.
pub fn room(ready: Ready, most: f64) -> AnyElement {
    row((Of::Ready, ready.key()), || RackRow::new(&ready.document(LengthUnit::default()), true))
        .picture(most)
        .into_any_element()
}

pub fn empty(kind: &'static RackKind, most: f64) -> AnyElement {
    let made = || {
        let mut document = rooms::empty_rack(kind);
        // A bracket is small, so it is drawn near the floor, where it can be large.
        for id in document.racks.ids().cloned().collect::<Vec<_>>() {
            let near = |r: &mut nexmap_model::Rack| {
                r.floor_mm = nexmap_rack::mounting::bracket(r).map(|_| 60.);
            };
            document.racks.update(id.as_str(), near);
        }
        RackRow::new(&document, false)
    };
    row((Of::Empty, kind.key), made).picture(most).into_any_element()
}

pub fn empty_room(most: f64) -> AnyElement {
    row((Of::Empty, "room"), || RackRow::new(&rooms::empty_room(), false)).picture(most).into_any_element()
}

/// The devices in the large picture: which, the middle of each, and its size.
const DEVICES: [(Device, f32, f32, f32); 8] = [
    (Device::Isp, 300., 46., 92.),
    (Device::Firewall, 300., 134., 84.),
    (Device::Switch, 300., 222., 96.),
    (Device::Server, 146., 178., 92.),
    (Device::AccessPoint, 454., 178., 88.),
    (Device::Laptop, 470., 290., 84.),
    (Device::EndUser, 130., 290., 88.),
    (Device::IpPhone, 300., 312., 78.),
];
const LINKS: [(usize, usize); 7] = [(0, 1), (1, 2), (2, 3), (2, 4), (4, 5), (2, 6), (2, 7)];
const SCENE: (f32, f32) = (600., 356.);

/// A small network, standing on the page, `tall` pixels high.
pub fn network(tall: f32, cx: &App) -> AnyElement {
    let dark = cx.theme().is_dark();
    let image = SCENES.with_borrow_mut(|all| all.entry(dark).or_insert_with(|| scene(dark)).clone());
    let picture = img(image).w(px(tall * SCENE.0 / SCENE.1)).h(px(tall)).object_fit(ObjectFit::Contain);
    div().flex().justify_center().child(picture).into_any_element()
}

fn scene(dark: bool) -> Arc<Image> {
    let theme = if dark { Theme::Dark } else { Theme::Light };
    let (line, spark) = if dark {
        ([0x5c, 0x5c, 0x5c], [0x4d, 0x8d, 0xff])
    } else {
        ([0xa3, 0xa3, 0xa3], [0x1d, 0x5f, 0xe0])
    };
    let (width, height) = SCENE;
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {width} {height}">"#,
        width * 2.,
        height * 2.
    );
    let middle = |i: usize| (DEVICES[i].1, DEVICES[i].2);
    // Writing to a string cannot fail.
    for (n, (a, b)) in LINKS.into_iter().enumerate() {
        let ((ax, ay), (bx, by)) = (middle(a), middle(b));
        let dash = if (a, b) == (4, 5) { r#" stroke-dasharray="5 5""# } else { "" };
        let _ = write!(
            svg,
            r#"<path d="M{ax} {ay}L{bx} {by}" stroke="{}" stroke-width="1.6" fill="none"{dash}/>"#,
            hex(line)
        );
        if n < 4 {
            // Traffic on its way.
            let (x, y) = (ax + (bx - ax) * 0.52, ay + (by - ay) * 0.52);
            let _ = write!(svg, r#"<circle cx="{x}" cy="{y}" r="3.4" fill="{}"/>"#, hex(spark));
        }
    }
    for (device, x, y, side) in DEVICES {
        let parts = model_svg_parts(model(device, Detail::Medium), theme, VIEW / side);
        let _ = write!(
            svg,
            r#"<g transform="translate({} {}) scale({})">{parts}</g>"#,
            x - side / 2.,
            y - side / 2.,
            side / VIEW
        );
    }
    svg.push_str("</svg>");
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
}
