//! Which tasks go with what the checks have found, worked out without a window.

use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
};

use nexmap_advice::{Change, Line, Promise, Today, When};
use nexmap_engine::{
    Code, Issue, Key,
    rules::{self, Violation},
};
use nexmap_library::{Lost, Sight, Subject, Task, TaskState, Watch};
use nexmap_model::{Document, Id};
use nexmap_rack::{
    Analysis as Racks, Feed,
    suggestions::{self, Suggestion},
};

use super::words;

/// A task that has not been made yet: its name, what it is about, and what to watch.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    /// What to do.
    pub title: String,
    /// What is wrong, in the words of the finding.
    pub says: String,
    pub object: Option<Id>,
    pub subject: Subject,
    pub left: u32,
}

fn number(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Wish {
    pub fn watch(&self) -> Watch {
        Watch::new(self.subject.clone(), self.says.clone(), self.left)
    }

    /// A task to put one finding right.
    pub fn of(document: &Document, issue: &Issue) -> Self {
        let Key { code, objects, port, address } = Key::of(issue);
        let device = objects.iter().find(|id| document.devices.contains(id.as_str()));
        Self {
            title: words::to_do(document, issue),
            says: issue.message.clone(),
            object: device.or(objects.first()).cloned(),
            subject: Subject {
                kind: Subject::FINDING.into(),
                code: code.as_str().into(),
                objects,
                port,
                address,
                ..Subject::default()
            },
            left: 1,
        }
    }

    /// A task for a line of what helps most. It watches what the line promises and not what it
    /// proposes: another way to the same end counts as well.
    pub fn of_help(line: &Line) -> Self {
        let Promise { when, keeps } = line.promise();
        let left = number(keeps.len());
        let (code, first) = match when {
            When::Device(id) => (Subject::WHEN_DEVICE, Some(id)),
            When::AnyLink => (Subject::WHEN_LINK, None),
            When::Feed(feed) => (Subject::WHEN_FEEDS[feed as usize], None),
        };
        let about = match &line.change {
            Change::Twin(plan) => Some(&plan.device),
            _ => keeps.first(),
        };
        Self {
            title: line.to_do(),
            says: line.today.clone(),
            object: about.cloned(),
            subject: Subject {
                kind: Subject::HOLDS.into(),
                code: code.into(),
                objects: first.into_iter().chain(keeps).collect(),
                ..Subject::default()
            },
            left,
        }
    }

    /// One task for every finding of a kind.
    pub fn of_all(code: Code, count: usize) -> Self {
        let subject =
            Subject { kind: Subject::ALIKE.into(), code: code.as_str().into(), ..Subject::default() };
        Self {
            title: words::to_do_all(code, count),
            says: format!("{}.", code.several()),
            object: None,
            subject,
            left: number(count),
        }
    }

    pub fn of_rule(document: &Document, broken: &Violation) -> Self {
        let subject = Subject { kind: Subject::RULE.into(), code: broken.rule.clone(), ..Subject::default() };
        Self {
            title: words::to_do_rule(document, broken),
            says: format!("{}.", broken.label),
            object: None,
            subject,
            left: rule_left(broken),
        }
    }

    /// A task for a suggestion in the racks.
    pub fn of_racks(document: &Document, suggestion: &Suggestion) -> Self {
        // Only what it cannot be without. What is true of twenty devices goes on when one of
        // them is deleted.
        let things = suggestion.objects.iter().chain(&suggestion.rack);
        let objects: Vec<Id> = things.filter(|id| suggestion.is_about(id)).cloned().collect();
        let mut devices = suggestion.objects.iter().filter(|id| document.devices.contains(id.as_str()));
        let device = devices.next().filter(|_| devices.next().is_none());
        Self {
            title: suggestion.to_do.clone(),
            says: format!("{}. {}", suggestion.title, suggestion.detail),
            object: device.cloned(),
            subject: Subject {
                kind: Subject::RACKS.into(),
                code: suggestion.id.clone(),
                objects,
                ..Subject::default()
            },
            left: number(suggestion.count),
        }
    }
}

fn rule_left(broken: &Violation) -> u32 {
    number(broken.shortfall.unwrap_or(broken.objects.len()).max(1))
}

/// Where a task is found by what it watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Finding,
    Alike,
    Rule,
    Racks,
    InRacks,
    Holds,
}

struct Watched {
    task: usize,
    /// For one finding.
    key: Option<Key>,
}

