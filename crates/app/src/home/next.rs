//! What next: the few most useful things to do over all projects, each with the reason.
//!
//! It is worked out from what the library knows already, and opens no file for it. The same
//! library on the same day always gives the same answer. The order is that of [`Step`], and
//! docs/guide/library.md tells it to people: change both together.
//!
//! Every task and project is only weighed. Words are made for the few that are shown.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use nexmap_library::{Fault, Milestone, Priority, Project, PutAway, Status, Subject, Task, TaskState};
use nexmap_model::Id;
use nexmap_rack::suggestions::short;
use time::Date;

use super::{
    clock::Clock,
    data::{Snapshot, count, day},
    drawer::Tab,
};
use crate::watch;

// Beside this file and not below it: a folder of this name reads like somebody's own to the
// check for private paths.
#[cfg(test)]
#[path = "next_tests.rs"]
mod tests;
#[path = "next_view.rs"]
mod view;

pub use view::{Place, lines};

/// Lines there are at most.
const MOST: usize = 5;
/// Lines of one project, as long as there are others that have something.
const OF_ONE: usize = 2;
/// Tasks with a date of their own come up this long before it.
const WEEK: i64 = 7;
/// Milestones, due dates and warranties come up this long before. What has been left alone
/// longer than this is not on anyone's mind.
const MONTH: i64 = 30;
/// Files that are named one by one. More are most likely on a disk that is not connected.
const MISSING: usize = 2;

/// Why something is on the list, the most pressing first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    /// Work that could be lost.
    AtRisk,
    /// Past its date, due today, or marked urgent.
    Now,
    /// What a date that comes closer is waiting for.
    Ahead,
    /// Started, and left alone for more than a week. One at a time.
    Left,
    /// Dates that are in the design.
    Design,
    /// What would be good to tie up. One at a time.
    Loose,
}

impl Step {
    /// Whether one of these is enough for a day. What is not pressing must not fill the list.
    fn is_single(self) -> bool {
        matches!(self, Self::Left | Self::Loose)
    }
}

/// What the button of a line does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Open,
    /// Opens the project and shows this in it.
    OpenAt(Id),
    /// Asks where the file is.
    Find,
    ShowMissing,
    Details(Tab),
    /// Asks for a date for the project.
    Date,
    MoveMilestone(Milestone),
    MarkLive,
    /// Makes this copy a project of its own.
    Separate(PathBuf),
}

/// What can be ticked at the front of a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Tick {
    Task(Box<Task>),
    Milestone(Milestone),
}

/// One thing to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub step: Step,
    /// What it is known by when it is put away, and how it is now. Neither has a name in it.
    pub key: String,
    pub mark: String,
    pub project: Id,
    /// What to do.
    pub what: String,
    /// The reason, in a few words.
    pub why: String,
    pub verb: &'static str,
    pub act: Act,
    pub tick: Option<Tick>,
}

/// The project to go on with when nothing is waiting.
#[derive(Clone, Debug, PartialEq)]
pub struct GoOn {
    pub project: Id,
    pub what: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Next {
    pub lines: Vec<Line>,
    /// Something is left out, because there is more than fits.
    pub more: bool,
    /// What is put away until tomorrow and would be here.
    pub away: Vec<String>,
    pub go_on: Option<GoOn>,
}

/// A day that a project works towards.
#[derive(Clone, Copy)]
struct Goal<'a> {
    on: Date,
    /// Absent for the date of the project itself.
    milestone: Option<&'a Milestone>,
}

