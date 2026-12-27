use std::{sync::Arc, time::Instant};

use nexmap_library::{Ahead, CopyFile, DraftInfo, Faults, Lost, Sight as Seen, Warranty, Watch};
use time::macros::date;

use super::*;

/// A Tuesday.
const TODAY: Date = date!(2026 - 03 - 10);

fn clock() -> Clock {
    Clock::at_noon(TODAY)
}

/// Noon, so many days from today.
fn at(days: i64) -> i64 {
    clock().now + days * 24 * 3_600_000
}

fn project(name: &str, change: impl FnOnce(&mut Project)) -> Project {
    let mut project = Project {
        id: name.into(),
        name: name.into(),
        path: Default::default(),
        folder: None,
        tags: Vec::new(),
        status: Status::Designing,
        pinned: false,
        client: None,
        notes: None,
        due: None,
        counts: None,
        shape: None,
        side: None,
        open_issues: None,
        has_cover: false,
        open_tasks: 0,
        tasks: 0,
        added_at: at(-100),
        modified_at: 0,
        opened_at: Some(at(-1)),
        trashed_at: None,
        protected: false,
        locked: false,
        missing: false,
        has_draft: false,
        ahead: Ahead::default(),
    };
    change(&mut project);
    project
}

fn task(project: &str, title: &str, change: impl FnOnce(&mut Task)) -> Task {
    let mut task = Task {
        id: title.into(),
        project: project.into(),
        title: title.into(),
        notes: String::new(),
        state: TaskState::ToDo,
        priority: Priority::Normal,
        due: None,
        watch: None,
        object: None,
        created_at: 0,
        done_at: None,
    };
    change(&mut task);
    task
}

fn milestone(project: &str, title: &str, due: Date) -> Milestone {
    Milestone {
        id: title.into(),
        project: project.into(),
        title: title.into(),
        due: Some(due),
        done_at: None,
    }
}

fn fault(to_do: &str) -> Fault {
    let subject = Subject { kind: Subject::FINDING.into(), code: to_do.into(), ..Subject::default() };
    Fault { to_do: to_do.into(), object: Some("d1".into()), subject }
}

/// A library as the screen has it, with its tasks counted.
fn library(projects: Vec<Project>, tasks: Vec<Task>, milestones: Vec<Milestone>) -> Snapshot {
    let mut data = Snapshot::default();
    (data.tasks, data.milestones) = (tasks, milestones);
    for mut project in projects {
        let own = || data.tasks.iter().filter(|t| t.project == project.id);
        if own().next().is_some() {
            let (all, open) = (own().count(), own().filter(|t| t.state != TaskState::Done).count());
            (project.tasks, project.open_tasks) = (all as u32, open as u32);
        }
        data.projects.push(Arc::new(project));
    }
    data.reindex();
    data
}

fn said(data: &Snapshot) -> Vec<String> {
    of(data, &clock()).lines.iter().map(|line| format!("{} {}", line.what, line.why)).collect()
}

fn whats(data: &Snapshot) -> Vec<String> {
    of(data, &clock()).lines.into_iter().map(|line| line.what).collect()
}

fn due(on: Date) -> impl FnOnce(&mut Task) {
    move |task| task.due = Some(on)
}

fn put_away(data: &mut Snapshot, at: usize) {
    let line = of(data, &clock()).lines.remove(at);
    data.away.insert(line.key, line.mark);
}

