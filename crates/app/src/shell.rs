//! The main window: the opening the first time, then the open project.

use gpui_kit::{
    component::{Theme, ThemeMode},
    *,
};
use nexmap_model::{Device, DeviceType, Document, Link};

use crate::{
    editor::{Canvas, Session},
    intro::{Finished, Intro, Look, Place},
};

enum Stage {
    Intro(Entity<Intro>),
    Project(Entity<Canvas>),
}

pub struct Shell {
    stage: Stage,
    _intro_events: Option<Subscription>,
}

impl Shell {
    /// Starts with the opening.
    pub fn first_launch(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let intro = cx.new(|cx| Intro::new(window, cx));
        let events = cx.subscribe_in(&intro, window, |this, _, Finished(choices), window, cx| {
            match choices.look {
                Look::Light => Theme::change(ThemeMode::Light, Some(window), cx),
                Look::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
                Look::System => Theme::sync_system_appearance(Some(window), cx),
            }
            this.open(starter(choices.place), window, cx);
        });
        Self { stage: Stage::Intro(intro), _intro_events: Some(events) }
    }

    /// Starts with a project already open.
    pub fn with_project(document: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self { stage: Stage::Project(Self::canvas(document, cx)), _intro_events: None };
        this.focus(window, cx);
        this
    }

    pub fn open(&mut self, document: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.stage = Stage::Project(Self::canvas(document, cx));
        self._intro_events = None;
        self.focus(window, cx);
        cx.notify();
    }

    pub fn is_open(&self) -> bool {
        matches!(self.stage, Stage::Project(_))
    }

    fn canvas(document: Document, cx: &mut Context<Self>) -> Entity<Canvas> {
        let session = cx.new(|_| Session::new(document));
        cx.new(|cx| Canvas::new(session, cx))
    }

    fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Stage::Project(canvas) = &self.stage {
            canvas.focus_handle(cx).focus(window, cx);
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(match &self.stage {
            Stage::Intro(intro) => intro.clone().into_any_element(),
            Stage::Project(canvas) => canvas.clone().into_any_element(),
        })
    }
}

/// A small first drawing to suit what the person said they look after.
pub fn starter(place: Place) -> Document {
    use DeviceType as T;
    let (name, rows): (&str, Vec<Vec<(DeviceType, &str)>>) = match place {
        Place::Home => (
            "Home network",
            vec![
                vec![(T::Isp, "Internet")],
                vec![(T::Router, "Router")],
                vec![
                    (T::AccessPoint, "Wi-Fi"),
                    (T::Laptop, "Laptop"),
                    (T::Nas, "Storage"),
                    (T::Printer, "Printer"),
                ],
            ],
        ),
        Place::Office => (
            "Office network",
            vec![
                vec![(T::Isp, "Internet")],
                vec![(T::Firewall, "FW-1")],
                vec![(T::Switch, "SW-1")],
                vec![
                    (T::AccessPoint, "AP-1"),
                    (T::EndUser, "Desk 1"),
                    (T::IpPhone, "Phone 1"),
                    (T::Server, "Files"),
                    (T::Printer, "Printer"),
                ],
            ],
        ),
        Place::Campus => (
            "Campus network",
            vec![
                vec![(T::Isp, "Internet")],
                vec![(T::Firewall, "FW-1")],
                vec![(T::Router, "Core")],
                vec![(T::Switch, "North"), (T::Switch, "East"), (T::Switch, "South"), (T::Switch, "West")],
            ],
        ),
        Place::DataCentre => (
            "Data centre",
            vec![
                vec![(T::Router, "Border")],
                vec![(T::Switch, "Spine 1")],
                vec![
                    (T::Switch, "Leaf 1"),
                    (T::Switch, "Leaf 2"),
                    (T::Switch, "Leaf 3"),
                    (T::Storage, "Storage"),
                ],
            ],
        ),
        Place::Learning => (
            "My first network",
            vec![
                vec![(T::Router, "Router")],
                vec![(T::Switch, "Switch")],
                vec![(T::EndUser, "Computer A"), (T::EndUser, "Computer B")],
            ],
        ),
    };

    let mut document = Document::new(name);
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    let mut parent = None;
    for (y, row) in rows.into_iter().enumerate() {
        let left = -(row.len() as f64 - 1.) * 70.;
        let mut first = None;
        for (x, (kind, label)) in row.into_iter().enumerate() {
            let device = Device::new(kind, left + x as f64 * 140., y as f64 * 120., layer.clone());
            let id = device.id.clone();
            document.devices.insert(Device { name: label.into(), ..device });
            if let Some(parent) = &parent {
                document.links.insert(Link::new(Clone::clone(parent), id.clone(), layer.clone()));
            }
            first.get_or_insert(id);
        }
        parent = first;
    }
    document
}