/// A project's tasks, by what they are about.
#[derive(Default)]
pub struct Index {
    pub tasks: Vec<Task>,
    watched: Vec<Watched>,
    findings: HashMap<(Code, String), Vec<usize>>,
    others: HashMap<(Kind, String), Vec<usize>>,
    /// Tasks not done, in the order of the list.
    open: Vec<usize>,
    /// The same, by the things they are about.
    open_about: HashMap<Id, Vec<usize>>,
}

/// The finding a task watches, if it is one that this version knows.
fn key_of(subject: &Subject) -> Option<Key> {
    let code = Code::from_text(&subject.code).filter(|_| subject.kind == Subject::FINDING)?;
    let (port, address) = (subject.port.clone(), subject.address.clone());
    Some(Key { code, objects: subject.objects.clone(), port, address })
}

/// What a task about something that is to hold asks of the design. Nothing for one that this
/// version cannot read.
fn promise_of(subject: &Subject) -> Option<Promise> {
    let (first, rest) = subject.objects.split_first()?;
    let feed = |code: &str| Subject::WHEN_FEEDS.iter().position(|feed| *feed == code);
    let (when, keeps) = match subject.code.as_str() {
        Subject::WHEN_DEVICE => (When::Device(first.clone()), rest),
        Subject::WHEN_LINK => (When::AnyLink, &subject.objects[..]),
        code => (When::Feed(Feed::BOTH[feed(code)?]), &subject.objects[..]),
    };
    (!keeps.is_empty()).then(|| Promise { when, keeps: keeps.to_vec() })
}

fn kind_of(subject: &Subject) -> Option<Kind> {
    match subject.kind.as_str() {
        Subject::FINDING => Some(Kind::Finding),
        Subject::ALIKE => Some(Kind::Alike),
        Subject::RULE => Some(Kind::Rule),
        Subject::RACKS => Some(Kind::Racks),
        Subject::IN_RACKS => Some(Kind::InRacks),
        Subject::HOLDS => Some(Kind::Holds),
        _ => None,
    }
}

impl Index {
    pub fn new(tasks: Vec<Task>) -> Self {
        let mut this = Self { tasks, ..Self::default() };
        for (i, task) in this.tasks.iter().enumerate() {
            let subject = task.watch.as_ref().map(|w| &w.subject);
            if task.state != TaskState::Done {
                this.open.push(i);
                let of_finding = subject.filter(|s| s.kind == Subject::FINDING);
                let about: HashSet<&Id> =
                    task.object.iter().chain(of_finding.into_iter().flat_map(|s| &s.objects)).collect();
                for id in about {
                    this.open_about.entry(id.clone()).or_default().push(i);
                }
            }
            let Some((subject, kind)) = subject.and_then(|s| Some((s, kind_of(s)?))) else { continue };
            let at = this.watched.len();
            let key = key_of(subject);
            match (&key, kind) {
                (Some(key), _) => {
                    for (code, handle) in key.handles() {
                        this.findings.entry((code, handle.to_owned())).or_default().push(at);
                    }
                }
                // A code from a later version.
                (None, Kind::Finding) => continue,
                (None, _) => this.others.entry((kind, subject.code.clone())).or_default().push(at),
            }
            this.watched.push(Watched { task: i, key });
        }
        this
    }

    /// Whether there is anything to look at the design for.
    pub fn is_watching(&self) -> bool {
        !self.watched.is_empty()
    }

    /// The tasks that are not done.
    pub fn open(&self) -> impl ExactSizeIterator<Item = &Task> {
        self.open.iter().map(|i| &self.tasks[*i])
    }