#[test]
fn each_step_comes_after_the_one_before_it_and_says_why() {
    let warranty = |names: &[&str], ends| Warranty {
        ends,
        devices: names.len() as u32,
        names: names.iter().map(|n| (*n).into()).collect(),
        device: "d1".into(),
    };
    let mut data = library(
        vec![
            project("Attic", |p| (p.tasks, p.open_tasks, p.status) = (7, 1, Status::Building)),
            project("Barn", |p| {
                p.ahead.warranties = vec![warranty(&["FW-1", "UPS-A"], date!(2026 - 03 - 30))]
            }),
            project("Cellar", |p| p.opened_at = Some(at(-12))),
            project("Depot", |p| {
                p.due = Some(date!(2026 - 03 - 13));
                p.ahead.faults =
                    Faults { wrong: 3, first: vec![fault("Correct the address of AP-1")], parts: None };
            }),
            project("Engine house", |_| {}),
            project("Harbour office", |_| {}),
        ],
        vec![
            task("Cellar", "Label the fibre", |t| t.state = TaskState::Doing),
            task("Engine house", "Order the firewall", due(date!(2026 - 03 - 06))),
        ],
        Vec::new(),
    );
    data.drafts = vec![DraftInfo {
        project: "Harbour office".into(),
        project_name: "Harbour office".into(),
        saved_at: at(-4),
    }];
    assert_eq!(
        said(&data),
        [
            "Recover Harbour office. Work from Friday was not saved.",
            "Order the firewall. Engine house. It was due on Friday.",
            "Correct the address of AP-1. Depot is due on Friday. 2 more things are wrong.",
            "Label the fibre. Started, but Cellar has not been open since 26 Feb.",
            "Renew the warranties of FW-1 and UPS-A. Barn. They end on 30 Mar.",
        ]
    );
    let next = of(&data, &clock());
    assert!(next.more, "the last step had no room");
    assert_eq!(next, of(&data, &clock()), "the same answer twice");
    // With the first of them gone there is room.
    data.drafts.clear();
    let last = said(&data).pop();
    assert_eq!(last.as_deref(), Some("Set a date for Attic. 6 of 7 tasks are done."));
}

#[test]
fn within_a_step_the_more_urgent_then_the_date_then_what_was_open_last() {
    let mut projects: Vec<_> = ["a", "b", "c", "d", "e"].map(|n| project(n, |_| {})).into();
    projects[3].opened_at = Some(at(0));
    let tasks = vec![
        task("a", "Late", due(date!(2026 - 03 - 02))),
        task("b", "Later", due(date!(2026 - 03 - 08))),
        task("c", "Today", due(TODAY)),
        task("d", "Today too", due(TODAY)),
        task("e", "Urgent today", |t| (t.due, t.priority) = (Some(TODAY), Priority::Urgent)),
    ];
    let data = library(projects, tasks, Vec::new());
    assert_eq!(whats(&data), ["Urgent today.", "Late.", "Later.", "Today too.", "Today."]);
}

#[test]
fn what_comes_closer_is_ordered_by_its_date_and_then_by_how_much_it_matters() {
    let watch = Watch::new(Subject { kind: "finding".into(), ..Subject::default() }, "", 3);
    let data = library(
        vec![
            project("Depot", |p| p.due = Some(date!(2026 - 04 - 01))),
            project("Quay", |p| {
                p.ahead.faults.parts = Some(fault("Put what is missing into 2 links"));
            }),
            project("Mill", |_| {}),
            project("Far", |p| p.due = Some(date!(2026 - 06 - 01))),
        ],
        vec![
            task("Depot", "Ask about the lift", |_| {}),
            task("Depot", "Name 3 devices", |t| t.watch = Some(watch)),
            task("Depot", "Book the lift", |t| t.priority = Priority::High),
            task("Mill", "Walk the site", due(date!(2026 - 03 - 11))),
            task("Mill", "Not this week", due(date!(2026 - 03 - 25))),
            task("Far", "No hurry", |_| {}),
        ],
        vec![milestone("Quay", "Install day", date!(2026 - 03 - 13))],
    );
    assert_eq!(
        said(&data),
        [
            "Walk the site. Mill. It is due tomorrow.",
            "Put what is missing into 2 links. Quay. Install day is on Friday.",
            "Book the lift. Depot is due on 1 Apr.",
            "Name 3 devices. Depot is due on 1 Apr.",
        ]
    );
}

