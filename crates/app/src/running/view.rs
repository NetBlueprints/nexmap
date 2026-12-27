//! The third side of a project: the plan of what runs, and the same as rooms.

use gpui_kit::{prelude::*, *};
use nexmap_model::{Id, Target};
use nexmap_running::plan::Key;

use super::{
    plan::{Plan, PlanEvent},
    rooms::{Rooms, RoomsEvent},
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
    /// Made when somebody first goes there.
    rooms: Option<Entity<Rooms>>,
    in_rooms: bool,
    _events: Vec<Subscription>,
}

impl EventEmitter<RunningEvent> for RunningView {}

impl Focusable for RunningView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.rooms {
            Some(rooms) if self.in_rooms => rooms.focus_handle(cx),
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
                PlanEvent::Rooms => return this.go_to_rooms(window, cx),
            });
        })];
        Self { session, plan, rooms: None, in_rooms: false, _events: events }
    }

    pub fn plan(&self) -> &Entity<Plan> {
        &self.plan
    }

    /// The design as rooms, once somebody has been there.
    pub fn rooms(&self) -> Option<&Entity<Rooms>> {
        self.rooms.as_ref().filter(|_| self.in_rooms)
    }

    pub fn go_to_rooms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rooms.is_none() {
            let session = self.session.clone();
            let rooms = cx.new(|cx| Rooms::new(session, cx));
            self._events.push(cx.subscribe_in(&rooms, window, |this, _, event: &RoomsEvent, window, cx| {
                match event.clone() {
                    RoomsEvent::GoHome => cx.emit(RunningEvent::GoHome),
                    RoomsEvent::Save => cx.emit(RunningEvent::Save),
                    RoomsEvent::Export => cx.emit(RunningEvent::Export),
                    RoomsEvent::Plan(key) => {
                        this.go_to_plan(window, cx);
                        if let Some(key) = key {
                            this.reveal(&key, cx);
                        }
                    }
                }
            }));
            self.rooms = Some(rooms);
        }
        let picked = self.plan.read(cx).picked().to_vec();
        if let Some(rooms) = &self.rooms {
            rooms.update(cx, |rooms, cx| rooms.show(&picked, cx));
        }
        self.in_rooms = true;
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub fn go_to_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.in_rooms = false;
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Goes to something and brings it into sight.
    pub fn reveal(&mut self, key: &Key, cx: &mut Context<Self>) {
        self.in_rooms = false;
        self.plan.update(cx, |plan, cx| plan.reveal(key, cx));
    }

    /// Shows what was just taken in from elsewhere.
    pub fn show_added(&mut self, made: &[Id], cx: &mut Context<Self>) {
        self.in_rooms = false;
        self.plan.update(cx, |plan, cx| plan.show_added(made, cx));
    }

    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        if let Some(rooms) = &self.rooms {
            rooms.update(cx, |rooms, cx| rooms.set_save_note(note.clone(), cx));
        }
        self.plan.update(cx, |plan, cx| plan.set_save_note(note, cx));
    }
}

impl RunningView {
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
        match &self.rooms {
            Some(rooms) if self.in_rooms => {
                let el = div().size_full();
                let el = Self::in_plan::<super::AddService>(el, cx);
                let el = Self::in_plan::<super::AddPeople>(el, cx);
                let el = Self::in_plan::<super::ReadCompose>(el, cx);
                let el = Self::in_plan::<super::WhatStops>(el, cx);
                let el = Self::in_plan::<super::JoinTool>(el, cx);
                let el = Self::in_plan::<super::Turn>(el, cx);
                Self::in_plan::<super::Find>(el, cx).child(rooms.clone())
            }
            _ => div().size_full().child(self.plan.clone()),
        }
    }
}
