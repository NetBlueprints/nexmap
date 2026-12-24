//! What NexMap works out about the design. It runs on another thread from a copy,
//! for the newest edit only, so it never holds up typing or dragging.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Task};
use nexmap_engine::{
    HealthReport, Issue, PathRedundancy, analyze_health, path_redundancy,
    rules::{self, Offender, Suggestion, Support, Violation},
    validate,
};
use nexmap_model::{Document, Id};
use nexmap_plan::{
    colour::{ColourBy, ColourView, colour_view},
    reach::{self, Reach},
};

use super::{
    fixes,
    session::{Event, Session},
};

/// The questions that depend on what the person asked.
#[derive(Clone, Default)]
struct Ask {
    colour: Option<ColourBy>,
    path: Option<(Id, Id)>,
    redundancy: Option<(Id, Id)>,
}

/// What the rules say about the devices on the drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleMarks {
    pub broken: HashSet<Id>,
    /// Devices that a rule kept now could not lose.
    pub holds: HashMap<Id, Support>,
}

/// The last answer about what holds up the rules, and a fingerprint of what it
/// depends on. It is the slowest to work out, and moving things does not change it.
type Held = (u64, Arc<HashMap<Id, Support>>);

struct Answers {
    fixes: Vec<Option<&'static str>>,
    reasons: HashMap<String, Vec<Offender>>,
    marks: RuleMarks,
    held: Held,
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
    /// What the button beside each finding says, in the same order.
    pub fixes: Rc<Vec<Option<&'static str>>>,
    /// Why the first devices to break each rule do, by the rule's id.
    pub reasons: Rc<HashMap<String, Vec<Offender>>>,
    pub marks: Rc<RuleMarks>,
    held: Option<Held>,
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
            fixes: Rc::default(),
            reasons: Rc::default(),
            marks: Rc::default(),
            held: None,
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
        let held = self.held.clone();
        let work = cx.background_spawn(async move { answer(&document, &ask, before.as_deref(), held) });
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
        self.fixes = Rc::new(answers.fixes);
        self.reasons = Rc::new(answers.reasons);
        if *self.marks != answers.marks {
            self.marks = Rc::new(answers.marks);
        }
        self.held = Some(answers.held);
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

/// What the devices that hold up a rule depend on: the rules, what each device is,
/// and which are joined. Not names of links, addresses or places.
fn fingerprint(document: &Document) -> u64 {
    let mut hash = DefaultHasher::new();
    document.invariants.hash(&mut hash);
    document.enforced_rules.hash(&mut hash);
    for rule in document.custom_rules.iter() {
        (rule.id.as_str(), rule.kind.as_str(), &rule.from_role, &rule.to_role).hash(&mut hash);
        rule.min.to_bits().hash(&mut hash);
    }
    for device in document.devices.iter() {
        (device.id.as_str(), device.device_type.as_str(), &device.role).hash(&mut hash);
    }
    for link in document.links.iter() {
        (link.source_id.as_str(), link.target_id.as_str()).hash(&mut hash);
    }
    hash.finish()
}

fn answer(document: &Document, ask: &Ask, before: Option<&ColourView>, held: Option<Held>) -> Answers {
    /// Devices listed under a broken rule.
    const EXPLAINED: usize = 40;
    let issues = validate(document);
    let violations = rules::evaluate(document);
    let reasons = violations
        .iter()
        .map(|v| {
            let few = &v.objects[..v.objects.len().min(EXPLAINED)];
            (v.rule.clone(), rules::explain_objects(document, v, few))
        })
        .collect();
    let print = fingerprint(document);
    let held = held
        .filter(|(before, _)| *before == print)
        .unwrap_or_else(|| (print, Arc::new(rules::supports(document, &violations))));
    let marks = RuleMarks {
        broken: violations.iter().flat_map(|v| v.objects.iter().cloned()).collect(),
        holds: held.1.as_ref().clone(),
    };
    Answers {
        fixes: fixes::labels(document, &issues),
        reasons,
        marks,
        held,
        issues,
        health: analyze_health(document),
        violations,
        suggestions: rules::suggest_rules(document),
        colour: ask.colour.map(|by| colour_view(document, by, before)),
        path: ask.path.as_ref().map(|(from, to)| reach::trace(document, from, to)),
        redundancy: ask.redundancy.as_ref().map(|(a, b)| path_redundancy(document, a.as_str(), b.as_str())),
    }
}
