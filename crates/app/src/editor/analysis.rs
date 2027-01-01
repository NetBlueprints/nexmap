//! What NexMap works out about the design. It runs on another thread from a copy,
//! for the newest edit only, so it never holds up typing or dragging.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Task};
use nexmap_engine::{
    HealthReport, Issue, PathRedundancy, analyze_health, path_redundancy,
    rules::{self, Offender, Suggestion, Support, Unmatched, Violation},
    validate,
};
use nexmap_model::{Document, Id};
use nexmap_plan::{
    colour::{ColourBy, ColourView, colour_view},
    reach::{self, Reach},
};
use nexmap_running::plan::Alones;

use super::{
    fixes,
    session::{Event, Session},
};
use crate::ui::Tone;

/// So long the other answers wait for what Lifelines knows. A large design has it a moment after them.
const WAIT: Duration = Duration::from_millis(250);
/// What is said until it is there.
const WEIGHING: &str = "Lifelines is still working out what stops with what. The number may go down.";

/// Up to this many connected devices, a network without backups is as it usually is.
const SMALL: usize = 15;

/// What the soundness of a design says, in words and a colour. It tells what happens when
/// something fails and is no fault, so it is never in the colour of one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Soundness {
    pub tone: Tone,
    pub word: &'static str,
    /// What is worth knowing before the number is taken to heart.
    pub says: Option<&'static str>,
    /// Too little is connected for the number to mean anything.
    pub early: bool,
    /// One router and what a household has. A second one of anything rarely pays there, so
    /// nobody is offered one.
    pub at_home: bool,
}

impl Soundness {
    pub fn of(document: &Document, health: &HealthReport) -> Self {
        let ends: HashSet<&Id> =
            document.links.iter().flat_map(|link| [&link.source_id, &link.target_id]).collect();
        let drawn = document.devices.iter().filter(|d| !d.is_parked());
        let (drawn, joined) =
            drawn.fold((0, 0), |(all, joined), d| (all + 1, joined + usize::from(ends.contains(&d.id))));
        let at_home = nexmap_advice::at_home(document);
        let say = |tone, word| Self { tone, word, says: None, early: false, at_home };
        if joined * 2 < drawn {
            return Self {
                says: Some("Most of the devices are not connected to anything yet."),
                early: true,
                ..say(Tone::Neutral, "Too early to say")
            };
        }
        if health.not_known {
            return Self {
                says: Some("Something is not written down that a device may take with it."),
                early: true,
                ..say(Tone::Neutral, "Not known")
            };
        }
        match health.score {
            80.. => say(Tone::Good, "Sound"),
            _ if at_home => Self {
                says: Some("One router is normal at home, and a second one rarely pays."),
                ..say(Tone::Neutral, "No backup")
            },
            _ if joined <= SMALL => Self {
                says: Some(
                    "Most small networks hang on a box or two, and that is fine. A backup is for what must not stop.",
                ),
                ..say(Tone::Neutral, "No backup")
            },
            60.. => say(Tone::Fair, "Fair"),
            40.. => say(Tone::Warning, "Fragile"),
            _ => say(Tone::Warning, "Weak"),
        }
    }

    /// Whether something would raise it worth the mention.
    pub fn has_advice(&self) -> bool {
        self.tone != Tone::Good && !self.early
    }
}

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
    /// What is left to work out of what Lifelines knows, for the design that it is about.
    weigh: Option<Document>,
    issues: Vec<Issue>,
    health: HealthReport,
    soundness: Soundness,
    no_power: Vec<Id>,
    violations: Vec<Violation>,
    unmatched: Vec<Unmatched>,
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
    pub soundness: Soundness,
    /// Gear in the racks that has no power even now. The checks are about the diagram and do not
    /// name it, so nothing is all clear while there is any.
    pub no_power: Rc<Vec<Id>>,
    pub violations: Rc<Vec<Violation>>,
    /// The rules that find nothing to check, so they are not kept either.
    pub unmatched: Rc<Vec<Unmatched>>,
    pub suggestions: Rc<Vec<Suggestion>>,
    pub colour: Option<Arc<ColourView>>,
    pub path: Option<Rc<Reach>>,
    pub redundancy: Option<PathRedundancy>,
    /// False until the first answers are in.
    pub ready: bool,
    /// The state of the design that the answers are about.
    about: Option<u64>,
    working: Option<Task<()>>,
    weighing: Option<Task<()>>,
    /// Tells the work above to give up.
    stop: Arc<AtomicBool>,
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
                granted: Vec::new(),
                open: Vec::new(),
                not_known: false,
            }),
            soundness: Soundness::default(),
            no_power: Rc::default(),
            violations: Rc::default(),
            unmatched: Rc::default(),
            suggestions: Rc::default(),
            colour: None,
            path: None,
            redundancy: None,
            ready: false,
            about: None,
            working: None,
            weighing: None,
            stop: Arc::default(),
            stale: false,
            _edits: edits,
        };
        this.refresh(cx);
        this
    }

    /// "2 devices in the racks have no power", if so.
    pub fn no_power_words(&self) -> Option<String> {
        match self.no_power.len() {
            0 => None,
            1 => Some("1 device in the racks has no power".into()),
            n => Some(format!("{n} devices in the racks have no power")),
        }
    }

    /// Which state of the design the checks have an answer about. `None` while they work.
    pub fn answered(&self) -> Option<u64> {
        self.about.filter(|_| self.ready && self.working.is_none() && self.weighing.is_none() && !self.stale)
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

    /// What to say of the rules while none is broken.
    pub fn none_broken(&self, document: &Document) -> &'static str {
        match rules::all_checked(document, &self.unmatched) {
            true => "Every rule is kept.",
            false => "No rule is broken.",
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.working.is_some() {
            self.stale = true;
            return;
        }
        self.stale = false;
        let editor = self.session.read(cx).editor();
        let (document, about) = (editor.document().clone(), editor.revision());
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
                this.about = Some(about);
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
        self.soundness = answers.soundness;
        self.no_power = Rc::new(answers.no_power);
        self.violations = Rc::new(answers.violations);
        self.unmatched = Rc::new(answers.unmatched);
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
        self.stop.store(true, Ordering::Relaxed);
        self.weighing = None;
        if let Some(document) = answers.weigh.filter(|_| !self.stale) {
            self.weigh(document, cx);
        }
        cx.notify();
    }

    /// Works out aside what takes others with it, where that takes longer than the rest.
    fn weigh(&mut self, document: Document, cx: &mut Context<Self>) {
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let work = cx.background_spawn(async move {
            let health = health_of(&document, &|| stop.load(Ordering::Relaxed))?;
            Some((Soundness::of(&document, &health), health))
        });
        self.weighing = Some(cx.spawn(async move |this, cx| {
            let Some((soundness, health)) = work.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.weighing = None;
                (this.soundness, this.health) = (soundness, Rc::new(health));
                cx.notify();
            });
        }));
    }
}

