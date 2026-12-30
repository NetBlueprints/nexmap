//! What the palette can find without asking the library, and how it ranks it.
//! It is made once when the palette opens, so each letter typed only reads it.

use std::collections::HashSet;

use gpui_kit::SharedString;
use nexmap_art::Icon;
use nexmap_engine::{
    rules::{find_restated, parse_rule, rule_label},
    topology::display_name,
};
use nexmap_ground::{find::Target, plans};
use nexmap_library::{SearchHit, Side, Status};
use nexmap_model::{CustomRule, Document, Id};
use nexmap_plan::templates::{self, TEMPLATES};

use super::commands::{Command, Needs, Scope};
use crate::editor;

/// Something that can be chosen.
#[derive(Clone)]
pub enum Choice {
    Command(&'static Command),
    Project(Id),
    /// Found in the library.
    Hit(SearchHit),
    /// Add a device of this type.
    Add(editor::Kind),
    /// Insert a ready-made design, by its key.
    Template(&'static str),
    /// Show a device that is already there.
    Device(Id),
    /// Show a service, or somebody who uses one.
    Thing(Id),
    View(Id),
    /// A floor or a room, where it is drawn.
    Stands(Target),
    Rack(Id),
    /// Keep a rule, read from what was typed.
    Rule(Box<CustomRule>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Rule,
    Recent,
    Suggested,
    Actions,
    Places,
    Devices,
    Add,
    Templates,
    Projects,
    /// Kinds of thing found in the library, in the order they were found.
    Library(u8),
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rule => "Rule",
            Self::Recent => "Recent projects",
            Self::Suggested => "Suggested",
            Self::Actions => "Actions",
            Self::Places => "Go to",
            Self::Devices => "In this design",
            Self::Add => "Add a device",
            Self::Templates => "Insert a template",
            Self::Projects => "Projects",
            Self::Library(_) => "",
        }
    }

    /// Rows shown for one group, so none crowds out the rest.
    fn most(self) -> usize {
        match self {
            Self::Devices => 30,
            Self::Actions => 12,
            _ => 8,
        }
    }
}

/// A line of the palette.
#[derive(Clone)]
pub struct Entry {
    pub choice: Choice,
    pub group: Group,
    pub icon: Icon,
    pub title: SharedString,
    /// A quieter second part, such as an address.
    pub detail: SharedString,
    pub status: Option<Status>,
    /// The title and everything else it can be found by, in lower case.
    hay: String,
    /// Where the title ends in `hay`.
    named: usize,
}

impl Entry {
    pub fn new(
        choice: Choice,
        group: Group,
        icon: Icon,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        also: &str,
    ) -> Self {
        let (title, detail) = (title.into(), detail.into());
        let mut hay = title.to_lowercase();
        let named = hay.len();
        for more in [detail.as_ref(), also] {
            hay.push('\n');
            hay.push_str(&more.to_lowercase());
        }
        Self { choice, group, icon, title, detail, status: None, hay, named }
    }

    fn command(command: &'static Command, group: Group, lifelines: bool) -> Self {
        let also = command.words(lifelines);
        Self::new(Choice::Command(command), group, command.icon, command.title, "", &also)
    }