enum About<'a> {
    Draft {
        saved_at: i64,
    },
    Missing {
        all: usize,
    },
    Task {
        task: &'a Task,
        goal: Option<Goal<'a>>,
    },
    Milestone(&'a Milestone),
    /// The project's own date has come.
    Due(Date),
    Fault {
        fault: &'a Fault,
        more: u32,
        goal: Option<Goal<'a>>,
    },
    GoOn,
    Warranties(Vec<&'a nexmap_library::Warranty>),
    Finished,
    Copy(&'a nexmap_library::CopyFile),
    NoDate,
}

/// Something that may be shown, and where it stands. Within a step the first number
/// decides, then the second.
struct Found<'a> {
    step: Step,
    rank: (i32, i32),
    project: &'a Project,
    /// Where it was in its project's list.
    place: usize,
    about: About<'a>,
}

fn days(date: Date) -> i32 {
    date.to_julian_day()
}

/// The more urgent has the lower number.
fn urgency(priority: Priority) -> i32 {
    -(priority as i32)
}

/// What of a project is known to be needed for all of its lines.
struct Sight<'a> {
    project: &'a Project,
    tasks: Vec<&'a Task>,
    milestones: Vec<&'a Milestone>,
    /// The first day it works towards. One that has passed counts for a month.
    goal: Option<Goal<'a>>,
}

impl<'a> Sight<'a> {
    fn of(project: &'a Project, tasks: Vec<&'a Task>, milestones: Vec<&'a Milestone>, today: Date) -> Self {
        let due = project.due.map(|on| Goal { on, milestone: None });
        let stops = milestones.iter().filter_map(|m| Some(Goal { on: m.due?, milestone: Some(m) }));
        let near = |goal: &Goal| (goal.on - today).whole_days().abs() <= MONTH;
        // The date of the project itself says more than a milestone on the same day.
        let goal = due.into_iter().chain(stops).filter(near).min_by_key(|goal| goal.on);
        let goal = goal.filter(|_| !matches!(project.status, Status::Live | Status::Archived));
        Self { project, tasks, milestones, goal }
    }

    /// When something was last done with it here.
    fn touched(&self) -> i64 {
        self.project.opened_at.unwrap_or(self.project.added_at)
    }