/// Health of the drawn network with what Lifelines knows beside it: services, power, and cables in the
/// racks. `None` when `stop` says so.
fn health_of(document: &Document, stop: &(dyn Fn() -> bool + Sync)) -> Option<HealthReport> {
    let mut health = drawn_health(document);
    let points = nexmap_engine::health::single_points(document);
    Alones::of(document, &points, stop)?.add_to(document, &mut health);
    Some(health)
}

fn drawn_health(document: &Document) -> HealthReport {
    let mut health = analyze_health(document);
    health.granted.extend(nexmap_running::net::planned_in_health(document));
    health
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
    let began = Instant::now();
    let known = health_of(document, &|| began.elapsed() > WAIT);
    let weigh = known.is_none().then(|| document.clone());
    let health = known.unwrap_or_else(|| {
        let mut health = drawn_health(document);
        health.granted.push(WEIGHING.into());
        health
    });
    Answers {
        weigh,
        fixes: fixes::labels(document, &issues),
        reasons,
        marks,
        held,
        issues,
        soundness: Soundness::of(document, &health),
        health,
        no_power: nexmap_rack::without_power(document),
        violations,
        unmatched: rules::unmatched(document),
        suggestions: rules::suggest_rules(document),
        colour: ask.colour.map(|by| colour_view(document, by, before)),
        path: ask.path.as_ref().map(|(from, to)| reach::trace(document, from, to)),
        redundancy: ask.redundancy.as_ref().map(|(a, b)| path_redundancy(document, a.as_str(), b.as_str())),
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType, Link};

    use super::*;

    /// A firewall, `switches` in a row behind it, and `desks` on the last of them.
    fn office(switches: usize, desks: usize) -> Document {
        let mut document = Document::new("Office");
        let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
        let mut last = None;
        let mut add = |kind: DeviceType, to: Option<&Id>| {
            let device = Device::new(kind, 0., 0., layer.clone());
            let id = device.id.clone();
            document.devices.insert(device);
            to.map(|to| document.links.insert(Link::new(to.clone(), id.clone(), layer.clone())));
            id
        };
        for i in 0..=switches {
            let kind = if i == 0 { DeviceType::Firewall } else { DeviceType::Switch };
            last = Some(add(kind, last.as_ref()));
        }
        (0..desks).for_each(|_| drop(add(DeviceType::EndUser, last.as_ref())));
        document
    }

    fn of(document: &Document) -> Soundness {
        Soundness::of(document, &analyze_health(document))
    }

    #[test]
    fn a_network_without_backups_is_never_in_the_colour_of_a_fault() {
        let small = office(3, 6);
        assert!(analyze_health(&small).score < 40);
        let said = of(&small);
        assert_eq!((said.tone, said.word), (Tone::Neutral, "No backup"));
        assert!(said.says.is_some() && said.has_advice());
        // A larger one is told in stronger words, and still has done nothing wrong.
        let said = of(&office(4, 30));
        assert_eq!((said.tone, said.word), (Tone::Warning, "Weak"));
        assert!(said.has_advice());
    }

    #[test]
    fn a_drawing_with_hardly_a_link_has_no_verdict_yet() {
        let mut document = office(0, 1);
        assert!(!of(&document).early);
        let loose = document.devices.iter().next().cloned();
        for _ in 0..6 {
            document.devices.extend(loose.clone().map(|d| Device { id: Id::new(), ..d }));
        }
        let said = of(&document);
        assert!(said.early && !said.has_advice(), "one link among eight devices");
    }
}