    /// How well it answers, 0 best, or nothing when it does not.
    fn rank(&self, typed: &Typed) -> Option<u8> {
        if !typed.words.iter().all(|w| self.hay.contains(w.as_str())) {
            return None;
        }
        let title = &self.hay[..self.named];
        let first = typed.words.first()?.as_str();
        Some(match () {
            () if title == typed.bare => 0,
            () if title.starts_with(&typed.bare) => 1,
            () if title.split([' ', '-', '_', '.']).any(|w| w.starts_with(first)) => 2,
            () if typed.words.iter().any(|w| title.contains(w.as_str())) => 3,
            () => 4,
        })
    }
}

/// What was typed, ready to compare.
pub struct Typed {
    pub words: Vec<String>,
    /// Without a leading verb, because "add router" means the router.
    bare: String,
}

impl Typed {
    pub fn new(text: &str) -> Self {
        let text = text.trim().to_lowercase();
        let mut bare = text.as_str();
        for verb in ["add a ", "add ", "insert: ", "insert ", "go to ", "open ", "find "] {
            if let Some(rest) = text.strip_prefix(verb) {
                bare = rest.trim_start();
                break;
            }
        }
        let words = text.split_whitespace().map(|w| w.trim_end_matches(':').to_owned());
        Self { words: words.filter(|w| !w.is_empty()).collect(), bare: bare.to_owned() }
    }
}

/// A project to offer, from the library's list.
#[derive(Clone)]
pub struct Recent {
    pub id: Id,
    pub name: String,
    pub status: Status,
}

impl Recent {
    /// Every project, the ones opened last first.
    pub fn list<'a>(projects: impl IntoIterator<Item = &'a nexmap_library::Project>) -> Vec<Self> {
        let mut projects: Vec<_> = projects.into_iter().collect();
        projects.sort_by_key(|p| std::cmp::Reverse(p.opened_at.unwrap_or(p.added_at)));
        projects
            .into_iter()
            .map(|p| Self { id: p.id.clone(), name: p.name.clone(), status: p.status })
            .collect()
    }
}

/// What is around the palette when it opens.
#[derive(Clone)]
pub struct Around {
    pub scope: Scope,
    pub projects: Vec<Recent>,
    /// Protected projects the library can only find by name.
    pub sealed: usize,
    /// The open design, with what is selected in it and its project.
    pub document: Option<Document>,
    pub selection: HashSet<Id>,
    /// The side the design is about, while it has only that one.
    pub alone: Option<Side>,
    /// Lifelines is on in the settings. The palette asks for that itself.
    pub lifelines: bool,
    /// This design has something there, which can be gone to also while it is off.
    pub has_lifelines: bool,
    /// The same for the floors.
    pub floors: bool,
    pub has_floors: bool,
    pub current: Option<Id>,
}

impl Around {
    pub fn new(scope: Scope) -> Self {
        Self {
            scope,
            projects: Vec::new(),
            sealed: 0,
            document: None,
            selection: HashSet::new(),
            alone: None,
            lifelines: true,
            has_lifelines: false,
            floors: true,
            has_floors: false,
            current: None,
        }
    }

    fn chosen_device(&self) -> Option<&nexmap_model::Device> {
        let mut chosen = self.selection.iter();
        let (only, None) = (chosen.next()?, chosen.next()) else { return None };
        self.document.as_ref()?.devices.get(only.as_str())
    }

    fn offers(&self, command: &Command) -> bool {
        // What joins the two sides says nothing to a design that has one.
        const JOINING: [&str; 3] = ["app::AddRackGear", "rack::PatchFromDiagram", "rack::ShowCompare"];
        if self.alone.is_some() && JOINING.contains(&command.name()) {
            return false;
        }
        let to_lifelines = command.name() == "app::OpenServices" && !self.has_lifelines;
        if !self.lifelines && (command.begins_lifelines() || to_lifelines) {
            return false;
        }
        let to_floors = ["app::OpenFloors", "app::ShowOnFloor"].contains(&command.name()) && !self.has_floors;
        if !self.floors && (command.begins_floors() || to_floors) {
            return false;
        }
        let here = command.scope == Scope::Everywhere || command.scope == self.scope;
        here && match command.needs {
            Needs::Nothing => true,
            Needs::Project => self.document.is_some(),
            Needs::Selection => !self.selection.is_empty(),
            Needs::Several => self.selection.len() > 1,
            Needs::Device => self.chosen_device().is_some(),
            Needs::Keyboard => false,
        }
    }
}

pub struct Index {
    around: Around,
    entries: Vec<Entry>,
}

