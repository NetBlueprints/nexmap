//! What NexMap works out about the design. It runs on another thread from a copy,
//! for the newest edit only, so it never holds up typing or dragging.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Task};
use nexmap_engine::{
    HealthReport, Issue, PathRedundancy, analyze_health, path_redundancy,
    rules::{self, Suggestion, Violation},
    validate,
};
use nexmap_model::{Document, Id};
use nexmap_plan::{
    colour::{ColourBy, ColourView, colour_view},
    reach::{self, Reach},
};

use super::session::{Event, Session};

/// The questions that depend on what the person asked.
#[derive(Clone, Default)]
struct Ask {
    colour: Option<ColourBy>,
    path: Option<(Id, Id)>,
    redundancy: Option<(Id, Id)>,
}

struct Answers {
    issues: Vec<Issue>,
    health: HealthReport,
    violations: Vec<Violation>,
    suggestions: Vec<Suggestion>,
    colour: Option<ColourView>,
    path: Option<Reach>,
    redundancy: Option<PathRedundancy>,
}

pub struct Analysis {
    session: Entity<Session>,
    ask: Ask,
    pub issues: Rc<Vec<Issue>>,
    pub health: Rc<HealthReport>,
    pub violations: Rc<Vec<Violation>>,
    pub suggestions: Rc<Vec<Suggestion>>,
    pub colour: Option<Arc<ColourView>>,
    pub path: Option<Rc<Reach>>,
    pub redundancy: Option<PathRedundancy>,
    /// False until the first answers are in.
    pub ready: bool,
    working: Option<Task<()>>,
    /// Something changed while working, so the answers on their way are old.
    stale: bool,
    _edits: Subscription,
}

impl Analysis {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let edits = cx.subscribe(&session, |this, _, event, cx| {
            if matches!(event, Event::Edited) {
                this.refresh(cx);
            }
        });
        let mut this = Self {
            session,
            ask: Ask::default(),
            issues: Rc::default(),
            health: Rc::new(HealthReport {
                issues: Vec::new(),
                score: 100,
                single_points: Vec::new(),
                critical_links: Vec::new(),
                conflicting_links: Vec::new(),
                segments: 0,
                scan_derived: false,
            }),
            violations: Rc::default(),
            suggestions: Rc::default(),
            colour: None,
            path: None,
            redundancy: None,
            ready: false,
            working: None,
            stale: false,
            _edits: edits,
        };
        this.refresh(cx);
        this
    }

    pub fn colour_by(&self) -> Option<ColourBy> {
        self.ask.colour
    }

    pub fn set_colour_by(&mut self, by: Option<ColourBy>, cx: &mut Context<Self>) {
        self.ask.colour = by;
        if self.colour.as_ref().map(|c| c.by) != by {
            self.colour = None;
        }
        self.refresh(cx);
        cx.notify();
    }

    pub fn set_path(&mut self, ends: Option<(Id, Id)>, cx: &mut Context<Self>) {
        if self.ask.path != ends {
            self.ask.path = ends;
            self.path = None;
            self.refresh(cx);
            cx.notify();
        }
    }

    pub fn set_redundancy(&mut self, ends: Option<(Id, Id)>, cx: &mut Context<Self>) {
        if self.ask.redundancy != ends {
            self.ask.redundancy = ends;
            self.redundancy = None;
            self.refresh(cx);
            cx.notify();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.working.is_some() {
            self.stale = true;
            return;
        }
        self.stale = false;
        let document = self.session.read(cx).document().clone();
        let (ask, before) = (self.ask.clone(), self.colour.clone());
        let work = cx.background_spawn(async move { answer(&document, &ask, before.as_deref()) });
        self.working = Some(cx.spawn(async move |this, cx| {
            let answers = work.await;
            let _ = this.update(cx, |this, cx| {
                this.working = None;
                if this.stale {
                    this.refresh(cx);
                }
                this.show(answers, cx);
            });
        }));
    }

    fn show(&mut self, answers: Answers, cx: &mut Context<Self>) {
        self.issues = Rc::new(answers.issues);
        self.health = Rc::new(answers.health);
        self.violations = Rc::new(answers.violations);
        self.suggestions = Rc::new(answers.suggestions);
        // An answer to an earlier question is left out.
        if let Some(colour) = answers.colour.filter(|c| Some(c.by) == self.ask.colour) {
            self.colour = Some(Arc::new(colour));
        }
        if self.ask.path.is_some() && !self.stale {
            self.path = answers.path.map(Rc::new);
        }
        if self.ask.redundancy.is_some() && !self.stale {
            self.redundancy = answers.redundancy;
        }
        self.ready = true;
        cx.notify();
    }
}

fn answer(document: &Document, ask: &Ask, before: Option<&ColourView>) -> Answers {
    Answers {
        issues: validate(document),
        health: analyze_health(document),
        violations: rules::evaluate(document),
        suggestions: rules::suggest_rules(document),
        colour: ask.colour.map(|by| colour_view(document, by, before)),
        path: ask.path.as_ref().map(|(from, to)| reach::trace(document, from, to)),
        redundancy: ask.redundancy.as_ref().map(|(a, b)| path_redundancy(document, a.as_str(), b.as_str())),
    }
}
