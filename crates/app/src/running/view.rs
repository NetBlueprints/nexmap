//! The third side of a project: the plan of what runs, and the same as a sheet and as rooms.

use gpui_kit::{prelude::*, *};
use nexmap_model::{Id, Target};
use nexmap_running::plan::Key;

use super::{
    Face,
    plan::{Plan, PlanEvent},
    rooms::{Rooms, RoomsEvent},
    sheet::{SheetEvent, SheetView},
};
use crate::{editor::Session, ui::Tone};

/// What this asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum RunningEvent {
    GoHome,
    Save,
    Export,
    Compose(Option<Target>),
    ShowDevice(Id),
}

pub struct RunningView {
    session: Entity<Session>,
    plan: Entity<Plan>,
    /// These are made when somebody first goes there.
    sheet: Option<Entity<SheetView>>,
    rooms: Option<Entity<Rooms>>,
    face: Face,
    _events: Vec<Subscription>,
}

impl EventEmitter<RunningEvent> for RunningView {}

impl Focusable for RunningView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match (self.face, &self.sheet, &self.rooms) {
            (Face::Sheet, Some(sheet), _) => sheet.focus_handle(cx),
            (Face::Rooms, _, Some(rooms)) => rooms.focus_handle(cx),
            _ => self.plan.focus_handle(cx),
        }
    }
}

