//! What the library screen knows, and how it is sorted, filtered and counted.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use nexmap_art::Icon;
use nexmap_library::{
    Activity, CopyFile, Counts, DraftInfo, Error, Folder, Library, Milestone, Project, ProjectFilter,
    ProjectSort, PutAway, Side, Status, Tag, Task, TaskState,
};
use nexmap_model::Id;
use time::{Date, Duration, Month};

use super::{
    clock::Clock,
    next::{self, Next},
};

/// Where the way this screen was left is kept.
pub const PREFERENCES: &str = "home";
/// Where the answers from first launch, and so the look, are kept.
pub const PROFILE: &str = "profile";

/// Everything the lists show, read in one go so its parts always agree.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub projects: Vec<Arc<Project>>,
    pub trashed: Vec<Arc<Project>>,
    pub folders: Vec<Folder>,
    pub tags: Vec<Tag>,
    pub tasks: Vec<Task>,
    /// The names of the devices that tasks are about, by project and device.
    pub about: HashMap<(Id, Id), String>,
    pub drafts: Vec<DraftInfo>,
    pub copies: Vec<CopyFile>,
    pub activity: Vec<Activity>,
    /// Those with a date that are not reached.
    pub milestones: Vec<Milestone>,
    /// What was put away until tomorrow.
    pub away: PutAway,
    /// What to do next, worked out from all the rest.
    pub next: Arc<Next>,
    index: HashMap<Id, usize>,
}

impl Snapshot {
    pub fn read(library: &mut Library, clock: &Clock) -> Result<Self, Error> {
        let projects: Vec<_> =
            library.projects(&ProjectFilter::default())?.into_iter().map(Arc::new).collect();
        let trashed = library.projects(&ProjectFilter { trashed: true, ..Default::default() })?;
        let (mut tasks, mut about) = (Vec::new(), HashMap::new());
        for project in projects.iter().filter(|p| p.tasks > 0 && !p.locked) {
            match library.tasks(&project.id) {
                // Locked or deleted since the list was read. The next read will agree.
                Err(Error::Locked | Error::NotFound(_)) => {}
                found => {
                    let found = found?;
                    if found.iter().any(|task| task.object.is_some()) {
                        let names = library.task_objects(&project.id)?.into_iter();
                        about.extend(names.map(|(id, name)| ((project.id.clone(), id), name)));
                    }
                    tasks.extend(found);
                }
            }
        }
        let mut this = Self {
            projects,
            trashed: trashed.into_iter().map(Arc::new).collect(),
            folders: library.folders()?,
            tags: library.tags()?,
            tasks,
            about,
            drafts: library.drafts()?,
            copies: library.copies()?,
            activity: library.activity(None, 8)?,
            milestones: library.open_milestones()?,
            away: library.put_away(clock.today)?,
            next: Arc::default(),
            index: HashMap::new(),
        };
        this.trashed.sort_by_key(|p| std::cmp::Reverse(p.trashed_at));
        this.reindex();
        this.plan(clock);
        Ok(this)
    }

    /// Works out what is next. In a large library this takes some thousandths of a second, so
    /// it is done with the reading, away from the screen.
    pub fn plan(&mut self, clock: &Clock) {
        self.next = Arc::new(next::of(self, clock));
    }

    pub fn reindex(&mut self) {
        self.index = self.projects.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
    }

    /// A project outside the trash.
    pub fn project(&self, id: &Id) -> Option<&Arc<Project>> {
        self.projects.get(*self.index.get(id)?).filter(|p| p.id == *id)
    }

    /// Changes projects before the library has, so the screen answers at once.
    pub fn update(&mut self, ids: &[Id], change: impl Fn(&mut Project)) {
        for id in ids {
            if let Some(project) = self.index.get(id).and_then(|i| self.projects.get_mut(*i)) {
                change(Arc::make_mut(project));
            }
        }
        self.count();
    }

    /// Takes projects out of the list, as the trash does.
    pub fn remove(&mut self, ids: &[Id]) {
        let gone: HashSet<&Id> = ids.iter().collect();
        let (out, stay) = std::mem::take(&mut self.projects).into_iter().partition(|p| gone.contains(&p.id));
        self.projects = stay;
        self.tasks.retain(|t| !gone.contains(&t.project));
        let mut out: Vec<Arc<Project>> = out;
        out.append(&mut self.trashed);
        self.trashed = out;
        self.reindex();
        self.count();
    }