#[test]
fn one_project_has_two_lines_unless_it_is_the_only_one() {
    let tasks = |project: &str| {
        (0..7).map(|n| task(project, &format!("{project} {n}"), due(TODAY))).collect::<Vec<_>>()
    };
    let mut all = tasks("a");
    let alone = library(vec![project("a", |_| {}), project("b", |_| {})], all.clone(), Vec::new());
    assert_eq!(whats(&alone).len(), MOST);
    all.push(task("b", "b", due(date!(2026 - 03 - 12))));
    let data = library(vec![project("a", |_| {}), project("b", |_| {})], all, Vec::new());
    assert_eq!(whats(&data), ["a 0.", "a 1.", "b."]);
    assert!(of(&data, &clock()).more);
    assert_eq!(of_one(&data, &"a".into(), &clock()).len(), MOST, "its own details name more");
    let own = of_one(&data, &"b".into(), &clock());
    assert_eq!(own[0].why, "It is due on Thursday.", "its name goes without saying");
}

#[test]
fn not_now_lasts_until_tomorrow_or_until_it_changes() {
    let mut data = library(
        vec![project("a", |_| {})],
        vec![task("a", "One", due(TODAY)), task("a", "Two", due(TODAY))],
        Vec::new(),
    );
    put_away(&mut data, 0);
    let next = of(&data, &clock());
    assert_eq!((next.lines[0].what.as_str(), next.lines.len(), next.away.len()), ("Two.", 1, 1));
    // Another date brings it back, and so does another priority.
    let back = |change: fn(&mut Task)| {
        let mut data = data.clone();
        change(&mut data.tasks[0]);
        whats(&data).len()
    };
    assert_eq!(back(|t| t.due = Some(date!(2026 - 03 - 09))), 2);
    assert_eq!(back(|t| t.priority = Priority::High), 2);
    assert_eq!(back(|t| t.title = "One, spelled right".into()), 1);
    // The library gives out what was put away on the day itself only.
    data.away.clear();
    assert_eq!(whats(&data).len(), 2);
}