    /// Everything about it that could be on the list, in no order.
    fn look(&self, clock: &Clock, into: &mut Vec<Found<'a>>) {
        let project = self.project;
        // What was archived has had its day.
        if project.status == Status::Archived {
            return;
        }
        let (today, before) = (clock.today, into.len());
        let ahead = |date: Date| (date - today).whole_days();
        let find = |step, rank, place, about| Found { step, rank, project, place, about };
        let finished = project.status == Status::Live;
        if let Some(due) = project.due.filter(|due| !finished && ahead(*due) <= 0) {
            into.push(find(Step::Now, (urgency(Priority::Normal), days(due)), 0, About::Due(due)));
        }
        // The date is not a secret, and all the rest is.
        if project.locked {
            return;
        }
        for (place, milestone) in self.milestones.iter().enumerate().filter(|_| !finished) {
            let Some(due) = milestone.due.filter(|due| ahead(*due) <= 0) else { continue };
            let about = About::Milestone(milestone);
            into.push(find(Step::Now, (urgency(Priority::Normal), days(due)), place, about));
        }
        let left_alone = (today - clock.date(self.touched())).whole_days();
        let faults = &project.ahead.faults;
        // What has a task, also one that a person has ticked, is told by that task.
        let mut told: Vec<&Subject> = Vec::new();
        let looks_for_faults = faults.wrong > 0 || faults.parts.is_some();
        for (place, task) in self.tasks.iter().enumerate() {
            if looks_for_faults && let Some(watch) = &task.watch {
                told.push(&watch.subject);
            }
            if task.state == TaskState::Done {
                continue;
            }
            let own = task.due.filter(|due| ahead(*due) <= WEEK);
            let goal = self.goal.filter(|goal| task.due.is_none_or(|due| goal.on < due));
            let with = |goal| About::Task { task, goal };
            let watched = i32::from(task.watch.is_none());
            into.push(match (own, goal) {
                (Some(due), _) if ahead(due) <= 0 => {
                    find(Step::Now, (urgency(task.priority), days(due)), place, with(None))
                }
                (None, _) if task.priority == Priority::Urgent && task.due.is_none() => {
                    find(Step::Now, (urgency(task.priority), i32::MAX), place, with(None))
                }
                (_, Some(goal)) => {
                    let rank = (days(goal.on), urgency(task.priority) * 2 + watched);
                    find(Step::Ahead, rank, place, with(Some(goal)))
                }
                (Some(due), None) => {
                    let rank = (days(due), urgency(task.priority) * 2 + watched);
                    find(Step::Ahead, rank, place, with(None))
                }
                _ if task.state == TaskState::Doing && left_alone > WEEK => {
                    find(Step::Left, (0, urgency(task.priority)), place, with(None))
                }
                _ if task.question().is_some() => find(Step::Loose, (0, 0), place, with(None)),
                _ if task.priority == Priority::High => find(Step::Loose, (1, 0), place, with(None)),
                _ => continue,
            });
        }
        let is_told = |fault: &Fault| {
            told.iter().any(|told| {
                **told == fault.subject || (told.kind == Subject::ALIKE && told.code == fault.subject.code)
            })
        };
        let fault = faults.first.iter().find(|fault| !is_told(fault));
        let parts = faults.parts.iter().find(|fault| !is_told(fault));
        if let (Some(goal), Some(one)) = (self.goal, fault.or(parts)) {
            // Something wrong is as good as a task of high priority, and comes before it.
            let (as_task, more) = match fault {
                Some(_) => (Priority::High, faults.wrong.saturating_sub(1)),
                None => (Priority::Normal, 0),
            };
            let about = About::Fault { fault: one, more, goal: Some(goal) };
            into.push(find(Step::Ahead, (days(goal.on), urgency(as_task) * 2 - 1), 0, about));
        } else if let Some(fault) = fault.filter(|_| project.status != Status::Idea) {
            let about = About::Fault { fault, more: faults.wrong.saturating_sub(1), goal: None };
            into.push(find(Step::Loose, (5, 0), 0, about));
        }
        let soon: Vec<_> =
            project.ahead.warranties.iter().filter(|w| (-WEEK..=MONTH).contains(&ahead(w.ends))).collect();
        if let Some(first) = soon.first() {
            into.push(find(Step::Design, (days(first.ends), 0), 0, About::Warranties(soon)));
        }
        let (all, open) = (project.tasks as usize, project.open_tasks as usize);
        let under_way = matches!(project.status, Status::Designing | Status::InReview | Status::Building);
        if project.status == Status::Building && all > 0 && open == 0 && into.len() == before {
            into.push(find(Step::Loose, (2, 0), 0, About::Finished));
        }
        let has_goal = project.due.is_some() || self.milestones.iter().any(|m| m.due.is_some());
        if under_way && !has_goal && all >= 3 && open > 0 && open * 2 <= all {
            into.push(find(Step::Loose, (4, 0), 0, About::NoDate));
        }
        // Only when nothing else brings the project up.
        if under_way && open > 0 && into.len() == before && (WEEK + 1..=MONTH).contains(&left_alone) {
            into.push(find(Step::Left, (1, 0), 0, About::GoOn));
        }
    }
}

/// A date in a sentence: "on Tuesday".
fn on(date: Date, today: Date) -> String {
    match (date - today).whole_days() {
        -1 => "yesterday".into(),
        0 => "today".into(),
        1 => "tomorrow".into(),
        -6..=6 => format!("on {}", date.weekday()),
        _ => format!("on {}", day(date, today)),
    }
}

/// What somebody typed, as a sentence.
fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '?', '!', '\u{2026}', ':']) { text.into() } else { format!("{text}.") }
}

fn left(open: u32) -> String {
    if open == 1 { "1 task is left".into() } else { format!("{} are left", count(open as usize, "task")) }
}

fn reads(name: &str) -> String {
    format!("\u{201c}{}\u{201d}", name.trim())
}

/// A short number for words, which are not kept where a later password could not reach them.
fn digest(text: &str) -> String {
    let hash = text
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

impl Goal<'_> {
    /// "Harbour office is due on Tuesday." or "Harbour office. Install day is on Tuesday."
    fn says(&self, project: &Project, today: Date) -> String {
        let past = self.on < today;
        let when = on(self.on, today);
        match self.milestone {
            Some(milestone) => {
                let is = if past { "was planned for" } else { "is" };
                let when = if past { when.trim_start_matches("on ") } else { &when };
                format!("{}. {} {is} {when}.", project.name, short(&milestone.title))
            }
            None => format!("{} {} due {when}.", project.name, if past { "was" } else { "is" }),
        }
    }
}