impl Index {
    pub fn new(around: Around) -> Self {
        let offered = Command::all().filter(|c| around.offers(c));
        let mut entries: Vec<Entry> =
            offered.map(|c| Entry::command(c, Group::Actions, around.lifelines)).collect();
        // Whoever has a design open and types "lifelines" means that of the design.
        let at =
            |name| entries.iter().position(|e| matches!(e.choice, Choice::Command(c) if c.name() == name));
        if let (Some(new), Some(way)) = (at("app::NewServices"), at("app::OpenServices"))
            && new < way
        {
            entries[new..=way].rotate_right(1);
        }
        if let Some(document) = &around.document {
            let joined = around.chosen_device().map(|d| format!("joined to {}", display_name(d)));
            // These are for the diagram, and a design that is only racks has none.
            let draws = around.alone != Some(Side::Racks);
            entries.extend(editor::device_types().filter(|_| draws).map(|(kind, icon, label, also)| {
                Entry::new(
                    Choice::Add(kind.into()),
                    Group::Add,
                    icon,
                    label,
                    joined.clone().unwrap_or_default(),
                    &format!("add insert new a {also}"),
                )
            }));
            entries.extend(editor::device_looks().filter(|_| draws).map(|(kind, icon, title, also)| {
                Entry::new(
                    Choice::Add(kind),
                    Group::Add,
                    icon,
                    title,
                    joined.clone().unwrap_or_default(),
                    &format!("add insert new a {also}"),
                )
            }));
            entries.extend(TEMPLATES.iter().filter(|_| draws).map(|t| {
                Entry::new(
                    Choice::Template(t.key),
                    Group::Templates,
                    Icon::Template,
                    t.name,
                    "",
                    &format!("insert add template {}", t.key),
                )
            }));
            entries.extend(document.views.iter().map(|v| {
                Entry::new(
                    Choice::View(v.id.clone()),
                    Group::Places,
                    Icon::Show,
                    v.name.clone(),
                    "View",
                    "saved show",
                )
            }));
            entries.extend(document.racks.iter().map(|r| {
                let place = document.location_name(r);
                Entry::new(
                    Choice::Rack(r.id.clone()),
                    Group::Places,
                    Icon::Rack,
                    r.name.clone(),
                    "Rack",
                    &place,
                )
            }));
            entries.extend(document.floor_plans.iter().map(|plan| {
                let (name, target) = (plans::told_apart(document, plan), Target::Floor(plan.id.clone()));
                Entry::new(Choice::Stands(target), Group::Places, Icon::Layers, name, "Floor", "plan storey")
            }));
            let mut drawn = HashSet::new();
            entries.extend(document.room_outlines.iter().filter_map(|outline| {
                let room = document.locations.get(outline.location_id.as_ref()?.as_str())?;
                let plan = document.floor_plans.get(outline.floor_plan_id.as_str())?;
                let target = Target::Room(room.id.clone());
                let detail = format!("Room, {}", plans::told_apart(document, plan));
                drawn.insert(room.id.clone()).then(|| {
                    let code = room.code.as_deref().unwrap_or_default();
                    Entry::new(
                        Choice::Stands(target),
                        Group::Places,
                        Icon::Shape,
                        room.name.clone(),
                        detail,
                        code,
                    )
                })
            }));
            entries.extend(document.devices.iter().map(device));
            let known = |s: &nexmap_model::Service| {
                s.kind.as_deref().and_then(nexmap_services::find).map_or("", |k| k.name)
            };
            entries.extend(document.services.iter().map(|s| {
                let also = format!("service {} {}", known(s), s.address.as_deref().unwrap_or_default());
                let choice = Choice::Thing(s.id.clone());
                Entry::new(choice, Group::Devices, Icon::Isometric, s.name.clone(), known(s), &also)
            }));
            entries.extend(document.people.iter().map(|p| {
                let role = p.role.clone().unwrap_or_default();
                let choice = Choice::Thing(p.id.clone());
                Entry::new(choice, Group::Devices, Icon::People, p.name.clone(), role, "people team person")
            }));
        }
        let mut this = Self { around, entries };
        this.add_projects();
        this
    }

    /// Offers these projects, which are read from the library a moment later.
    pub fn set_projects(&mut self, projects: Vec<Recent>, sealed: usize) {
        self.entries.retain(|e| e.group != Group::Projects);
        (self.around.projects, self.around.sealed) = (projects, sealed);
        self.add_projects();
    }

    fn add_projects(&mut self) {
        let projects = self.around.projects.iter().filter(|p| Some(&p.id) != self.around.current.as_ref());
        self.entries.extend(projects.map(|p| project(p, Group::Projects)));
    }

    pub fn around(&self) -> &Around {
        &self.around
    }