impl RunningView {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let plan = cx.new(|cx| Plan::new(session.clone(), window, cx));
        let events = vec![cx.subscribe_in(&plan, window, |this, _, event: &PlanEvent, window, cx| {
            cx.emit(match event.clone() {
                PlanEvent::GoHome => RunningEvent::GoHome,
                PlanEvent::Save => RunningEvent::Save,
                PlanEvent::Export => RunningEvent::Export,
                PlanEvent::Compose(on) => RunningEvent::Compose(on),
                PlanEvent::ShowDevice(id) => RunningEvent::ShowDevice(id),
                PlanEvent::Go(face) => {
                    let key = this.plan.read(cx).picked().last().cloned();
                    return this.go(face, key, window, cx);
                }
            });
        })];
        Self { session, plan, sheet: None, rooms: None, face: Face::Plan, _events: events }
    }

    pub fn plan(&self) -> &Entity<Plan> {
        &self.plan
    }

    pub fn face(&self) -> Face {
        self.face
    }

    /// The design as a sheet, while that is shown.
    pub fn sheet(&self) -> Option<&Entity<SheetView>> {
        self.sheet.as_ref().filter(|_| self.face == Face::Sheet)
    }

    /// The design as rooms, while that is shown.
    pub fn rooms(&self) -> Option<&Entity<Rooms>> {
        self.rooms.as_ref().filter(|_| self.face == Face::Rooms)
    }

    /// Goes to a view, at something if at anything.
    pub fn go(&mut self, face: Face, key: Option<Key>, window: &mut Window, cx: &mut Context<Self>) {
        match face {
            Face::Plan => {}
            Face::Sheet => {
                let sheet = self.sheet_view(window, cx);
                if let Some(key) = &key {
                    sheet.update(cx, |sheet, cx| sheet.reveal(key, cx));
                }
            }
            Face::Rooms => {
                let picked = self.plan.read(cx).picked().to_vec();
                let picked = key.clone().map_or(picked, |key| vec![key]);
                self.rooms_view(window, cx).update(cx, |rooms, cx| rooms.show(&picked, cx));
            }
        }
        self.face = face;
        if let (Face::Plan, Some(key)) = (face, key) {
            self.plan.update(cx, |plan, cx| plan.reveal(&key, cx));
        }
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn sheet_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<SheetView> {
        if let Some(sheet) = &self.sheet {
            return sheet.clone();
        }
        let session = self.session.clone();
        let sheet = cx.new(|cx| SheetView::new(session, window, cx));
        self._events.push(cx.subscribe_in(&sheet, window, |this, _, event: &SheetEvent, window, cx| {
            match event.clone() {
                SheetEvent::GoHome => cx.emit(RunningEvent::GoHome),
                SheetEvent::Save => cx.emit(RunningEvent::Save),
                SheetEvent::Export => cx.emit(RunningEvent::Export),
                SheetEvent::Go(face, key) => this.go(face, key, window, cx),
                SheetEvent::ShowDevice(id) => cx.emit(RunningEvent::ShowDevice(id)),
            }
        }));
        self.sheet = Some(sheet.clone());
        sheet
    }

    fn rooms_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Rooms> {
        if let Some(rooms) = &self.rooms {
            return rooms.clone();
        }
        let session = self.session.clone();
        let rooms = cx.new(|cx| Rooms::new(session, cx));
        self._events.push(cx.subscribe_in(&rooms, window, |this, _, event: &RoomsEvent, window, cx| {
            match event.clone() {
                RoomsEvent::GoHome => cx.emit(RunningEvent::GoHome),
                RoomsEvent::Save => cx.emit(RunningEvent::Save),
                RoomsEvent::Export => cx.emit(RunningEvent::Export),
                RoomsEvent::Sheet => this.go(Face::Sheet, None, window, cx),
                RoomsEvent::Plan(key) => this.go(Face::Plan, key, window, cx),
            }
        }));
        self.rooms = Some(rooms.clone());
        rooms
    }

    pub fn go_to_rooms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Face::Rooms, None, window, cx);
    }

    pub fn go_to_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Face::Plan, None, window, cx);
    }

    /// Goes to something and brings it into sight.
    pub fn reveal(&mut self, key: &Key, cx: &mut Context<Self>) {
        self.face = Face::Plan;
        self.plan.update(cx, |plan, cx| plan.reveal(key, cx));
    }

    /// Shows what was just taken in from elsewhere.
    pub fn show_added(&mut self, made: &[Id], told: bool, cx: &mut Context<Self>) {
        self.face = Face::Plan;
        self.plan.update(cx, |plan, cx| plan.show_added(made, told, cx));
    }

    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        if let Some(sheet) = &self.sheet {
            sheet.update(cx, |sheet, cx| sheet.set_save_note(note.clone(), cx));
        }
        if let Some(rooms) = &self.rooms {
            rooms.update(cx, |rooms, cx| rooms.set_save_note(note.clone(), cx));
        }
        self.plan.update(cx, |plan, cx| plan.set_save_note(note, cx));
    }

    /// What only the plan can do takes one there first.
    fn in_plan<A: Action>(el: Div, cx: &Context<Self>) -> Div {
        el.on_action(cx.listener(|this, action: &A, window, cx| {
            this.go_to_plan(window, cx);
            let action = action.boxed_clone();
            // Once the plan is there to hear it.
            crate::motion::next_frame(window, move |window, cx| window.dispatch_action(action, cx));
        }))
    }
}

impl Render for RunningView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = match (self.face, &self.sheet, &self.rooms) {
            (Face::Sheet, Some(sheet), _) => sheet.clone().into_any_element(),
            (Face::Rooms, _, Some(rooms)) => rooms.clone().into_any_element(),
            _ => return div().size_full().child(self.plan.clone()),
        };
        let el = div().size_full();
        let el = Self::in_plan::<super::AddService>(el, cx);
        let el = Self::in_plan::<super::AddPeople>(el, cx);
        let el = Self::in_plan::<super::ReadCompose>(el, cx);
        let el = Self::in_plan::<super::JoinTool>(el, cx);
        let el = Self::in_plan::<super::Turn>(el, cx);
        // The sheet answers these itself, and so nothing of them comes up here.
        let el = Self::in_plan::<super::WhatStops>(el, cx);
        let el = Self::in_plan::<super::StartOrder>(el, cx);
        Self::in_plan::<super::Find>(el, cx).child(view)
    }
}