impl Found<'_> {
    fn key(&self) -> String {
        let id = &self.project.id;
        match &self.about {
            About::Draft { .. } => format!("draft:{id}"),
            About::Missing { all } if *all > MISSING => "missing".into(),
            About::Missing { .. } => format!("missing:{id}"),
            About::Task { task, .. } => format!("task:{}", task.id),
            About::Milestone(milestone) => format!("milestone:{}", milestone.id),
            About::Due(_) => format!("due:{id}"),
            About::Fault { .. } => format!("fault:{id}"),
            About::GoOn => format!("go-on:{id}"),
            About::Warranties(_) => format!("warranty:{id}"),
            About::Finished => format!("finished:{id}"),
            About::Copy(copy) => format!("copy:{}", digest(&copy.path.to_string_lossy())),
            About::NoDate => format!("no-date:{id}"),
        }
    }

    /// How it is now, as far as that would bring it back.
    fn mark(&self) -> String {
        let project = self.project;
        match &self.about {
            About::Draft { saved_at } => saved_at.to_string(),
            About::Missing { all } => all.to_string(),
            About::Task { task, .. } => {
                let due = task.due.map(|due| due.to_string()).unwrap_or_default();
                let mark = format!("{due} {} {}", task.priority.word(), task.state.word());
                // How far it is stays behind the password.
                match task.left().filter(|_| !project.protected) {
                    Some((left, of)) => format!("{mark} {left}/{of}"),
                    None => mark,
                }
            }
            About::Milestone(milestone) => milestone.due.map(|due| due.to_string()).unwrap_or_default(),
            About::Due(due) => format!("{due} {}", project.status.word()),
            About::Fault { fault, .. } => digest(&fault.to_do),
            About::GoOn => project.opened_at.unwrap_or_default().to_string(),
            About::Warranties(days) => {
                let ends: Vec<_> = days.iter().map(|w| format!("{} {}", w.ends, w.devices)).collect();
                digest(&ends.join(" "))
            }
            About::Finished | About::NoDate => format!("{} {}", project.open_tasks, project.tasks),
            About::Copy(_) => String::new(),
        }
    }

    fn line(&self, clock: &Clock) -> Line {
        let (project, today) = (self.project, clock.today);
        let name = &project.name;
        let opened = || on(clock.date(project.opened_at.unwrap_or(project.added_at)), today);
        let mut tick = None;
        let (what, why, verb, act) = match &self.about {
            About::Draft { saved_at } => (
                format!("Recover {name}."),
                format!("Work from {} was not saved.", since(&on(clock.date(*saved_at), today))),
                "Recover",
                Act::Open,
            ),
            About::Missing { all } if *all > MISSING => (
                format!("Look for {} that are not where they were.", count(*all, "file")),
                "Perhaps a disk is not connected.".into(),
                "Show them",
                Act::ShowMissing,
            ),
            About::Missing { .. } => (
                format!("Find the file of {name}."),
                "It is not where it was. It may have been moved or renamed.".into(),
                "Find it",
                Act::Find,
            ),
            About::Task { task, goal } => {
                tick = Some(Tick::Task(Box::new((*task).clone())));
                let mut why = match (goal, task.due) {
                    (Some(goal), _) => goal.says(project, today),
                    (None, Some(due)) if due < today => format!("{name}. It was due {}.", on(due, today)),
                    (None, Some(due)) => format!("{name}. It is due {}.", on(due, today)),
                    (None, None) if self.step == Step::Left => {
                        format!("Started, but {name} has not been open since {}.", since(&opened()))
                    }
                    (None, None) => match (watch::question(task), task.priority) {
                        (None, Priority::Urgent) => format!("{name}. It is marked urgent."),
                        (None, Priority::High) => format!("{name}. It has a high priority, and no date."),
                        _ => format!("{name}."),
                    },
                };
                if let Some(question) = watch::question(task) {
                    why = format!("{why} {question}");
                } else if let Some((left, of)) = task.left().filter(|(left, of)| left < of) {
                    why = format!("{why} {left} of {of} are left.");
                }
                let act = match &task.object {
                    // What is gone cannot be shown, and the question is with the tasks.
                    Some(object) if !project.missing && task.question().is_none() => {
                        Act::OpenAt(object.clone())
                    }
                    _ => Act::Details(Tab::Tasks),
                };
                (sentence(&task.title), why, "Show", act)
            }
            About::Milestone(milestone) => {
                tick = Some(Tick::Milestone((*milestone).clone()));
                let due = milestone.due.unwrap_or(today);
                if due < today {
                    (
                        format!("Tick {}, or give it a new date.", reads(&milestone.title)),
                        format!("{name}. It was planned for {}.", on(due, today).trim_start_matches("on ")),
                        "New date",
                        Act::MoveMilestone((*milestone).clone()),
                    )
                } else {
                    let rest = match project.open_tasks {
                        0 => String::new(),
                        open => format!(" {}.", capital(&left(open))),
                    };
                    (
                        format!("{} is today.", reads(&milestone.title)),
                        format!("{name}.{rest}"),
                        "Show",
                        Act::Details(Tab::About),
                    )
                }
            }
            About::Due(due) => {
                let past = *due < today;
                let was = format!("It {} due {}", if past { "was" } else { "is" }, on(*due, today));
                if project.locked {
                    (format!("Look at {name}."), format!("{was}."), "Open", Act::Open)
                } else if project.tasks > 0 && project.open_tasks == 0 {
                    (
                        format!("Mark {name} as live, or give it a new date."),
                        format!("{was}, and every task is done."),
                        "Mark it live",
                        Act::MarkLive,
                    )
                } else {
                    let rest = match project.open_tasks {
                        0 => String::new(),
                        open => format!(", and {}", left(open)),
                    };
                    if past {
                        let what = format!("Give {name} a new date, or mark it as live.");
                        (what, format!("{was}{rest}."), "New date", Act::Date)
                    } else {
                        (format!("Finish {name}."), format!("{was}{rest}."), "Open", Act::Open)
                    }
                }
            }
            About::Fault { fault, more, goal } => {
                let mut why = match goal {
                    Some(goal) => goal.says(project, today),
                    None => format!("{name}. The checks found it when it was saved last."),
                };
                match more {
                    0 => {}
                    1 => why.push_str(" One more thing is wrong."),
                    more => why.push_str(&format!(" {more} more things are wrong.")),
                }
                let act = fault.object.clone().map_or(Act::Open, Act::OpenAt);
                (sentence(&fault.to_do), why, "Show", act)
            }
            About::GoOn => (
                format!("Go on with {name}."),
                format!("{}, and you opened it last {}.", capital(&left(project.open_tasks)), opened()),
                "Go on",
                Act::Open,
            ),
            About::Warranties(all) => {
                let (what, why) = warranties(all, today);
                let first = all.first().map(|w| w.device.clone()).unwrap_or_default();
                (what, format!("{name}. {why}"), "Show", Act::OpenAt(first))
            }
            About::Finished => {
                let done = match project.tasks {
                    1 => "Its one task is done".to_owned(),
                    all => format!("All {all} tasks are done"),
                };
                (
                    format!("Mark {name} as live, or add what is left."),
                    format!("{done}, and it still says {}.", project.status.label()),
                    "Mark it live",
                    Act::MarkLive,
                )
            }
            About::Copy(copy) => {
                let file = |path: &std::path::Path| {
                    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                };
                (
                    format!("Make {} a project of its own.", file(&copy.path)),
                    format!("It is a copy of {}, so both are the same project.", file(&copy.original)),
                    "Make it separate",
                    Act::Separate(copy.path.clone()),
                )
            }
            About::NoDate => (
                format!("Set a date for {name}."),
                format!(
                    "{} of {} tasks are done.",
                    project.tasks.saturating_sub(project.open_tasks),
                    project.tasks
                ),
                "Set a date",
                Act::Date,
            ),
        };
        let (key, mark, project) = (self.key(), self.mark(), project.id.clone());
        Line { step: self.step, key, mark, project, what, why, verb, act, tick }
    }
}