    fn count(&mut self) {
        for folder in &mut self.folders {
            folder.projects =
                self.projects.iter().filter(|p| p.folder.as_ref() == Some(&folder.id)).count() as u32;
        }
        for tag in &mut self.tags {
            tag.projects = self.projects.iter().filter(|p| p.tags.contains(&tag.id)).count() as u32;
        }
    }

    pub fn folder(&self, id: &Id) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == *id)
    }

    pub fn tag(&self, id: &Id) -> Option<&Tag> {
        self.tags.iter().find(|t| t.id == *id)
    }

    /// A folder with every folder inside it.
    pub fn within(&self, folder: &Id) -> HashSet<Id> {
        let mut found = HashSet::from([folder.clone()]);
        loop {
            let before = found.len();
            for f in &self.folders {
                if f.parent.as_ref().is_some_and(|p| found.contains(p)) {
                    found.insert(f.id.clone());
                }
            }
            if found.len() == before {
                return found;
            }
        }
    }

    /// Folders in the order a tree shows them, with their depth and whether they
    /// hold others. What is inside a closed folder is left out.
    pub fn tree(&self, closed: &HashSet<Id>) -> Vec<Branch<'_>> {
        let mut children: HashMap<Option<&Id>, Vec<&Folder>> = HashMap::new();
        for folder in &self.folders {
            children.entry(folder.parent.as_ref()).or_default().push(folder);
        }
        let mut rows = Vec::new();
        let mut waiting: Vec<(&Folder, usize)> =
            children.get(&None).into_iter().flatten().rev().map(|f| (*f, 0)).collect();
        while let Some((folder, depth)) = waiting.pop() {
            let inside = children.get(&Some(&folder.id));
            let open = !closed.contains(&folder.id);
            rows.push(Branch { folder, depth, parent: inside.is_some(), open });
            if open && depth < 32 {
                waiting.extend(inside.into_iter().flatten().rev().map(|f| (*f, depth + 1)));
            }
        }
        rows
    }

    /// "Sites / North", for the place a project is filed.
    pub fn folder_path(&self, id: &Id) -> String {
        let mut names = Vec::new();
        let mut at = self.folder(id);
        while let Some(folder) = at.filter(|_| names.len() < 32) {
            names.push(folder.name.as_str());
            at = folder.parent.as_ref().and_then(|p| self.folder(p));
        }
        names.reverse();
        names.join(" / ")
    }
}

pub struct Branch<'a> {
    pub folder: &'a Folder,
    pub depth: usize,
    /// It holds other folders.
    pub parent: bool,
    pub open: bool,
}

/// What a project may need from a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Issues,
    Overdue,
    Unsaved,
    Missing,
}

impl Need {
    pub const ALL: [Self; 4] = [Self::Issues, Self::Overdue, Self::Unsaved, Self::Missing];

    pub fn label(self) -> &'static str {
        match self {
            Self::Issues => "Open issues",
            Self::Overdue => "Overdue",
            Self::Unsaved => "Unsaved work",
            Self::Missing => "File missing",
        }
    }

    /// `late` is what is overdue in the library, as its tasks and milestones count too.
    pub fn of(self, project: &Project, late: &Late) -> bool {
        match self {
            Self::Issues => project.open_issues.is_some_and(|n| n > 0),
            Self::Overdue => late.projects.contains(&project.id),
            Self::Unsaved => project.has_draft,
            Self::Missing => project.missing,
        }
    }
}

/// What a project is about, by what is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Network,
    Racks,
    Both,
    /// What runs on the machines is what it is about.
    Services,
    /// Where things stand on the floors is.
    Floors,
}

impl Kind {
    pub const ALL: [Self; 5] = [Self::Network, Self::Racks, Self::Both, Self::Services, Self::Floors];