    /// Somebody looks for Lifelines or the floors by name, and that is off: where it is
    /// turned on.
    pub fn where_it_is(&self, text: &str) -> Option<String> {
        let text = text.trim().to_lowercase();
        let around = &self.around;
        let off = [
            (crate::running::name(), !around.lifelines && !around.has_lifelines),
            (crate::ground::name(), !around.floors && !around.has_floors),
        ];
        let (name, _) = off
            .into_iter()
            .find(|(name, off)| *off && text.len() > 3 && name.to_lowercase().starts_with(&text))?;
        Some(format!("{name} is off. Turn it on in the settings, under Canvas."))
    }

    /// What to offer before anything is typed.
    pub fn start(&self) -> Vec<Entry> {
        let recent = |most: usize| {
            let others = self.around.projects.iter().filter(|p| Some(&p.id) != self.around.current.as_ref());
            others.take(most).map(|p| project(p, Group::Recent)).collect::<Vec<_>>()
        };
        let named = |names: &[&str], group: Group| -> Vec<Entry> {
            let found = names.iter().filter_map(|n| Command::named(n));
            found
                .filter(|c| self.around.offers(c))
                .map(|c| Entry::command(c, group, self.around.lifelines))
                .collect()
        };
        match self.around.scope {
            Scope::Home | Scope::Everywhere => {
                let mut all = recent(5);
                all.extend(named(
                    &["home::ShowOverview", "home::ShowProjects", "home::ShowTasks"],
                    Group::Places,
                ));
                all.extend(named(
                    &["app::NewDiagram", "app::NewRackDesign", "app::OpenFile", "app::OpenSettings"],
                    Group::Actions,
                ));
                all
            }
            scope => {
                let suited: &[&str] = match (scope, self.around.selection.len()) {
                    (Scope::Racks, 0) => &[
                        "rack::AddRack",
                        "rack::ConnectPorts",
                        "rack::FlipSide",
                        "rack::AddNote",
                        "app::Present",
                    ],
                    (Scope::Racks, _) => {
                        &["rack::Duplicate", "rack::Unmount", "rack::AddNote", "rack::Delete", "app::Present"]
                    }
                    (_, 0) => &[
                        "canvas::AddDevice",
                        "canvas::TidyUp",
                        "canvas::AssignAddresses",
                        "canvas::ToggleStressTest",
                        "app::Present",
                    ],
                    (_, 1) => &[
                        "canvas::AddTwin",
                        "workbench::CheckPath",
                        "canvas::ZoomToSelection",
                        "canvas::Rename",
                        "canvas::Duplicate",
                    ],
                    _ => &[
                        "canvas::TidyUp",
                        "canvas::Group",
                        "canvas::AlignTop",
                        "canvas::DistributeAcross",
                        "canvas::Duplicate",
                    ],
                };
                let mut all = named(suited, Group::Suggested);
                let other = if scope == Scope::Racks { "app::OpenDiagram" } else { "app::OpenRacks" };
                if self.around.alone.is_none() {
                    all.extend(named(&[other], Group::Places));
                }
                all.extend(self.entries.iter().filter(|e| e.group == Group::Places).take(5).cloned());
                all.extend(recent(3));
                all
            }
        }
    }

    /// What answers the words typed, best group first, and how many of each group
    /// there were in all.
    pub fn find(&self, text: &str) -> (Vec<Entry>, Vec<(Group, usize)>) {
        let typed = Typed::new(text);
        let mut found: Vec<(u8, Group, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| Some((e.rank(&typed)?, e.group, i)))
            .collect();
        found.sort_unstable();
        // Groups come in the order of their best answer.
        let mut groups: Vec<(Group, usize)> = Vec::new();
        for (_, group, _) in &found {
            match groups.iter_mut().find(|(g, _)| g == group) {
                Some((_, count)) => *count += 1,
                None => groups.push((*group, 1)),
            }
        }
        let mut out: Vec<Entry> = self.rule(text).into_iter().collect();
        for (group, _) in &groups {
            let own = found.iter().filter(|(_, g, _)| g == group).take(group.most());
            out.extend(own.filter_map(|(_, _, i)| self.entries.get(*i).cloned()));
        }
        (out, groups)
    }