/// "on 3 Dec" as what follows "since" or "from".
fn since(on: &str) -> &str {
    on.trim_start_matches("on ")
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// What to do about warranties that end, and when they do.
fn warranties(all: &[&nexmap_library::Warranty], today: Date) -> (String, String) {
    let devices: usize = all.iter().map(|w| w.devices as usize).sum();
    let names: Vec<String> = all.iter().flat_map(|w| &w.names).map(|n| short(n)).collect();
    let who = match (names.as_slice(), devices) {
        ([one, ..], 1) => one.clone(),
        ([one, two, ..], 2) => format!("{one} and {two}"),
        ([one, two, ..], all) => format!("{one}, {two} and {} more", all.saturating_sub(2)),
        _ => count(devices, "device"),
    };
    let (first, last) = (all.first().map_or(today, |w| w.ends), all.last().map_or(today, |w| w.ends));
    let when = on(first, today);
    let ends = match (devices, first == last, first < today) {
        (1, _, true) => format!("It ended {when}."),
        (1, _, false) => format!("It ends {when}."),
        (_, true, true) => format!("They ended {when}."),
        (_, true, false) => format!("They end {when}."),
        (_, false, true) => format!("The first ended {when}."),
        (_, false, false) => format!("The first ends {when}."),
    };
    let what = if devices == 1 { "warranty" } else { "warranties" };
    (format!("Renew the {what} of {who}."), ends)
}

/// Everything that could be shown, the most pressing first.
fn everything<'a>(data: &'a Snapshot, only: Option<&Id>, clock: &Clock) -> Vec<Found<'a>> {
    let mut tasks: HashMap<&Id, Vec<&Task>> = HashMap::new();
    for task in data.tasks.iter().filter(|task| only.is_none_or(|id| task.project == *id)) {
        tasks.entry(&task.project).or_default().push(task);
    }
    let mut milestones: HashMap<&Id, Vec<&Milestone>> = HashMap::new();
    for milestone in &data.milestones {
        milestones.entry(&milestone.project).or_default().push(milestone);
    }
    let mut found = Vec::new();
    for project in data.projects.iter().filter(|p| only.is_none_or(|id| p.id == *id)) {
        let id = &project.id;
        let sight = Sight::of(
            project,
            tasks.remove(id).unwrap_or_default(),
            milestones.remove(id).unwrap_or_default(),
            clock.today,
        );
        sight.look(clock, &mut found);
    }
    // What could be lost is told on top of a project's details already.
    if only.is_none() {
        for draft in &data.drafts {
            let project = data.project(&draft.project).filter(|p| !p.missing);
            let about = About::Draft { saved_at: draft.saved_at };
            found.extend(project.map(|p| Found {
                step: Step::AtRisk,
                rank: (0, 0),
                project: p,
                place: 0,
                about,
            }));
        }
        let missing: Vec<_> = data.projects.iter().filter(|p| p.missing).collect();
        let all = missing.len();
        let named = if all > MISSING { 1 } else { all };
        let lost = |project| Found {
            step: Step::AtRisk,
            rank: (1, 0),
            project,
            place: 0,
            about: About::Missing { all },
        };
        // Any will do to stand for them all, as long as it is always the same.
        let mut missing: Vec<&Project> = missing.into_iter().map(|p| p.as_ref()).collect();
        missing.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        found.extend(missing.into_iter().take(named).map(lost));
    }
    for (place, copy) in
        data.copies.iter().enumerate().filter(|(_, c)| only.is_none_or(|id| c.project == *id))
    {
        if let Some(project) = data.project(&copy.project) {
            found.push(Found { step: Step::Loose, rank: (3, 0), project, place, about: About::Copy(copy) });
        }
    }
    found.sort_by_cached_key(|f| {
        let opened = Reverse(f.project.opened_at.unwrap_or(f.project.added_at));
        (f.step, f.rank, opened, f.project.id.clone(), f.place)
    });
    found
}