    pub fn label(self) -> &'static str {
        match self {
            Self::Network => "Network diagrams",
            Self::Racks => "Rack designs",
            Self::Both => "Both together",
            Self::Services => crate::running::name(),
            Self::Floors => crate::ground::name(),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Network => Icon::Topology,
            Self::Racks => Icon::Rack,
            Self::Both => Icon::Layers,
            Self::Services => Icon::Isometric,
            Self::Floors => Icon::Location,
        }
    }

    /// `None` for a protected project, about which nothing is kept in the open. One with
    /// nothing in it yet is what it was begun as.
    pub fn of(project: &Project) -> Option<Self> {
        let shape = project.shape?;
        let placed = shape.placed.then_some(Side::Floors);
        Some(match shape.only().or(project.side).or(placed).unwrap_or_default() {
            // Whoever has machines there too was on that side last.
            Side::Services if shape.services > 0 || shape.is_blank() => Self::Services,
            Side::Floors if shape.floors > 0 || shape.is_blank() => Self::Floors,
            _ if shape.is_both() => Self::Both,
            Side::Racks => Self::Racks,
            Side::Diagram | Side::Services | Side::Floors => Self::Network,
        })
    }
}

/// How much is in a project: "3 racks, 41 units used", or "12 devices".
pub fn holds(project: &Project) -> String {
    if only_unsaved(project) {
        return "Nothing saved yet".into();
    }
    let Some(counts) = project.counts else { return "Protected".into() };
    let racks = count(counts.racks as usize, "rack");
    let devices = count(counts.devices as usize, "device");
    match (Kind::of(project), project.shape.map_or(0, |s| s.units)) {
        // What goes in it may be in the work that is not saved.
        (Some(Kind::Racks), 0) if counts.devices == 0 && project.has_draft => format!("{racks} saved"),
        (Some(Kind::Racks), 0) if counts.devices == 0 => format!("{racks}, empty"),
        (Some(Kind::Racks), 0) => format!("{racks}, {devices}"),
        (Some(Kind::Racks), units) => format!("{racks}, {} used", count(units as usize, "unit")),
        (Some(Kind::Both), _) => format!("{devices}, {racks}"),
        (Some(Kind::Services), _) => {
            let services = project.shape.map_or(0, |s| s.services);
            format!("{}, {devices}", count(services as usize, "service"))
        }
        (Some(Kind::Floors), _) => {
            let floors = project.shape.map_or(0, |s| s.floors);
            format!("{}, {devices}", count(floors as usize, "floor"))
        }
        _ => devices,
    }
}

/// There is work in it, and none of it is in its file yet: what the file holds says nothing.
pub fn only_unsaved(project: &Project) -> bool {
    let empty = project.counts.is_some_and(|c| (c.devices, c.links, c.racks) == (0, 0, 0));
    project.has_draft && empty && project.shape.is_none_or(|s| s.services == 0 && s.floors == 0)
}

/// What a version holds. A design that is only racks has no links to speak of.
pub fn in_words(counts: Counts) -> String {
    let devices = count(counts.devices as usize, "device");
    let racks = count(counts.racks as usize, "rack");
    match (counts.links, counts.racks) {
        (0, 1..) => format!("{racks}, {devices}"),
        (links, 0) => format!("{devices}, {}", count(links as usize, "link")),
        (links, _) => format!("{devices}, {}, {racks}", count(links as usize, "link")),
    }
}

/// Late, and not already finished with.
pub fn overdue(project: &Project, today: Date) -> bool {
    !matches!(project.status, Status::Live | Status::Archived) && project.due.is_some_and(|due| due < today)
}

/// Everything whose date has passed: tasks, milestones and projects alike, as a person who
/// reads "overdue" means all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Late {
    pub tasks: usize,
    pub milestones: usize,
    /// Projects past a date of their own.
    pub own: usize,
    /// Every project that has any of these.
    pub projects: HashSet<Id>,
    /// What has waited longest.
    pub first: Option<(Date, String)>,
}