    /// The rule a sentence makes, if it is one.
    fn rule(&self, text: &str) -> Option<Entry> {
        let document = self.around.document.as_ref().filter(|_| self.around.alone != Some(Side::Racks))?;
        let rule = parse_rule(document, text)?;
        let detail = match find_restated(document, &rule) {
            Some(same) if same.min == rule.min => "Already a rule here",
            Some(_) => "Changes the rule you have",
            None => "Add this rule",
        };
        let title = rule_label(&rule);
        Some(Entry::new(Choice::Rule(Box::new(rule)), Group::Rule, Icon::Rule, title, detail, ""))
    }
}

fn project(project: &Recent, group: Group) -> Entry {
    let choice = Choice::Project(project.id.clone());
    let name = project.name.clone();
    let entry = Entry::new(choice, group, Icon::Topology, name, "", "project open");
    Entry { status: Some(project.status), ..entry }
}

fn device(d: &nexmap_model::Device) -> Entry {
    let text = |t: &Option<String>| t.clone().unwrap_or_default();
    let also = [
        d.device_type.label(),
        &editor::described(d),
        &text(&d.role),
        &text(&d.vendor),
        &text(&d.model),
        &text(&d.location),
        &text(&d.asset_tag),
    ]
    .join(" ");
    Entry::new(
        Choice::Device(d.id.clone()),
        Group::Devices,
        editor::device_icon(&d.device_type),
        display_name(d).to_owned(),
        text(&d.management_ip),
        &also,
    )
}

trait Placed {
    fn location_name(&self, rack: &nexmap_model::Rack) -> String;
}

impl Placed for Document {
    fn location_name(&self, rack: &nexmap_model::Rack) -> String {
        let own = rack.location_id.as_ref().and_then(|id| self.locations.get(id.as_str()));
        own.map(|l| l.name.clone()).or_else(|| rack.site.clone()).unwrap_or_default()
    }
}