fn choose(found: &[Found], away: &PutAway, clock: &Clock) -> Next {
    let mut next = Next::default();
    let several = found.windows(2).any(|two| two[0].project.id != two[1].project.id);
    let mut of_one: HashMap<&Id, usize> = HashMap::new();
    let mut had: HashSet<Step> = HashSet::new();
    for one in found {
        if one.step.is_single() && had.contains(&one.step) {
            continue;
        }
        // Two of these are one thing to do.
        let is_all = matches!(one.about, About::Missing { all } if all > MISSING);
        let used = of_one.get(&one.project.id).copied().unwrap_or_default();
        let is_away = !away.is_empty() && away.get(&one.key()).is_some_and(|mark| *mark == one.mark());
        if !is_away && !is_all && several && used >= OF_ONE {
            next.more |= !one.step.is_single();
            continue;
        }
        if one.step.is_single() {
            // One that was put away was enough for today.
            had.insert(one.step);
        }
        if is_away {
            next.away.push(one.key());
        } else if next.lines.len() == MOST {
            next.more = true;
            if away.is_empty() {
                break;
            }
        } else {
            if !is_all {
                *of_one.entry(&one.project.id).or_default() += 1;
            }
            next.lines.push(one.line(clock));
        }
    }
    next
}

/// What next, over all projects.
pub fn of(data: &Snapshot, clock: &Clock) -> Next {
    let mut next = choose(&everything(data, None, clock), &data.away, clock);
    let last = data.projects.iter().filter(|p| !p.missing && p.status != Status::Archived);
    let last = last.max_by_key(|p| (p.opened_at.unwrap_or(p.added_at), Reverse(&p.id)));
    next.go_on = last.map(|project| {
        let opened = project.opened_at.map(|at| on(clock.date(at), clock.today));
        let mut why = opened
            .map_or_else(|| "You have not opened it yet.".into(), |on| format!("You opened it last {on}."));
        if project.open_tasks > 0 && !project.locked {
            why = format!("{why} {}.", capital(&left(project.open_tasks)));
        }
        GoOn { project: project.id.clone(), what: format!("Go on with {}.", project.name), why }
    });
    next
}