impl Late {
    pub fn of(data: &Snapshot, today: Date) -> Self {
        let mut late = Self::default();
        for project in data.projects.iter().filter(|p| overdue(p, today)) {
            late.own += 1;
            late.add(project.due, &project.name, &project.id);
        }
        // What was archived has had its day, and what is live has passed its milestones.
        let status = |id: &Id| data.project(id).map(|p| p.status);
        for task in data.tasks.iter().filter(|t| When::of(t, today) == When::Overdue) {
            if status(&task.project).is_some_and(|s| s != Status::Archived) {
                late.tasks += 1;
                late.add(task.due, &task.title, &task.project);
            }
        }
        for milestone in data.milestones.iter().filter(|m| m.due.is_some_and(|due| due < today)) {
            if status(&milestone.project).is_some_and(|s| !matches!(s, Status::Archived | Status::Live)) {
                late.milestones += 1;
                late.add(milestone.due, &milestone.title, &milestone.project);
            }
        }
        late
    }

    fn add(&mut self, due: Option<Date>, name: &str, project: &Id) {
        self.projects.insert(project.clone());
        let Some(due) = due else { return };
        if self.first.as_ref().is_none_or(|(first, _)| due < *first) {
            self.first = Some((due, name.to_owned()));
        }
    }

    /// How many there are: "1 task", or "3 things" when they are of several kinds.
    pub fn how_many(&self) -> Option<String> {
        let kinds = [(self.tasks, "task"), (self.milestones, "milestone"), (self.own, "project")];
        let mut there = kinds.into_iter().filter(|(n, _)| *n > 0);
        match (there.next(), there.next()) {
            (None, _) => None,
            (Some((n, kind)), None) => Some(count(n, kind)),
            _ => Some(count(self.tasks + self.milestones + self.own, "thing")),
        }
    }
}

/// Which projects the list shows, and in what order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub folder: Option<Id>,
    pub tag: Option<Id>,
    pub status: Option<Status>,
    pub need: Option<Need>,
    pub kind: Option<Kind>,
    pub words: String,
    pub sort: ProjectSort,
}

impl Filter {
    /// Whether anything is left out besides what the folder or tag chosen in the
    /// rail leaves out.
    pub fn narrows(&self) -> bool {
        self.status.is_some() || self.need.is_some() || self.kind.is_some() || !self.words.trim().is_empty()
    }

    pub fn apply(&self, data: &Snapshot, today: Date) -> Vec<Arc<Project>> {
        let late = if self.need == Some(Need::Overdue) { Late::of(data, today) } else { Late::default() };
        let folders = self.folder.as_ref().map(|f| data.within(f));
        let words: Vec<String> = self.words.split_whitespace().map(str::to_lowercase).collect();
        let mut list: Vec<(String, &Arc<Project>)> = data
            .projects
            .iter()
            .filter(|p| {
                folders.as_ref().is_none_or(|f| p.folder.as_ref().is_some_and(|id| f.contains(id)))
                    && self.tag.as_ref().is_none_or(|t| p.tags.contains(t))
                    && self.status.is_none_or(|s| p.status == s)
                    && self.need.is_none_or(|n| n.of(p, &late))
                    && self.kind.is_none_or(|k| Kind::of(p) == Some(k))
            })
            .map(|p| (p.name.to_lowercase(), p))
            .filter(|(name, p)| {
                let client = p.client.as_deref().unwrap_or_default().to_lowercase();
                words.iter().all(|w| name.contains(w) || client.contains(w))
            })
            .collect();
        list.sort_by(|(a, _), (b, _)| a.cmp(b));
        match self.sort {
            ProjectSort::Name => {}
            ProjectSort::LastOpened => {
                list.sort_by_key(|(_, p)| std::cmp::Reverse(p.opened_at.unwrap_or(p.added_at)));
            }
            ProjectSort::Modified => list.sort_by_key(|(_, p)| std::cmp::Reverse(p.modified_at)),
            ProjectSort::Due => list.sort_by_key(|(_, p)| (p.due.is_none(), p.due)),
            ProjectSort::Status => list.sort_by_key(|(_, p)| p.status),
        }
        list.sort_by_key(|(_, p)| !p.pinned);
        list.into_iter().map(|(_, p)| p.clone()).collect()
    }
}

/// When a task is due, in the groups the task list uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum When {
    Overdue,
    Today,
    Tomorrow,
    ThisWeek,
    Later,
    Undated,
    Done,
}