    /// Every thing that has tasks which are not done, with those tasks. One for all findings
    /// of a kind counts for whatever has such a finding now.
    pub fn by_thing<'a>(&self, found: impl Iterator<Item = &'a Issue>) -> HashMap<Id, Vec<usize>> {
        let mut things = self.open_about.clone();
        let open = |at: &usize| {
            let task = self.watched[*at].task;
            (self.tasks[task].state != TaskState::Done).then_some(task)
        };
        for issue in found {
            let alike = self.others.get(&(Kind::Alike, issue.code.as_str().to_owned()));
            for task in alike.into_iter().flatten().filter_map(open) {
                for id in &issue.objects {
                    let tasks = things.entry(id.clone()).or_default();
                    if !tasks.contains(&task) {
                        tasks.push(task);
                    }
                }
            }
        }
        things
    }

    fn watching(&self, issue: &Issue) -> Vec<usize> {
        let key = Key::of(issue);
        let mut found = Vec::new();
        for (code, handle) in key.handles() {
            for at in self.findings.get(&(code, handle.to_owned())).into_iter().flatten() {
                let is = self.watched[*at].key.as_ref().is_some_and(|key| key.is(issue));
                if is && !found.contains(at) {
                    found.push(*at);
                }
            }
        }
        found
    }

    /// The best of several tasks: one that is still open, and the newest of those.
    fn pick(&self, at: impl IntoIterator<Item = usize>) -> Option<&Task> {
        let tasks = at.into_iter().filter_map(|at| self.tasks.get(self.watched.get(at)?.task));
        tasks.max_by_key(|task| (task.state != TaskState::Done, task.created_at))
    }

    /// The task that watches this finding, or all like it.
    pub fn for_issue(&self, issue: &Issue) -> Option<&Task> {
        let alike = self.others.get(&(Kind::Alike, issue.code.as_str().to_owned()));
        self.pick(self.watching(issue).into_iter().chain(alike.into_iter().flatten().copied()))
    }

    /// The task that watches the same as this one would.
    pub fn same_as(&self, subject: &Subject) -> Option<&Task> {
        let same = |at: &usize| {
            let watch = self.tasks.get(self.watched[*at].task).and_then(|t| t.watch.as_ref());
            watch.is_some_and(|w| w.subject == *subject)
        };
        match key_of(subject) {
            Some(key) => {
                let handles = key.handles();
                let at = handles.iter().flat_map(|(code, handle)| {
                    self.findings.get(&(*code, (*handle).to_owned())).into_iter().flatten()
                });
                self.pick(at.filter(|at| same(at)).copied())
            }
            None => {
                let kind = kind_of(subject)?;
                let at = self.others.get(&(kind, subject.code.clone())).into_iter().flatten();
                // Many fail the same way, and each has devices of its own.
                self.pick(at.filter(|at| kind != Kind::Holds || same(at)).copied())
            }
        }
    }

    pub fn for_rule(&self, rule: &str) -> Option<&Task> {
        self.pick(self.others.get(&(Kind::Rule, rule.to_owned())).into_iter().flatten().copied())
    }

    pub fn for_suggestion(&self, id: &str) -> Option<&Task> {
        self.pick(self.others.get(&(Kind::Racks, id.to_owned())).into_iter().flatten().copied())
    }

    /// What was found of the subject of each task, now that the checks have settled. A task
    /// is left out when nothing certain can be said, and when it would change nothing.
    pub fn look(&self, seen: &Seen) -> Vec<(Id, Sight)> {
        let Seen { document, issues, violations, racks } = seen;
        let mut left = vec![0usize; self.watched.len()];
        let mut alike: HashMap<Code, usize> = HashMap::new();
        for issue in issues.iter().copied().flatten() {
            *alike.entry(issue.code).or_default() += 1;
            for at in self.watching(issue) {
                left[at] += 1;
            }
        }
        // Which checks had nothing to go by, gathered once for all the tasks.
        let limits: Vec<Issue> = issues
            .iter()
            .copied()
            .flatten()
            .filter(|i| matches!(i.code, Code::MoreFindings | Code::InvalidSubnet | Code::Ipv6Subnet))
            .cloned()
            .collect();
        let settled = |code: Code| code.is_settled(document, &limits);
        // The tests for these are made once for all of them, and only if there are any.
        let today = Today::new(document);
        // A rule that finds nothing to check any more is not kept.
        let unmatched = OnceCell::new();
        let finds_nothing =
            |rule: &str| unmatched.get_or_init(|| rules::unmatched(document)).iter().any(|u| u.rule == rule);
        let judge = |at: usize, watch: &Watch| -> Option<Sight> {
            let subject = &watch.subject;
            match kind_of(subject)? {
                Kind::Finding => {
                    let key = self.watched[at].key.as_ref()?;
                    match left[at] {
                        0 if key.is_gone(document) => Some(Sight::Lost(Lost::Gone)),
                        0 => settled(key.code).then_some(Sight::Left(0)),
                        n => Some(Sight::Left(number(n))),
                    }
                }
                Kind::Alike => {
                    let code = Code::from_text(&subject.code)?;
                    match alike.get(&code) {
                        Some(n) => Some(Sight::Left(number(*n))),
                        None => settled(code).then_some(Sight::Left(0)),
                    }
                }
                Kind::Rule => match violations.iter().find(|v| v.rule == subject.code) {
                    Some(broken) => Some(Sight::Left(rule_left(broken))),
                    None if is_kept(document, &subject.code) && !finds_nothing(&subject.code) => {
                        Some(Sight::Left(0))
                    }
                    None => Some(Sight::Lost(Lost::RuleOff)),
                },
                Kind::Racks => {
                    // The racks may not have been looked at yet.
                    let racks = racks.as_ref()?;
                    let there = |id: &Id| {
                        document.racks.contains(id.as_str()) || document.devices.contains(id.as_str())
                    };
                    match racks.suggestions.iter().find(|s| s.id == subject.code) {
                        Some(found) => Some(Sight::Left(number(found.count.max(1)))),
                        None if !subject.objects.iter().all(there) => Some(Sight::Lost(Lost::Gone)),
                        None => suggestions::is_settled(document, &racks.racks, &subject.code)
                            .then_some(Sight::Left(0)),
                    }
                }
                Kind::Holds => Some(match promise_of(subject).map(|promise| today.left(&promise))? {
                    Some(left) => Sight::Left(number(left)),
                    None => Sight::Lost(Lost::Gone),
                }),
                Kind::InRacks => {
                    let racks = racks.as_ref()?;
                    let device = subject.objects.first()?;
                    if !document.devices.contains(device.as_str()) {
                        return Some(Sight::Lost(Lost::Gone));
                    }
                    let found = racks.suggestions.iter().find(|s| s.id == subject.code);
                    let still = found.is_some_and(|found| found.objects.contains(device));
                    Some(Sight::Left(still.into()))
                }
            }
        };
        let news = self.watched.iter().enumerate().filter_map(|(at, watched)| {
            let task = self.tasks.get(watched.task)?;
            let sight = judge(at, task.watch.as_ref()?)?;
            task.seen(sight, 0).is_some().then(|| (task.id.clone(), sight))
        });
        news.collect()
    }
}