/// The name of a template, for telling people what was put in.
pub fn template_name(key: &str) -> &'static str {
    templates::TEMPLATES.iter().find(|t| t.key == key).map_or("template", |t| t.name)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::time::Instant;

    use nexmap_model::{Device, DeviceType, RuleKind};

    use super::*;

    fn office() -> Around {
        let document = templates::build("small-office").unwrap();
        Around { document: Some(document), ..Around::new(Scope::Diagram) }
    }

    fn titles(around: Around, text: &str) -> Vec<String> {
        Index::new(around).find(text).0.iter().map(|e| e.title.to_string()).collect()
    }

    #[test]
    fn a_verb_before_a_device_type_finds_the_type_first() {
        assert_eq!(titles(office(), "add router")[0], "Router");
        assert_eq!(titles(office(), "Insert: Home network")[0], "Home network");
        assert_eq!(titles(office(), "add dome camera")[0], "Camera, dome");
        assert_eq!(titles(office(), "auto address")[0], "Assign addresses");
    }

    #[test]
    fn a_sentence_that_is_a_rule_is_offered_as_one() {
        let index = Index::new(office());
        let (found, _) = index.find("every camera lives in CCTV");
        let Choice::Rule(rule) = &found[0].choice else { panic!("not a rule") };
        assert_eq!(rule.kind, RuleKind::Placement);
        assert!(index.find("every").0.iter().all(|e| !matches!(e.choice, Choice::Rule(_))));
    }

    #[test]
    fn what_needs_a_selection_is_offered_only_with_one() {
        let has = |around: Around| titles(around, "group").contains(&"Group".to_owned());
        assert!(!has(office()));
        let mut around = office();
        around.selection = around.document.iter().flat_map(|d| d.devices.ids().take(2).cloned()).collect();
        assert!(has(around));
    }

    #[test]
    fn rooms_are_found_by_their_older_name_too() {
        let racks = || Around { scope: Scope::Racks, ..office() };
        for word in ["area", "room"] {
            let found = titles(racks(), word);
            for title in ["New room", "All rooms", "Move to room"] {
                assert!(found.contains(&title.to_owned()), "{word}: {title} is not among {found:?}");
            }
        }
    }

    /// Every command, wherever one may be, with what is there and what is chosen.
    #[test]
    fn with_lifelines_off_no_command_begins_something_of_it() {
        const WORDS: [&str; 7] =
            ["", "lifelines", "services", "docker", "virtual machines", "containers", "what runs"];
        for (scope, has_lifelines) in Scope::ALL.into_iter().flat_map(|s| [(s, false), (s, true)]) {
            for document in [None, office().document] {
                let named = |lifelines: bool, text: &str| -> Vec<&'static str> {
                    let around = Around {
                        document: document.clone(),
                        selection: document.iter().flat_map(|d| d.devices.ids().take(1).cloned()).collect(),
                        lifelines,
                        has_lifelines,
                        ..Around::new(scope)
                    };
                    let index = Index::new(around);
                    let entries = if text.is_empty() { index.entries } else { index.find(text).0 };
                    let command = |e: &Entry| match e.choice {
                        Choice::Command(c) => Some(c.name()),
                        _ => None,
                    };
                    entries.iter().filter_map(command).collect()
                };
                let what = format!("{scope:?}, {has_lifelines}, {}", document.is_some());
                for word in WORDS {
                    let off = named(false, word);
                    assert!(!off.contains(&"app::NewServices"), "{what}: {word}");
                    let goes = off.contains(&"app::OpenServices");
                    assert!(!goes || (has_lifelines && document.is_some()), "{what}: {word}");
                }
                let all = named(true, "lifelines");
                assert!(all.contains(&"app::NewServices"), "{what}");
                let first = if document.is_some() { "app::OpenServices" } else { "app::NewServices" };
                assert_eq!(all[0], first, "{what}");
                // The way there is found by that name wherever there is one.
                let goes = |lifelines| named(lifelines, "lifelines").contains(&"app::OpenServices");
                assert_eq!(goes(true), document.is_some(), "{what}");
                assert_eq!(goes(false), document.is_some() && has_lifelines, "{what}");
                // Where there is nothing of it, nothing is found by its name either.
                if !has_lifelines && scope != Scope::Plan {
                    assert_eq!(named(false, "lifelines"), Vec::<&str>::new(), "{what}");
                }
            }
        }
    }

    #[test]
    fn with_the_floors_off_only_a_design_that_has_some_leads_there() {
        for (floors, has_floors) in [(false, false), (false, true), (true, false)] {
            let around = Around { floors, has_floors, ..office() };
            let index = Index::new(around);
            let goes = |e: &Entry| matches!(e.choice, Choice::Command(c) if c.name() == "app::OpenFloors");
            assert_eq!(index.entries.iter().any(goes), floors || has_floors);
            let words = index.where_it_is("wherea");
            assert_eq!(words.is_some(), !floors && !has_floors, "{words:?}");
            let begins = |e: &Entry| matches!(e.choice, Choice::Command(c) if c.begins_floors());
            assert!(floors || !index.entries.iter().any(begins));
        }
    }

    #[test]
    fn with_lifelines_off_its_name_says_where_to_turn_it_on() {
        let said = |lifelines, has_lifelines, text| {
            let around = Around { lifelines, has_lifelines, ..Around::new(Scope::Home) };
            Index::new(around).where_it_is(text).is_some()
        };
        assert!(said(false, false, "lifelines") && said(false, false, " Life"));
        assert!(!said(true, false, "lifelines") && !said(false, true, "lifelines"));
        assert!(!said(false, false, "") && !said(false, false, "line") && !said(false, false, "lifelines 2"));
    }

    #[test]
    fn five_thousand_devices_are_searched_within_a_frame() {
        let mut document = Document::new("Large");
        let layer = document.layers.at(0).unwrap().id.clone();
        for i in 0..5000 {
            let device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            document.devices.insert(Device { name: format!("SW-{i:04}"), ..device });
        }
        let index = Index::new(Around { document: Some(document), ..Around::new(Scope::Diagram) });
        let start = Instant::now();
        let (found, groups) = index.find("sw-49");
        // Generous, because tests run without optimisation and beside each other.
        assert!(start.elapsed().as_millis() < 150, "{:?}", start.elapsed());
        assert_eq!(groups, [(Group::Devices, 100)]);
        assert_eq!(found.len(), Group::Devices.most());
        assert_eq!(found[0].title, "SW-4900");
    }
}