impl When {
    pub fn label(self) -> &'static str {
        match self {
            Self::Overdue => "Overdue",
            Self::Today => "Today",
            Self::Tomorrow => "Tomorrow",
            Self::ThisWeek => "Next seven days",
            Self::Later => "Later",
            Self::Undated => "No date",
            Self::Done => "Done",
        }
    }

    pub fn of(task: &Task, today: Date) -> Self {
        if task.state == TaskState::Done {
            return Self::Done;
        }
        let Some(due) = task.due else { return Self::Undated };
        match (due - today).whole_days() {
            ..0 => Self::Overdue,
            0 => Self::Today,
            1 => Self::Tomorrow,
            2..=7 => Self::ThisWeek,
            _ => Self::Later,
        }
    }
}

#[derive(Clone)]
pub enum TaskRow {
    Heading(When, usize),
    Task(Arc<Task>, When),
}

/// Every task under a heading for when it is due, soonest and most urgent first.
pub fn task_rows(tasks: &[Task], today: Date, done: bool) -> Vec<TaskRow> {
    let mut sorted: Vec<(When, &Task)> = tasks
        .iter()
        .map(|t| (When::of(t, today), t))
        .filter(|(when, _)| done || *when != When::Done)
        .collect();
    sorted.sort_by_key(|(when, t)| {
        (*when, std::cmp::Reverse(t.done_at), t.due, std::cmp::Reverse(t.priority), t.created_at)
    });
    let mut rows = Vec::with_capacity(sorted.len() + 6);
    for group in sorted.chunk_by(|a, b| a.0 == b.0) {
        rows.push(TaskRow::Heading(group[0].0, group.len()));
        rows.extend(group.iter().map(|(when, t)| TaskRow::Task(Arc::new((*t).clone()), *when)));
    }
    rows
}

/// A date as someone would say it.
pub fn due_words(due: Date, today: Date) -> String {
    match (due - today).whole_days() {
        -1 => "Yesterday".into(),
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        days @ ..-1 if days > -100 => format!("{} days late", -days),
        2..=6 => due.weekday().to_string(),
        _ => day(due, today),
    }
}

/// "3 Mar", with the year when that alone could be misread.
pub fn day(date: Date, today: Date) -> String {
    let month = month(date.month());
    if date.year() == today.year() || (date - today).whole_days().abs() < 180 {
        format!("{} {month}", date.day())
    } else {
        format!("{} {month} {}", date.day(), date.year())
    }
}

fn month(month: Month) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        [u8::from(month) as usize - 1]
}

/// How long ago something happened.
pub fn ago(at: i64, clock: &Clock) -> String {
    let minutes = (clock.now - at) / 60_000;
    let date = clock.date(at);
    match minutes {
        ..1 => "Just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 if date == clock.today => match minutes / 60 {
            1 => "1 hour ago".into(),
            hours => format!("{hours} hours ago"),
        },
        _ if date == clock.today - Duration::days(1) => "Yesterday".into(),
        _ => day(date, clock.today),
    }
}

/// "1 project", "3 projects".
pub fn count(n: usize, one: &str) -> String {
    let n_text = grouped(n);
    if n == 1 { format!("{n_text} {one}") } else { format!("{n_text} {one}s") }
}