#[test]
fn what_is_not_pressing_comes_one_at_a_time_and_one_put_away_is_enough() {
    let lying = |name: &str, days: i64| {
        project(name, |p| (p.opened_at, p.tasks, p.open_tasks) = (Some(at(-days)), 9, 7))
    };
    let mut data = library(
        vec![lying("Older", 20), lying("Newer", 9), lying("Shelf", 200), lying("Warm", 3)],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(said(&data), ["Go on with Newer. 7 tasks are left, and you opened it last on 1 Mar."]);
    assert!(!of(&data, &clock()).more);
    put_away(&mut data, 0);
    let next = of(&data, &clock());
    assert!(next.lines.is_empty(), "{:?}", next.lines);
    let last = next.go_on.expect("a project");
    assert_eq!(
        (last.what.as_str(), last.why.as_str()),
        ("Go on with Warm.", "You opened it last on Saturday. 7 tasks are left.")
    );
}

#[test]
fn a_protected_project_gives_nothing_away() {
    let sealed = |p: &mut Project| {
        (p.protected, p.locked, p.tasks, p.open_tasks) = (true, true, 4, 0);
        (p.status, p.opened_at) = (Status::Building, Some(at(-9)));
    };
    let data = library(vec![project("Vault", sealed)], Vec::new(), Vec::new());
    let next = of(&data, &clock());
    assert!(next.lines.is_empty());
    assert_eq!(next.go_on.expect("a project").why, "You opened it last on 1 Mar.");
    let dated = project("Vault", |p| {
        sealed(p);
        p.due = Some(date!(2026 - 03 - 08));
    });
    assert_eq!(said(&library(vec![dated], Vec::new(), Vec::new())), ["Look at Vault. It was due on Sunday."]);
    // Open in this window its tasks can be read, but how far one is stays sealed on the disk.
    let watch = Watch::new(Subject::default(), "", 6);
    let mut task = task("Vault", "Name 6 devices", |t| (t.due, t.watch) = (Some(TODAY), Some(watch)));
    task = task.seen(Seen::Left(4), 1).expect("a change").0;
    let open = project("Vault", |p| p.protected = true);
    let next = of(&library(vec![open], vec![task], Vec::new()), &clock());
    assert_eq!(next.lines[0].why, "Vault. It is due today. 4 of 6 are left.");
    assert_eq!(next.lines[0].mark, "2026-03-10 normal to-do");
}

#[test]
fn a_fault_that_has_a_task_is_told_by_the_task_alone() {
    let faults = |p: &mut Project| {
        p.due = Some(date!(2026 - 03 - 12));
        let first = vec![fault("Name AP-1"), fault("Name AP-2")];
        p.ahead.faults = Faults { wrong: 2, first, parts: None };
    };
    let watched = |state| {
        task("Depot", "Name the first one", move |t: &mut Task| {
            (t.watch, t.state) = (Some(Watch::new(fault("Name AP-1").subject, "", 1)), state);
        })
    };
    let seen = |tasks| whats(&library(vec![project("Depot", faults)], tasks, Vec::new()));
    assert_eq!(seen(Vec::new()), ["Name AP-1."]);
    assert_eq!(seen(vec![watched(TaskState::ToDo)]), ["Name AP-2.", "Name the first one."]);
    assert_eq!(seen(vec![watched(TaskState::Done)]), ["Name AP-2."], "a person has said so");
    // Every fault has its task, and a part is missing too: nothing more is wrong with that.
    let short = |p: &mut Project| {
        faults(p);
        p.ahead.faults.first.truncate(1);
        p.ahead.faults.parts = Some(fault("Put what is missing into 2 links"));
    };
    let data = library(vec![project("Depot", short)], vec![watched(TaskState::Done)], Vec::new());
    assert_eq!(said(&data), ["Put what is missing into 2 links. Depot is due on Thursday."]);
}

#[test]
fn dates_of_projects_and_milestones_that_have_come_ask_for_an_answer() {
    let past = date!(2026 - 03 - 05);
    let data = library(
        vec![
            project("Done", |p| (p.due, p.tasks) = (Some(past), 3)),
            project("Late", |p| (p.due, p.tasks, p.open_tasks) = (Some(past), 3, 1)),
            project("Live", |p| (p.due, p.status) = (Some(past), Status::Live)),
            project("Shelf", |p| (p.due, p.status) = (Some(past), Status::Archived)),
            project("Quay", |_| {}),
        ],
        Vec::new(),
        vec![milestone("Quay", "Cutover", TODAY), milestone("Live", "Handover", past)],
    );
    assert_eq!(
        said(&data),
        [
            "Mark Done as live, or give it a new date. It was due on Thursday, and every task is done.",
            "Give Late a new date, or mark it as live. It was due on Thursday, and 1 task is left.",
            "\u{201c}Cutover\u{201d} is today. Quay.",
        ]
    );
}

#[test]
fn many_missing_files_are_one_line() {
    let gone = |n: usize| {
        let all = (0..n).map(|i| project(&format!("p{i}"), |p| p.missing = true)).collect();
        library(all, Vec::new(), Vec::new())
    };
    assert_eq!(whats(&gone(2)), ["Find the file of p0.", "Find the file of p1."]);
    let many = of(&gone(40), &clock());
    assert_eq!(many.lines[0].what, "Look for 40 files that are not where they were.");
    assert_eq!((many.lines.len(), many.go_on), (1, None));
}

#[test]
fn loose_ends_come_in_an_order_of_their_own() {
    let mut data = library(
        vec![
            project("Attic", |p| (p.tasks, p.status) = (4, Status::Building)),
            project("Barn", |_| {}),
            project("Depot", |p| {
                p.ahead.faults = Faults { wrong: 1, first: vec![fault("Name AP-1")], parts: None }
            }),
        ],
        Vec::new(),
        Vec::new(),
    );
    let copy = CopyFile {
        path: "/f/Barn 2.nexmap".into(),
        project: "Barn".into(),
        original: "/f/Barn.nexmap".into(),
    };
    assert_eq!(
        said(&data),
        ["Mark Attic as live, or add what is left. All 4 tasks are done, and it still says Building."]
    );
    data.projects.remove(0);
    data.reindex();
    data.copies.push(copy);
    assert_eq!(
        said(&data),
        [
            "Make Barn 2.nexmap a project of its own. It is a copy of Barn.nexmap, so both are the same project."
        ]
    );
    data.copies.clear();
    assert_eq!(said(&data), ["Name AP-1. Depot. The checks found it when it was saved last."]);
    // Somebody has to say whether this is still to do.
    let mut asks = task("Barn", "Connect AP-3", |t| t.watch = Some(Watch::new(Subject::default(), "", 1)));
    asks = asks.seen(Seen::Lost(Lost::RuleOff), 1).expect("a change").0;
    data.tasks.push(asks);
    assert_eq!(said(&data), ["Connect AP-3. Barn. The rule is not checked any more. Is this still to do?"]);
}

#[test]
fn an_empty_library_has_nothing_next() {
    assert_eq!(of(&Snapshot::default(), &clock()), Next::default());
}

#[test]
fn a_clock_that_is_put_back_only_changes_what_is_near() {
    let data = library(
        vec![project("a", |p| p.due = Some(date!(2026 - 03 - 12)))],
        vec![task("a", "One", due(TODAY))],
        Vec::new(),
    );
    for day in [date!(1970 - 01 - 02), date!(2020 - 02 - 29), date!(9999 - 12 - 30)] {
        // Whatever it says, it says it without falling over.
        let _ = of(&data, &Clock::at_noon(day));
    }
    let before = of(&data, &Clock::at_noon(date!(2020 - 02 - 29)));
    assert!(before.lines.is_empty());
}

/// A thousand projects with ten tasks each, and something to say about every one.
fn large() -> Snapshot {
    let day = |n: usize| TODAY + time::Duration::days(n as i64 % 90 - 20);
    let projects = (0..1000_usize).map(|n| {
        project(&format!("p{n}"), |p| {
            (p.due, p.opened_at) = (Some(day(n * 7)), Some(at(-(n as i64 % 60))));
            p.ahead.faults =
                Faults { wrong: 2, first: vec![fault("Name AP-1"), fault("Name AP-2")], parts: None };
        })
    });
    let tasks = (0..10_000_usize).map(|n| {
        task(&format!("p{}", n % 1000), &format!("Task {n}"), |t| {
            t.due = n.is_multiple_of(3).then(|| day(n));
            t.priority = Priority::ALL[n % 4];
            t.watch = n.is_multiple_of(4).then(|| Watch::new(fault("Name AP-1").subject, "", 2));
        })
    });
    let milestones =
        (0..3000_usize).map(|n| milestone(&format!("p{}", n % 1000), &format!("m{n}"), day(n * 11)));
    library(projects.collect(), tasks.collect(), milestones.collect())
}

#[test]
fn a_thousand_projects_are_worked_out_in_a_moment() {
    let data = large();
    let quickest = (0..5).map(|_| {
        let start = Instant::now();
        assert_eq!(of(&data, &clock()).lines.len(), MOST);
        start.elapsed()
    });
    let quickest = quickest.min().unwrap_or_default();
    println!("what next, over 1,000 projects and 10,000 tasks: {quickest:.1?}");
    // 20 ms in a release build. This one is not optimised, and shares its computer.
    assert!(quickest.as_millis() < 400, "{quickest:?}");
}