/// What next, for one project alone. Its name goes without saying there.
pub fn of_one(data: &Snapshot, project: &Id, clock: &Clock) -> Vec<Line> {
    let mut lines = choose(&everything(data, Some(project), clock), &data.away, clock).lines;
    let name = data.project(project).map(|p| format!("{}. ", p.name)).unwrap_or_default();
    for line in &mut lines {
        if let Some(rest) = line.why.strip_prefix(&name) {
            line.why = rest.to_owned();
        }
    }
    lines
}

/// Whether a line still says something that is so. Asked while a change is on its way to the
/// library, so that what was just done is gone at once.
pub fn is_still(line: &Line, data: &Snapshot) -> bool {
    let Some(project) = data.project(&line.project) else { return false };
    let is_away = data.away.get(&line.key).is_some_and(|mark| *mark == line.mark);
    !is_away
        && match (&line.tick, &line.act) {
            (Some(Tick::Task(task)), _) => {
                data.tasks.iter().any(|now| now.id == task.id && now.state != TaskState::Done)
            }
            (Some(Tick::Milestone(milestone)), _) => data.milestones.iter().any(|now| now.id == milestone.id),
            (_, Act::MarkLive) => project.status != Status::Live,
            _ => true,
        }
}

impl Next {
    /// Takes out what is no longer so. The rest moves up, and what comes after it is there
    /// as soon as the library has been read again.
    pub fn drop_done(&mut self, data: &Snapshot) {
        for line in &self.lines {
            if data.away.get(&line.key).is_some_and(|mark| *mark == line.mark) {
                self.away.push(line.key.clone());
            }
        }
        self.lines.retain(|line| is_still(line, data));
    }
}