/// 12480 as "12,480".
pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use nexmap_library::Shape;
    use time::macros::date;

    use super::*;

    const TODAY: Date = date!(2026 - 03 - 10);

    fn task(id: &str, due: Option<Date>) -> Task {
        Task {
            id: id.into(),
            project: "p".into(),
            title: id.into(),
            notes: String::new(),
            state: TaskState::ToDo,
            priority: Default::default(),
            due,
            watch: None,
            object: None,
            created_at: 0,
            done_at: None,
        }
    }

    #[test]
    fn dates_read_as_someone_would_say_them() {
        let say = |due| due_words(due, TODAY);
        assert_eq!(say(date!(2026 - 03 - 07)), "3 days late");
        assert_eq!(say(date!(2026 - 03 - 09)), "Yesterday");
        assert_eq!(say(TODAY), "Today");
        assert_eq!(say(date!(2026 - 03 - 13)), "Friday");
        assert_eq!(say(date!(2026 - 03 - 17)), "17 Mar");
        assert_eq!(say(date!(2027 - 01 - 02)), "2 Jan 2027");
        assert_eq!(say(date!(2024 - 01 - 02)), "2 Jan 2024");
    }

    #[test]
    fn large_numbers_are_grouped() {
        assert_eq!([0, 999, 1000, 1234567].map(grouped), ["0", "999", "1,000", "1,234,567"]);
    }

    fn project(id: &str, change: impl FnOnce(&mut Project)) -> Arc<Project> {
        let mut project = Project {
            id: id.into(),
            name: id.into(),
            path: Default::default(),
            folder: None,
            tags: Vec::new(),
            status: Status::Idea,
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
            added_at: 0,
            modified_at: 0,
            opened_at: None,
            trashed_at: None,
            protected: false,
            locked: false,
            missing: false,
            has_draft: false,
            ahead: Default::default(),
        };
        change(&mut project);
        Arc::new(project)
    }

    #[test]
    fn filters_combine_and_pinned_projects_come_first() {
        let late = Some(date!(2026 - 03 - 01));
        let mut data = Snapshot {
            projects: vec![
                project("Harbour office", |p| {
                    (p.due, p.client) = (late, Some("Tidewater".into()));
                }),
                project("Old harbour", |p| (p.due, p.status, p.pinned) = (late, Status::Live, true)),
                project("Clinic", |p| p.open_issues = Some(2)),
            ],
            ..Default::default()
        };
        data.reindex();
        let names = |filter: Filter| -> Vec<String> {
            filter.apply(&data, TODAY).iter().map(|p| p.name.clone()).collect()
        };
        let base = Filter { sort: ProjectSort::Name, ..Default::default() };
        assert_eq!(names(base.clone()), ["Old harbour", "Clinic", "Harbour office"]);
        assert_eq!(names(Filter { words: "HARB tide".into(), ..base.clone() }), ["Harbour office"]);
        // What is live is finished, so it cannot be late.
        assert_eq!(names(Filter { need: Some(Need::Overdue), ..base.clone() }), ["Harbour office"]);
        assert_eq!(names(Filter { need: Some(Need::Issues), ..base }), ["Clinic"]);
    }

    #[test]
    fn overdue_means_tasks_milestones_and_projects_alike() {
        let past = Some(date!(2026 - 03 - 01));
        let mut data = Snapshot {
            projects: vec![project("p", |_| {}), project("Shelf", |p| p.status = Status::Archived)],
            ..Default::default()
        };
        data.reindex();
        assert_eq!(Late::of(&data, TODAY).how_many(), None);
        data.tasks = vec![task("Order the firewall", past), task("Today", Some(TODAY))];
        let put_away = Task { project: "Shelf".into(), ..task("Old", past) };
        data.tasks.push(put_away);
        let late = Late::of(&data, TODAY);
        assert_eq!(late.how_many().as_deref(), Some("1 task"));
        assert_eq!(late.first.map(|(_, name)| name).as_deref(), Some("Order the firewall"));
        let filter = Filter { need: Some(Need::Overdue), ..Default::default() };
        assert_eq!(filter.apply(&data, TODAY).len(), 1, "the project with the task is found");
        data.milestones = vec![Milestone {
            id: "m".into(),
            project: "p".into(),
            title: "Install day".into(),
            due: past,
            done_at: None,
        }];
        assert_eq!(Late::of(&data, TODAY).how_many().as_deref(), Some("2 things"));
    }

    #[test]
    fn a_project_is_what_is_in_it_or_else_what_it_was_begun_as() {
        let made = |shape, counts: (u32, u32, u32), side| {
            let (devices, links, racks) = counts;
            project("p", |p| {
                (p.shape, p.counts, p.side) = (Some(shape), Some(Counts { devices, links, racks }), side);
            })
        };
        let shape =
            |network, racks, units| Shape { network, racks, units, services: 0, floors: 0, placed: false };
        let seen = |p: Arc<Project>| (Kind::of(&p), holds(&p));
        let racks = made(shape(false, true, 41), (30, 0, 3), Some(Side::Diagram));
        assert_eq!(seen(racks), (Some(Kind::Racks), "3 racks, 41 units used".into()));
        let one = made(shape(false, true, 0), (0, 0, 1), None);
        assert_eq!(seen(one.clone()), (Some(Kind::Racks), "1 rack, empty".into()));
        assert_eq!(seen(Arc::new(Project { has_draft: true, ..(*one).clone() })).1, "1 rack saved");
        let runs = Shape { services: 9, ..shape(true, false, 0) };
        let runs = made(runs, (3, 0, 0), Some(Side::Services));
        assert_eq!(seen(runs), (Some(Kind::Services), "9 services, 3 devices".to_owned()));
        let network = made(shape(true, false, 0), (12, 11, 0), Some(Side::Racks));
        assert_eq!(seen(network), (Some(Kind::Network), "12 devices".into()));
        let both = made(shape(true, true, 9), (12, 11, 1), None);
        assert_eq!(seen(both), (Some(Kind::Both), "12 devices, 1 rack".into()));
        let begun = made(Shape::default(), (0, 0, 0), Some(Side::Racks));
        assert_eq!(seen(begun).0, Some(Kind::Racks));
        assert_eq!(seen(made(Shape::default(), (0, 0, 0), None)).0, Some(Kind::Network));
        assert_eq!(seen(project("p", |_| {})), (None, "Protected".into()));
        // The file is empty, and the work in it was never saved.
        let unsaved = |devices| {
            project("p", |p| {
                (p.shape, p.counts) = (Some(Shape::default()), Some(Counts { devices, links: 0, racks: 0 }));
                p.has_draft = true;
            })
        };
        assert_eq!(holds(&unsaved(0)), "Nothing saved yet");
        assert_eq!(holds(&unsaved(3)), "3 devices");
        let filter = Filter { kind: Some(Kind::Both), ..Default::default() };
        let data = Snapshot {
            projects: vec![
                made(shape(true, true, 9), (12, 11, 1), None),
                made(shape(false, true, 1), (1, 0, 1), None),
            ],
            ..Default::default()
        };
        assert!(filter.narrows());
        assert_eq!(filter.apply(&data, TODAY).len(), 1);
    }

    #[test]
    fn tasks_are_grouped_by_when_they_are_due() {
        let mut done = task("done", None);
        done.state = TaskState::Done;
        let tasks = [
            task("someday", None),
            task("later", Some(date!(2026 - 05 - 01))),
            task("late", Some(date!(2026 - 03 - 01))),
            task("now", Some(TODAY)),
            done,
        ];
        let shape = |rows: Vec<TaskRow>| -> Vec<String> {
            rows.iter()
                .map(|r| match r {
                    TaskRow::Heading(when, n) => format!("{} {n}", when.label()),
                    TaskRow::Task(t, _) => t.title.clone(),
                })
                .collect()
        };
        let rows = shape(task_rows(&tasks, TODAY, false));
        assert_eq!(rows, ["Overdue 1", "late", "Today 1", "now", "Later 1", "later", "No date 1", "someday"]);
        assert_eq!(shape(task_rows(&tasks, TODAY, true)).last().map(String::as_str), Some("done"));
    }

    #[test]
    fn a_closed_folder_hides_what_is_inside_it() {
        let folder = |id: &str, parent: Option<&str>| Folder {
            id: id.into(),
            parent: parent.map(Id::from),
            name: id.into(),
            projects: 0,
        };
        let data = Snapshot {
            folders: vec![
                folder("a", None),
                folder("b", None),
                folder("c", Some("a")),
                folder("d", Some("c")),
            ],
            ..Default::default()
        };
        let names = |closed: &[&str]| -> Vec<(String, usize)> {
            let closed = closed.iter().map(|c| Id::from(*c)).collect();
            data.tree(&closed).iter().map(|b| (b.folder.name.clone(), b.depth)).collect()
        };
        let row = |n: &str, d| (n.to_owned(), d);
        assert_eq!(names(&[]), [row("a", 0), row("c", 1), row("d", 2), row("b", 0)]);
        assert_eq!(names(&["a"]), [row("a", 0), row("b", 0)]);
        assert_eq!(data.folder_path(&"d".into()), "a / c / d");
        assert_eq!(data.within(&"a".into()).len(), 3);
    }
}