/// Whether a rule is kept an eye on in this design.
fn is_kept(document: &Document, rule: &str) -> bool {
    let custom = document.custom_rules.get(rule).is_some_and(rules::is_checkable);
    let known = || rules::BuiltIn::ALL.iter().any(|b| b.id() == rule);
    custom || (known() && document.invariants.iter().any(|r| r == rule))
}

/// Everything that was found in a design, all of it about the same state.
pub struct Seen<'a> {
    pub document: &'a Document,
    pub issues: [&'a [Issue]; 2],
    pub violations: &'a [Violation],
    /// `None` until the racks have been looked at.
    pub racks: Option<&'a Racks>,
}

/// The one finding about a device that some words are certainly about, for a task that is
/// typed by hand. `None` unless exactly one fits.
pub fn meant<'a>(words: &str, device: &Id, issues: impl Iterator<Item = &'a Issue>) -> Option<&'a Issue> {
    let words: Vec<String> = words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let says = |any: &[&str]| any.iter().any(|w| words.iter().any(|word| word == w));
    let fits = |code: Code| match code {
        Code::DuplicateIp | Code::InvalidIp | Code::InvalidCidr | Code::IpOutsideSubnet => {
            says(&["address", "addresses", "ip"])
        }
        Code::UnnamedDevice | Code::DuplicateName => says(&["name", "rename", "names"]),
        Code::DisconnectedDevice | Code::CabledNotDrawn => {
            says(&["connect", "link", "links", "uplink", "join", "wire", "patch"])
        }
        Code::SinglePointOfFailure => {
            says(&["backup", "redundant", "redundancy", "spare", "failover"])
                || (says(&["second"]) && says(&["switch", "router", "firewall", "path", "link", "uplink"]))
        }
        Code::RackCollision | Code::RackOverflow | Code::RackTooDeep | Code::RackDepthClash => {
            says(&["move", "rack"])
        }
        _ => false,
    };
    let mut found = issues.filter(|issue| issue.objects.contains(device) && fits(issue.code));
    found.next().filter(|_| found.next().is_none())
}

/// The same for a second power supply, which only the racks know about.
pub fn meant_in_racks(words: &str, device: &Id, racks: &Racks) -> Option<Subject> {
    const ONE_FEED: &str = "single-corded";
    let words = words.to_lowercase();
    let says = |any: &[&str]| any.iter().any(|w| words.contains(w));
    let fits = says(&["power supply", "psu", "power feed", "feed"])
        && says(&["second", "redundant", "backup", "both", "other", "2nd"]);
    let found = racks.suggestions.iter().find(|s| s.id == ONE_FEED && s.objects.contains(device))?;
    fits.then(|| Subject {
        kind: Subject::IN_RACKS.into(),
        code: found.id.clone(),
        objects: vec![device.clone()],
        ..Subject::default()
    })
}
