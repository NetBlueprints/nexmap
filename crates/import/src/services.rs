//! A table of services: what each runs on, what it needs and who looks after it.
//!
//! People write names in such a table, and seldom twice the same way. A name is taken where it
//! is that of something but for capitals and spaces. One that is only near, or fits nothing, is a
//! [`Question`], which is asked once however often the name is there. Until somebody answers, it
//! is left out and named.

use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
};

use nexmap_model::{
    Device, DeviceType, Document, Id, Lifecycle, Need, Person, PersonKind, Running, Service, ServicePort,
    StartOrder, Target, TargetKind, carries_others,
};

use nexmap_running::plan::{need_list, need_words};

use crate::{
    csv::{Field, Table, heading_row_is},
    kinds::{guess_type, named_kind},
    limits,
    preview::{Change, Edit, Group, Plan, ServiceValue, grid, new_device},
    text::{count, long, same_text, short, tidy},
};

mod names;
mod order;
mod words;

pub use words::find_services;
pub(crate) use words::{HEADINGS, are_these, heading};

use names::{Index, Thing, key, near};
use order::{Scale, order_words};
use words::{
    Spot, Wanted, bare, is_internet, is_machine_list, is_online, is_open, kind_of, own_kind, ports, spots,
    wanted,
};

/// What a name in the table means.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Meant {
    /// Something in the design.
    Device(Id),
    Service(Id),
    Internet,
    /// The service in this row of the sheet.
    Row(usize),
    /// A machine that comes in with the table, by its name as it is looked for.
    Machine(String),
    NewService,
    NewMachine,
    LeaveOut,
    /// Of names with a stroke between them, for the whole table.
    Both,
    OneIsEnough,
    /// Of a scale such as "1, 2, 3", for the whole table: which end is started first.
    LowFirst,
    HighFirst,
    /// Of one word among others that say their order.
    First,
    Soon,
    Later,
}

/// What a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Asked {
    /// Something that is needed.
    Need,
    /// What something runs on, and perhaps is needed as well.
    Place,
    /// Whether "A/B" is both or either.
    Together,
    /// Which end of the scale in "Priority" comes first.
    Scale,
    /// When something comes, where its own word does not say it as the others do.
    Step,
}

/// Something that a name could be.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub meant: Meant,
    pub name: String,
    /// "server", or "row 12".
    pub about: String,
}

/// Something that only the person knows.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// The same after a refresh, so that an answer stays.
    pub key: String,
    pub asked: Asked,
    /// As the table has it.
    pub name: String,
    /// The rows of the sheet that it is in.
    pub rows: Vec<usize>,
    /// Everything it could be, the likeliest first.
    pub offers: Vec<Offer>,
    /// How many of those are likely.
    pub near: usize,
    pub answer: Option<Meant>,
}

/// What somebody has said about a table of services.
#[derive(Clone, Debug, Default)]
pub struct Choices {
    /// The cells were looked at for columns whose headings say nothing.
    pub(crate) looked: bool,
    /// Columns that were only found that way.
    guessed: Vec<Field>,
    answers: HashMap<String, Meant>,
    /// Where nothing stands in "Runs on", it is the same as in the row above.
    pub blank_repeats: bool,
}

impl Question {
    /// "row 12", or "rows 4, 7 and 9".
    pub fn place(&self) -> String {
        in_rows(&self.rows)
    }
}

impl Choices {
    /// Answers a [`Question`], or takes the answer back.
    pub fn answer(&mut self, key: &str, meant: Option<Meant>) {
        match meant {
            Some(meant) => self.answers.insert(key.to_owned(), meant),
            None => self.answers.remove(key),
        };
    }
}

/// Finds the columns that no heading names by what stands in them. Somebody who chooses another
/// one is not talked into this again.
pub(crate) fn recognise(table: &mut Table, document: &Document) {
    if std::mem::replace(&mut table.services.looked, true) {
        return;
    }
    table.services.guessed.clear();
    let used: HashSet<usize> = table.kind().fields().filter_map(|f| table.column(f)).collect();
    let free: Vec<usize> = (0..table.headings().len()).filter(|c| !used.contains(c)).collect();
    // Enough to know, however long the table is.
    let cells = |column: usize| -> Vec<&str> {
        let rows = table.rows().iter().take(300).filter_map(|row| row.get(column));
        rows.map(|c| c.trim()).filter(|c| !c.is_empty()).collect()
    };
    let mostly = |part: usize, all: usize| all > 1 && part * 5 >= all * 3;
    let is_text = |c: &&&str| c.chars().any(char::is_alphabetic);
    let name = table.column(Field::Name).or_else(|| {
        free.iter().copied().find(|c| {
            let all = cells(*c);
            let own: HashSet<String> = all.iter().filter(is_text).map(|c| key(c)).collect();
            all.len() * 5 >= table.rows().len().min(300) * 4 && mostly(own.len(), all.len())
        })
    });
    let Some(name) = name else { return };
    let free: Vec<usize> = free.into_iter().filter(|c| *c != name).collect();
    let services: HashSet<String> = cells(name).into_iter().map(key).collect();
    let there = document.services.iter().map(|s| &s.name);
    let services: HashSet<String> = there.map(|n| key(n)).chain(services).collect();
    let devices: HashSet<String> = document.devices.iter().map(|d| key(&d.name)).collect();
    let is_place = |c: &&&str| devices.contains(&key(c)) || machine_word(c).is_some();
    let place = free.iter().copied().find(|c| {
        let all = cells(*c);
        table.column(Field::RunsOn).is_none() && mostly(all.iter().filter(is_place).count(), all.len())
    });
    let known = |t: &str| services.contains(&key(t)) || devices.contains(&key(t));
    let is_need = |c: &&&str| {
        let all = wanted(c, &known);
        !all.is_empty() && all.iter().any(|w| w.names.iter().any(|n| known(n)))
    };
    let needs = free.iter().copied().filter(|c| Some(*c) != place).find(|c| {
        let all = cells(*c);
        table.column(Field::Needs).is_none() && mostly(all.iter().filter(is_need).count(), all.len())
    });
    let found = [(Field::Name, Some(name)), (Field::RunsOn, place), (Field::Needs, needs)];
    for (field, column) in found {
        if column.is_some() && table.column(field).is_none() {
            table.set_column(field, column);
            table.services.guessed.push(field);
        }
    }
}

/// The type of machine that a word in a name stands for, as in "office-nas" and "LAPTOP-3".
fn machine_word(name: &str) -> Option<DeviceType> {
    use DeviceType::{EndUser, Laptop, Nas, Server, Storage, Vm};
    let carries = |kind: &DeviceType| matches!(kind, Server | Nas | Storage | EndUser | Laptop | Vm);
    let words = name.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() > 1);
    let own = words.filter_map(|w| match w.to_lowercase().as_str() {
        // Too short for a type elsewhere, and plain where something runs on it.
        "pi" | "rpi" | "raspi" | "pve" | "esx" | "esxi" | "hv" | "hyperv" | "vmhost" => Some(Server),
        _ => named_kind(w).map(|(kind, _)| kind),
    });
    own.into_iter().find(carries).or_else(|| Some(guess_type(name, "")).filter(carries))
}

/// What a machine is by its name, as in a list of devices. Something runs on it, so it is a server
/// where the name says nothing.
pub fn machine_type(name: &str) -> DeviceType {
    if words::is_cloud(name) {
        return DeviceType::Cloud;
    }
    let named = || named_kind(name).map(|(kind, _)| kind);
    let guess = || Some(guess_type(name, "")).filter(|kind| *kind != DeviceType::Generic);
    machine_word(name).or_else(named).or_else(guess).unwrap_or(DeviceType::Server)
}

/// One row, as far as it can be read by itself.
struct Row {
    /// Its number in the sheet.
    n: usize,
    own: Service,
    spots: Vec<Spot>,
    needs: String,
    /// What it goes on without.
    better: String,
    /// The names in it, as they are looked for.
    named: HashSet<String>,
    /// The names it runs on, in the same way.
    places: HashSet<String>,
    /// A cell of it was not understood, so the table says something else than the design.
    is_odd: bool,
    owner: String,
    /// What says when it is started again.
    order: String,
    /// Nothing but a name stands in it.
    is_bare: bool,
    /// The one in the design that it is.
    same: Option<Id>,
}

/// What a name turned out to be.
enum Found {
    Is(Target),
    /// Nobody has said yet.
    Open,
    /// It is passed over, and that is told.
    Nothing,
}

impl Row {
    fn key(&self) -> String {
        key(&self.own.name)
    }

    fn id(&self) -> &Id {
        self.same.as_ref().unwrap_or(&self.own.id)
    }
}

/// More places than this nothing moves between.
const MOST_SPOTS: usize = 20;
/// So many names are held against all others. In a list that people wrote only a few are odd.
const MOST_LOOKED_FOR: usize = 500;

struct Reader<'a, 'b> {
    table: &'a Table,
    document: &'a Document,
    running: Running<'a>,
    plan: &'b mut Plan,
    rows: Vec<Row>,
    questions: Vec<Question>,
    /// How many names were held against all others.
    looked: usize,
    /// The machines that come in, by name.
    machines: HashMap<String, Id>,
    /// Services that somebody has said are new, by the name that needs them.
    others: HashMap<String, Id>,
    people: Vec<Person>,
}

pub(crate) fn plan(table: &Table, document: &Document, plan: &mut Plan) {
    for field in &table.services.guessed {
        if let Some(column) = table.column(*field) {
            plan.notes.add(format!(
                "\"{}\" is taken for \"{}\" by what stands in it. Choose another column if it is not.",
                tidy(&table.headings()[column], 60),
                field.label()
            ));
        }
    }
    let (rows, questions) = (Vec::new(), Vec::new());
    let (machines, others, people) = (HashMap::new(), HashMap::new(), Vec::new());
    let looked = 0;
    let mut reader = Reader {
        table,
        document,
        running: Running::new(document),
        plan,
        rows,
        questions,
        looked,
        machines,
        others,
        people,
    };
    reader.read();
    reader.find_places();
    // Joined first: a row that says nothing about its place would take the service for itself.
    reader.join_doubles();
    reader.find_same();
    reader.pass_by_addresses();
    reader.orders();
    let needs = reader.find_needs();
    reader.keepers();
    reader.changes(needs);
    reader.tell();
}

/// "Rows 4, 7 and 9", or how many when they are many.
fn in_rows(rows: &[usize]) -> String {
    match rows {
        [one] => format!("row {one}"),
        [all @ .., last] if rows.len() < 7 => {
            let all: Vec<String> = all.iter().map(usize::to_string).collect();
            format!("rows {} and {last}", all.join(", "))
        }
        all => format!("{} rows", all.len()),
    }
}

impl Reader<'_, '_> {
    /// Reads each row by itself.
    fn read(&mut self) {
        let table = self.table;
        let heading = table.column(Field::Name).map(|c| heading(&table.headings()[c]));
        let is_vms = heading.is_some_and(|h| is_machine_list(&h));
        let mut titles = Vec::new();
        let mut above: Option<String> = None;
        let mut odd_kinds: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, row) in table.rows().iter().enumerate() {
            let n = table.number(i);
            if heading_row_is(row, table.headings()) {
                continue;
            }
            let text = |field| table.cell(row, field).unwrap_or_default().to_owned();
            let name = table.short(row, Field::Name).filter(|_| !table.is_filled(i, Field::Name));
            let Some(name) = name else {
                // More lines of the service above, as beside a cell that spans several rows.
                let more = [Field::Needs, Field::Notes, Field::Better].map(text);
                let read = [Field::Name, Field::Needs, Field::Notes, Field::Better];
                let rest = table.kind().fields().filter(|f| !read.contains(f) && !text(*f).is_empty());
                let rest: Vec<String> = rest.map(|f| format!("\"{}\"", tidy(&text(f), 40))).collect();
                let filled = row.iter().filter(|c| !c.trim().is_empty()).count();
                match self.rows.last_mut() {
                    // "FINANCE" above the rows of a department.
                    _ if filled < 2 && more[0].is_empty() && more[2].is_empty() => titles.push(n),
                    Some(last) if more.iter().any(|t| !t.is_empty()) => {
                        add_lines(&mut last.needs, &more[0]);
                        add_lines(&mut last.better, &more[2]);
                        let has_room = last.own.notes.as_ref().is_none_or(|t| t.len() < limits::MAX_TEXT);
                        let more = long(&more[1]).filter(|m| has_room && last.own.notes.as_ref() != Some(m));
                        if let Some(more) = more {
                            last.own.notes =
                                Some(last.own.notes.take().map_or(more.clone(), |t| t + "\n" + &more));
                        }
                        if !rest.is_empty() {
                            self.plan.left_out.add(format!(
                                "Row {n} has no name, so it goes with {}. {} in it is left out.",
                                last.own.name,
                                rest.join(", ")
                            ));
                        }
                    }
                    _ => self.plan.skip(format!("Row {n} has no name, so it was skipped.")),
                }
                continue;
            };
            if self.rows.len() >= limits::MAX_SERVICES {
                self.plan.skipped += table.rows().len() - i;
                self.plan.left_out.add(format!(
                    "Only the first {} services were read. Split the table to import the rest.",
                    limits::MAX_SERVICES
                ));
                break;
            }
            let mut place = text(Field::RunsOn);
            if place.is_empty() && table.services.blank_repeats {
                place = above.clone().unwrap_or_default();
            }
            above = Some(place.clone());
            let mut own = Service::new(name.clone());
            let said = text(Field::Type);
            let kind = kind_of(&said);
            if let Some(kind) = kind {
                own.kind = Some(kind.slug.to_owned());
            } else if !said.is_empty() {
                let said = tidy(&said, 60);
                match odd_kinds.iter_mut().find(|(own, _)| same_text(own, &said)) {
                    Some((_, rows)) => rows.push(n),
                    None => odd_kinds.push((said, vec![n])),
                }
            }
            if own.kind.is_none() {
                let guess = if is_vms { Some("virtual-machine") } else { own_kind(&name).map(|k| k.slug) };
                own.kind = guess.map(str::to_owned);
                // The list says itself that it is one of virtual machines.
                own.suggested = guess.filter(|_| !is_vms).map(|_| "kind".to_owned()).into_iter().collect();
            }
            self.address(&mut own, &text(Field::Address));
            let (all, odd_ports) = ports(&text(Field::ServicePorts));
            own.ports = all;
            if !odd_ports.is_empty() {
                let is = if odd_ports.len() == 1 { "is not a port" } else { "are not ports" };
                let odd = tidy(&odd_ports.join(" "), 80);
                self.plan.left_out.add(format!("Row {n}: \"{odd}\" {is}, and left out."));
            }
            self.say_cut(n, row);
            let status = text(Field::Status);
            own.status = self.status(&status, n);
            let is_odd = !odd_ports.is_empty()
                || own.status.is_none() && !status.is_empty()
                || kind.is_none() && !text(Field::Type).is_empty();
            own.notes = long(&text(Field::Notes));
            own.priority = short(&text(Field::Priority)).filter(|t| !words::is_nothing(t) && !is_open(t));
            let filled = row.iter().filter(|c| !c.trim().is_empty()).count();
            // What is known of the machines is filled in when all of them are.
            self.rows.push(Row {
                n,
                own,
                spots: Vec::new(),
                needs: text(Field::Needs),
                better: text(Field::Better),
                named: HashSet::new(),
                places: HashSet::new(),
                is_odd,
                owner: text(Field::Owner),
                order: text(Field::StartOrder),
                is_bare: filled < 2,
                same: None,
            });
            if let Some(last) = self.rows.last_mut() {
                let cell = |name| Spot { name, way: Vec::new() };
                last.spots = vec![cell(place), cell(text(Field::MovesTo))];
            }
        }
        if !titles.is_empty() {
            self.plan.notes.add(format!("What stands alone in {} is taken for a title.", in_rows(&titles)));
        }
        for (said, rows) in odd_kinds {
            self.plan.notes.add(format!(
                "\"{said}\" is not a kind of service NexMap knows ({}), so it is left blank.",
                in_rows(&rows)
            ));
        }
    }

    /// Says which cells hold more than there is room for.
    fn say_cut(&mut self, n: usize, row: &[String]) {
        for field in self.table.kind().fields() {
            let cell = self.table.cell(row, field).unwrap_or_default();
            let most = match field {
                Field::Notes => limits::MAX_TEXT,
                Field::Name | Field::Address | Field::Priority => limits::MAX_NAME,
                _ => continue,
            };
            if cell.trim().len() > most {
                self.plan.left_out.add(format!(
                    "Row {n}: \"{}\" is longer than there is room for, so its end is left out.",
                    field.label()
                ));
            }
        }
    }

    fn address(&self, own: &mut Service, text: &str) {
        let parts: Vec<&str> =
            text.split([',', ';', '\n', ' ']).map(str::trim).filter(|p| !p.is_empty()).collect();
        let is_ip = |t: &str| t.split('/').next().is_some_and(|t| t.parse::<IpAddr>().is_ok());
        // A number and a name are two things that are known of it.
        match parts.as_slice() {
            [a, b] if is_ip(a) != is_ip(b) && [a, b].iter().all(|t| t.contains(['.', ':'])) => {
                let (number, name) = if is_ip(a) { (a, b) } else { (b, a) };
                (own.address, own.public_name) = (short(number), short(name));
            }
            _ => own.address = short(text).filter(|t| !words::is_nothing(t) && !is_open(t)),
        }
    }

    fn status(&mut self, text: &str, n: usize) -> Option<Lifecycle> {
        let lower: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        let status = match lower.as_str() {
            "" => return None,
            "poweredon" | "on" | "running" | "live" | "production" | "prod" | "up" | "ok" | "aktiv"
            | "inuse" | "started" | "yes" => Lifecycle::Active,
            "undermaintenance" => Lifecycle::Maintenance,
            "takenoutofuse" | "retired" | "outofuse" | "old" => Lifecycle::Decommissioned,
            "geplant" | "gepland" | "future" => Lifecycle::Planned,
            _ => {
                let known = Lifecycle::ALL.iter().find(|s| same_text(s.as_str(), text));
                if known.is_none() {
                    let text = tidy(text, 60);
                    self.plan
                        .notes
                        .add(format!("Row {n}: \"{text}\" is not a status NexMap knows, so it is left out."));
                }
                known?.clone()
            }
        };
        Some(status)
    }

    /// The machines and what is on them that other things can run on.
    fn carriers(&self) -> Vec<Thing> {
        let mut out: Vec<Thing> = self.document.devices.iter().map(device_thing).collect();
        let carries = |kind: &Option<String>| kind.as_deref().is_some_and(carries_others);
        // What something runs on already is one too, whatever kind it is.
        let on: HashSet<&Id> =
            self.document.services.iter().flat_map(|s| &s.runs_on).filter_map(Target::service_id).collect();
        let own = self.document.services.iter().filter(|s| carries(&s.kind) || on.contains(&s.id));
        out.extend(own.map(|s| self.service_thing(s)));
        let there: HashSet<String> =
            out.iter().filter(|t| matches!(t.meant, Meant::Service(_))).map(|t| key(&t.name)).collect();
        let rows = self.rows.iter().filter(|r| carries(&r.own.kind) && !there.contains(&r.key()));
        out.extend(rows.map(row_thing));
        out
    }

    fn service_thing(&self, own: &Service) -> Thing {
        let name = |t: &Target| {
            let device = self.document.devices.get(t.device_id()?.as_str());
            device.map(|d| &d.name)
        };
        let service = |t: &Target| self.document.services.get(t.service_id()?.as_str()).map(|s| &s.name);
        let way = self.running.way_down(&own.id);
        let way: Vec<&String> = way.into_iter().filter_map(|t| name(t).or_else(|| service(t))).collect();
        Thing {
            meant: Meant::Service(own.id.clone()),
            name: own.name.clone(),
            about: way.first().map_or("service".to_owned(), |on| format!("service on {on}")),
            kind: own.kind.clone(),
            device: None,
            on: way.into_iter().map(|on| key(on)).collect(),
        }
    }

    /// Finds what each row runs on, and which machines are missing.
    fn find_places(&mut self) {
        let mut index = Index::new(self.carriers());
        let by_address: HashMap<String, Id> = self
            .document
            .devices
            .iter()
            .filter_map(|d| Some((crate::merge::host_of(d.management_ip.as_deref()?)?, d.id.clone())))
            .collect();
        let known = |t: &str| index.has(t);
        let mut all: Vec<Vec<Spot>> = Vec::with_capacity(self.rows.len());
        let mut open = Vec::new();
        for row in &self.rows {
            let cell = row.spots.first().map_or("", |s| s.name.as_str());
            if is_open(cell) {
                open.push(row.n);
            }
            let mut home = spots(cell, &known);
            let moves = row.spots.get(1).map_or(Vec::new(), |s| spots(&s.name, &known));
            if home.is_empty() && !moves.is_empty() {
                self.plan.left_out.add(format!(
                    "Row {}: that it can move to {} is left out, as nothing says where it runs.",
                    row.n,
                    tidy(&row.spots[1].name, 60)
                ));
            } else {
                home.extend(moves);
            }
            if home.len() > MOST_SPOTS {
                home.truncate(MOST_SPOTS);
                self.plan
                    .left_out
                    .add(format!("Row {}: only the first {MOST_SPOTS} places are read.", row.n));
            }
            all.push(home);
        }
        if !open.is_empty() {
            self.plan.notes.add(format!("Where they run is not known yet in {}.", in_rows(&open)));
        }
        for thing in &mut index.things {
            if let Meant::Row(n) = thing.meant
                && let Some(spot) = self.row(n).and_then(|i| all[i].first())
            {
                thing.on = [&spot.name].into_iter().chain(&spot.way).map(|w| key(w)).collect();
            }
        }
        // The name that is there most often is the one that others are held against.
        let mut names: Vec<(String, String, Vec<usize>)> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for (row, spots) in self.rows.iter().zip(&all) {
            for name in spots.iter().flat_map(|s| s.way.iter().chain([&s.name])) {
                let i = *at.entry(key(name)).or_insert_with(|| {
                    names.push((key(name), short(name).unwrap_or_default(), Vec::new()));
                    names.len() - 1
                });
                if names[i].2.last() != Some(&row.n) {
                    names[i].2.push(row.n);
                }
            }
        }
        names.sort_by_key(|(_, _, rows)| std::cmp::Reverse(rows.len()));
        let mut found: HashMap<String, Meant> = HashMap::new();
        for (own, name, rows) in names {
            if own.is_empty() {
                continue;
            }
            if is_online(&name) && !index.has(&name) {
                found.insert(own, Meant::Internet);
                continue;
            }
            let address = by_address.get(&own).filter(|_| !index.has(&name));
            let meant = match (index.named(&name), address) {
                (_, Some(id)) => Some(Meant::Device(id.clone())),
                ([one], _) => Some(index.things[*one].meant.clone()),
                ([], None) => {
                    let mut near = self.near(&name, &index);
                    // What runs on it is not the thing itself.
                    near.retain(|i| !index.things[*i].on.contains(&own));
                    // Docker is no machine, and nobody has said which one it is on.
                    let is_program = own_kind(&name).is_some_and(|k| carries_others(k.slug))
                        && machine_word(&name).is_none()
                        && named_kind(&name).is_none();
                    if near.is_empty() && !is_program {
                        Some(Meant::NewMachine)
                    } else if is_program && near.is_empty() && self.is_within(&all, &own) {
                        None
                    } else {
                        self.ask(Asked::Place, &name, &rows, &index, near)
                    }
                }
                (several, _) => {
                    // A machine that is drawn and runs things as well is one.
                    let drawn = several.iter().find(|i| self.is_drawn(&index.things[**i], several, &index));
                    match drawn {
                        Some(one) => Some(index.things[*one].meant.clone()),
                        None if self.is_within(&all, &own) => None,
                        None => {
                            let several = several.to_vec();
                            self.ask(Asked::Place, &name, &rows, &index, several)
                        }
                    }
                }
            };
            let meant = match meant {
                Some(Meant::NewMachine | Meant::NewService) => {
                    self.add_machine(&own, &name);
                    let thing = Thing {
                        meant: Meant::Machine(own.clone()),
                        about: "comes with the table".into(),
                        kind: None,
                        device: None,
                        on: Vec::new(),
                        name,
                    };
                    let meant = thing.meant.clone();
                    index.add(thing);
                    meant
                }
                Some(meant) => meant,
                None => continue,
            };
            found.insert(own, meant);
        }
        for (i, spots) in all.into_iter().enumerate() {
            self.rows[i].places = spots.iter().map(|s| key(&s.name)).collect();
            let known = |spot: &Spot| place_of(&spot.name, &spot.way, &index, &found);
            // Where it moves to is not where it runs, so that waits for the first.
            let is_open = spots.first().is_some_and(|s| known(s).is_none());
            let mut on: Vec<Meant> = spots.iter().filter(|_| !is_open).filter_map(known).collect();
            if is_open && spots.iter().skip(1).any(|s| known(s).is_some()) {
                let rest: Vec<&str> = spots.iter().skip(1).map(|s| s.name.as_str()).collect();
                self.plan.left_out.add(format!(
                    "Row {}: {} is left out until you say what \"{}\" is.",
                    self.rows[i].n,
                    tidy(&rest.join(", "), 60),
                    tidy(&spots[0].name, 60)
                ));
            }
            on.retain(|m| !matches!(m, Meant::LeaveOut) && *m != Meant::Row(self.rows[i].n));
            let targets: Vec<Target> = on.iter().filter_map(|m| self.target(m)).collect();
            for target in targets {
                if !self.rows[i].own.runs_on.iter().any(|t| same(t, &target)) {
                    self.rows[i].own.runs_on.push(target);
                }
            }
            // The name stays with it, so that it can be asked about later as well.
            if self.rows[i].own.runs_on.is_empty() {
                let is_unknown = |s: &&Spot| place_of(&s.name, &s.way, &index, &found).is_none();
                let open = spots.iter().find(is_unknown);
                self.rows[i].own.runs_on_named = open.map(|s| tidy(&s.name, limits::MAX_NAME));
            }
        }
        self.break_circles();
    }

    /// Whether a name only stands with what it is on, which then says enough.
    fn is_within(&self, all: &[Vec<Spot>], own: &str) -> bool {
        all.iter().flatten().filter(|s| key(&s.name) == own).all(|s| !s.way.is_empty())
    }

    /// Whether a service is the very thing that one of these devices shows.
    fn is_drawn(&self, thing: &Thing, among: &[usize], index: &Index) -> bool {
        let Meant::Service(id) = &thing.meant else { return false };
        let drawn = self.document.services.get(id.as_str()).and_then(|s| s.device_id.as_ref());
        drawn.is_some_and(|d| {
            among.len() == 2 && among.iter().any(|i| index.things[*i].meant == Meant::Device(d.clone()))
        })
    }

    fn add_machine(&mut self, own: &str, name: &str) {
        let (name, _, _) = bare(name);
        let mut device = new_device(machine_type(&name), name);
        (device.x, device.y) = grid(self.machines.len());
        self.machines.insert(own.to_owned(), device.id.clone());
        let change =
            Change { section: "Machines".into(), ..Change::device(format!("machine|{own}"), device) };
        self.plan.changes.push(change);
    }

    /// Something that runs on itself in the end runs nowhere.
    fn break_circles(&mut self) {
        let by_id: HashMap<Id, usize> =
            self.rows.iter().enumerate().map(|(i, r)| (r.own.id.clone(), i)).collect();
        for i in 0..self.rows.len() {
            let mut at = i;
            for _ in 0..=self.rows.len().min(100) {
                let on = self.rows[at]
                    .own
                    .runs_on
                    .first()
                    .and_then(Target::service_id)
                    .and_then(|id| by_id.get(id));
                match on {
                    Some(next) if *next == i => {
                        self.rows[i].own.runs_on.clear();
                        let (n, name) = (self.rows[i].n, &self.rows[i].own.name);
                        self.plan.left_out.add(format!(
                            "Row {n}: {name} would run on itself in the end, so it is left without a place."
                        ));
                        break;
                    }
                    Some(next) => at = *next,
                    None => break,
                }
            }
        }
    }

    /// Where the row of this number is. They stay in the order of the sheet.
    fn row(&self, n: usize) -> Option<usize> {
        self.rows.binary_search_by_key(&n, |r| r.n).ok()
    }

    fn target(&self, meant: &Meant) -> Option<Target> {
        match meant {
            Meant::Device(id) => {
                self.document.devices.contains(id.as_str()).then(|| Target::device(id.clone()))
            }
            Meant::Service(id) => {
                self.document.services.contains(id.as_str()).then(|| Target::service(id.clone()))
            }
            Meant::Internet => Some(Target::internet()),
            Meant::Row(n) => self.row(*n).map(|i| Target::service(self.rows[i].id().clone())),
            // Once they are in, answers given before still hold.
            Meant::Machine(own) => {
                let there = || self.document.devices.iter().find(|d| key(&d.name) == *own);
                self.machines.get(own).or_else(|| Some(&there()?.id)).cloned().map(Target::device)
            }
            _ => None,
        }
    }

    /// What a name is near to, unless it is asked about already.
    fn near(&mut self, name: &str, index: &Index) -> Vec<usize> {
        let own = format!("name|{}", key(name));
        if self.looked >= MOST_LOOKED_FOR || self.questions.iter().any(|q| q.key == own) {
            return Vec::new();
        }
        self.looked += 1;
        near(name, index)
    }

    /// Asks what a name means, if that was not asked yet, and gives the answer if there is one.
    fn ask(
        &mut self,
        asked: Asked,
        name: &str,
        rows: &[usize],
        index: &Index,
        near: Vec<usize>,
    ) -> Option<Meant> {
        let own = format!("name|{}", key(name));
        if let Some(question) = self.questions.iter_mut().find(|q| q.key == own) {
            let new = rows.iter().filter(|n| !question.rows.contains(n)).copied().collect::<Vec<_>>();
            question.rows.extend(new);
            question.rows.sort_unstable();
            return question.answer.clone();
        }
        let answer = self.table.services.answers.get(&own).cloned();
        // Nobody answers more than this, and the rest is named all the same.
        if self.questions.len() >= limits::MAX_QUESTIONS {
            self.plan.left_out.add(format!("\"{}\" ({}) is left out.", tidy(name, 60), in_rows(rows)));
            return answer;
        }
        let first: HashSet<usize> = near.iter().copied().collect();
        let rest = (0..index.things.len()).filter(|i| !first.contains(i));
        let offer = |i: usize| {
            let Thing { meant, name, about, .. } = &index.things[i];
            Offer { meant: meant.clone(), name: name.clone(), about: about.clone() }
        };
        self.questions.push(Question {
            key: own,
            asked,
            name: tidy(name, 100),
            rows: rows.to_vec(),
            near: near.len(),
            offers: near.iter().copied().chain(rest).take(limits::MAX_OFFERS).map(offer).collect(),
            answer: answer.clone(),
        });
        answer
    }

    /// Finds the rows that are in the design already: those of the same name on the same machine,
    /// and then the only one of its name.
    fn find_same(&mut self) {
        let mut named: HashMap<String, Vec<&Service>> = HashMap::new();
        for own in self.document.services.iter() {
            named.entry(key(&own.name)).or_default().push(own);
        }
        let running = &self.running;
        let machine = |id: &Id| running.machine(id).map(|d| d.id.clone());
        let mut taken: HashSet<Id> = HashSet::new();
        for is_strict in [true, false] {
            for row in self.rows.iter_mut().filter(|r| r.same.is_none()) {
                let on = row.own.runs_on.first();
                let home = on.and_then(|on| on.device_id().cloned().or_else(|| machine(on.service_id()?)));
                let is_here = |own: &&&Service| {
                    let there = own.runs_on.first();
                    on.zip(there).is_some_and(|(a, b)| same(a, b))
                        || home.is_some() && machine(&own.id) == home
                };
                let all = named.get(&row.key()).map_or(&[][..], Vec::as_slice);
                let free: Vec<&&Service> = all.iter().filter(|s| !taken.contains(&s.id)).collect();
                let found = match is_strict {
                    true => free.iter().find(|s| is_here(s)),
                    false => free.first().filter(|_| free.len() == 1 && all.len() == 1 || on.is_none()),
                };
                if let Some(own) = found {
                    taken.insert(own.id.clone());
                    row.same = Some(own.id.clone());
                }
            }
        }
        // Rows that others run on are now what the design calls them.
        let ids: HashMap<Id, Id> =
            self.rows.iter().filter_map(|r| Some((r.own.id.clone(), r.same.clone()?))).collect();
        for target in self.rows.iter_mut().flat_map(|r| &mut r.own.runs_on) {
            if let Some(id) = target.service_id().and_then(|id| ids.get(id)) {
                *target = Target::service(id.clone());
            }
        }
    }

    /// Two rows about one service are one, unless they name two places.
    fn join_doubles(&mut self) {
        let mut first: HashMap<String, Vec<usize>> = HashMap::new();
        let mut gone: HashMap<Id, Id> = HashMap::new();
        let mut out: Vec<Row> = Vec::with_capacity(self.rows.len());
        for row in std::mem::take(&mut self.rows) {
            let own = first.entry(row.key()).or_default();
            let place = row.own.runs_on.first();
            let is_one = |i: &&usize| {
                let there = out[**i].own.runs_on.first();
                place.zip(there).is_none_or(|(a, b)| same(a, b))
            };
            let Some(at) = own.iter().find(is_one).copied() else {
                own.push(out.len());
                out.push(row);
                continue;
            };
            let to = &mut out[at];
            self.plan.notes.add(format!(
                "Rows {} and {} are both about {}, so they are taken together.",
                to.n, row.n, to.own.name
            ));
            // The one that says where it runs is the one that the design was found to have.
            if to.same.is_none() && row.same.is_some() {
                let was = to.id().clone();
                to.same.clone_from(&row.same);
                gone.insert(was, to.id().clone());
            } else {
                gone.insert(row.id().clone(), to.id().clone());
            }
            add_lines(&mut to.needs, &row.needs);
            add_lines(&mut to.better, &row.better);
            to.is_bare &= row.is_bare;
            if key(&to.owner) != key(&row.owner) {
                add_lines(&mut to.owner, &row.owner);
            }
            if to.own.runs_on.is_empty() {
                to.own.runs_on = row.own.runs_on;
                to.own.runs_on_named = to.own.runs_on_named.take().or(row.own.runs_on_named);
            }
            if let Some(more) = row.own.notes.filter(|more| to.own.notes.as_ref() != Some(more)) {
                add_lines(to.own.notes.get_or_insert_default(), &more);
                to.own.notes = long(to.own.notes.as_deref().unwrap_or_default());
            }
            for port in row.own.ports {
                if !to.own.ports.contains(&port) {
                    to.own.ports.push(port);
                }
            }
            // Of these a service has one, and the first row has it.
            let status = |s: &Option<Lifecycle>| s.as_ref().map(|s| s.as_str().to_owned());
            let order = |t: &String| Some(t.clone()).filter(|t| !t.is_empty());
            for (what, now, then) in [
                ("address", to.own.address.clone(), row.own.address.clone()),
                ("status", status(&to.own.status), status(&row.own.status)),
                ("priority", to.own.priority.clone(), row.own.priority.clone()),
                ("order to start in", order(&to.order), order(&row.order)),
            ] {
                if let Some((now, then)) = now.zip(then).filter(|(a, b)| !same_text(a, b)) {
                    self.plan.left_out.add(format!(
                        "Row {}: the {what} \"{}\" of {} is left out, as row {} says \"{}\".",
                        row.n,
                        tidy(&then, 60),
                        to.own.name,
                        to.n,
                        tidy(&now, 60)
                    ));
                }
            }
            to.own.address = to.own.address.take().or(row.own.address);
            to.own.status = to.own.status.take().or(row.own.status);
            to.own.priority = to.own.priority.take().or(row.own.priority);
            if to.order.is_empty() {
                to.order = row.order;
            }
        }
        for target in out.iter_mut().flat_map(|r| &mut r.own.runs_on) {
            if let Some(id) = target.service_id().and_then(|id| gone.get(id)) {
                *target = Target::service(id.clone());
            }
        }
        self.rows = out;
    }

    /// Many tables write the address of the machine beside each service on it, as ours does. The
    /// machine has it already.
    fn pass_by_addresses(&mut self) {
        let rows: HashMap<&Id, &Service> = self.rows.iter().map(|r| (r.id(), &r.own)).collect();
        let below = |own: &Service| -> Option<String> {
            let mut on = own.runs_on.first()?;
            for _ in 0..MOST_SPOTS {
                if let Some(device) = on.device_id() {
                    let device = self.document.devices.get(device.as_str())?;
                    return crate::merge::host_of(device.management_ip.as_deref()?);
                }
                let id = on.service_id()?;
                let there = self.document.services.get(id.as_str());
                let next = rows.get(id).copied().or(there)?;
                let address = next.address.as_ref().or(there.and_then(|s| s.address.as_ref()));
                if address.is_some() {
                    return address.cloned();
                }
                on = next.runs_on.first()?;
            }
            None
        };
        let is_repeated = |r: &Row| r.own.address.is_some() && r.own.address == below(&r.own);
        let repeated: Vec<bool> = self.rows.iter().map(is_repeated).collect();
        for (row, _) in self.rows.iter_mut().zip(repeated).filter(|(_, is)| *is) {
            row.own.address = None;
        }
    }

    /// Everything that could be needed: what the design has, and what comes with the table.
    fn things(&self) -> Vec<Thing> {
        let same: HashSet<&Id> = self.rows.iter().filter_map(|r| r.same.as_ref()).collect();
        let mut names: HashMap<&Id, &str> = HashMap::new();
        names.extend(self.document.devices.iter().map(|d| (&d.id, d.name.as_str())));
        names.extend(self.document.services.iter().map(|s| (&s.id, s.name.as_str())));
        names.extend(self.rows.iter().map(|r| (r.id(), r.own.name.as_str())));
        for edit in self.plan.changes.iter().flat_map(|c| &c.edits) {
            if let Edit::AddDevice(device) = edit {
                names.insert(&device.id, &device.name);
            }
        }
        let mut out: Vec<Thing> = Vec::with_capacity(self.rows.len());
        for row in &self.rows {
            let on = row.own.runs_on.first().and_then(|t| names.get(t.id.as_ref()?));
            out.push(Thing { on: on.map(|on| key(on)).into_iter().collect(), ..row_thing(row) });
        }
        let others = self.document.services.iter().filter(|s| !same.contains(&s.id));
        out.extend(others.map(|s| self.service_thing(s)));
        out.extend(self.document.devices.iter().map(device_thing));
        for change in &self.plan.changes {
            if let (Some(own), Some(Edit::AddDevice(device))) =
                (change.id.strip_prefix("machine|"), change.edits.first())
            {
                out.push(Thing { meant: Meant::Machine(own.to_owned()), ..device_thing(device) });
            }
        }
        out
    }

    /// Finds what each row needs. What is not clear is asked, and left out until then.
    fn find_needs(&mut self) -> Vec<Vec<Need>> {
        let index = Index::new(self.things());
        let on: Vec<Option<Target>> = self.rows.iter().map(|r| r.own.runs_on.first().cloned()).collect();
        let known = |t: &str| index.has(t) || is_internet(t);
        let left_out = &mut self.plan.left_out;
        let all: Vec<Vec<Wanted>> = self
            .rows
            .iter()
            .map(|r| {
                let mut all = wanted(&r.needs, &known);
                all.extend(wanted(&r.better, &known).into_iter().map(|w| Wanted { optional: true, ..w }));
                let most = limits::MAX_COMPOSE_LIST;
                if all.len() > most {
                    left_out.add(format!("Row {}: only the first {most} needs are read.", r.n));
                    all.truncate(most);
                }
                all
            })
            .collect();
        let stroked: Vec<(usize, &Wanted)> = self
            .rows
            .iter()
            .zip(&all)
            .flat_map(|(r, all)| all.iter().filter(|w| w.stroke).map(|w| (r.n, w)))
            .collect();
        let together = "together".to_owned();
        let stroke = self.table.services.answers.get(&together).cloned();
        if let Some((_, first)) = stroked.first() {
            let mut rows: Vec<usize> = stroked.iter().map(|(n, _)| *n).collect();
            rows.dedup();
            self.questions.push(Question {
                key: together,
                asked: Asked::Together,
                name: tidy(&first.names.join("/"), 100),
                rows,
                offers: Vec::new(),
                near: 0,
                answer: stroke.clone(),
            });
        }
        let mut open = Vec::new();
        let mut out = Vec::with_capacity(all.len());
        for (i, all) in all.into_iter().enumerate() {
            let mut needs: Vec<Need> = Vec::new();
            let named = all
                .iter()
                .flat_map(|w| w.names.iter().chain([&w.names.join("/")]).map(|n| key(n)).collect::<Vec<_>>());
            let counted = |w: &Wanted| tidy(&need_words(&w.names, w.least), limits::MAX_NAME);
            let of = all.iter().filter(|w| w.least > 1).map(|w| key(&counted(w)));
            self.rows[i].named = named.chain(of).collect();
            let mut unknown: Vec<(String, bool, Option<String>)> = Vec::new();
            for own in all {
                let each: Vec<Vec<String>> = match (own.stroke, &stroke) {
                    (true, Some(Meant::Both)) => own.names.iter().map(|n| vec![n.clone()]).collect(),
                    (true, None) => {
                        // What the parts are is asked all the same, so that it is all asked at once.
                        for name in &own.names {
                            self.needed(i, name, &index, &on, &mut open);
                        }
                        unknown.push((own.names.join("/"), own.optional, own.about));
                        continue;
                    }
                    _ => vec![own.names.clone()],
                };
                for names in each {
                    let mut need = Need::new([]);
                    let mut left: Vec<&str> = Vec::new();
                    for name in &names {
                        match self.needed(i, name, &index, &on, &mut open) {
                            Found::Is(target) if !need.any_of.iter().any(|t| same(t, &target)) => {
                                need.any_of.push(target);
                            }
                            Found::Open => left.push(name),
                            _ => {}
                        }
                    }
                    // Two of three say nothing while one of them is not known.
                    if own.least > 1 && !left.is_empty() {
                        unknown.push((counted(&own), own.optional, own.about.clone()));
                        continue;
                    }
                    if need.any_of.is_empty() {
                        // It is kept by its name, so that it can be asked about later as well.
                        if !left.is_empty() {
                            unknown.push((left.join(" or "), own.optional, own.about.clone()));
                        }
                        continue;
                    }
                    if let Some(name) = left.first() {
                        self.plan.left_out.add(format!(
                            "Row {}: {name} would do as well, and is left out until you say what it is.",
                            self.rows[i].n
                        ));
                    }
                    if needs.iter().any(|n| same_all(&n.any_of, &need.any_of)) {
                        continue;
                    }
                    need.at_least = Some(own.least.min(need.any_of.len() as u32)).filter(|n| *n > 1);
                    need.optional = own.optional.then_some(true);
                    need.notes = own.about.as_deref().and_then(short);
                    needs.push(need);
                }
            }
            for (name, optional, about) in unknown {
                let named = Some(tidy(&name, limits::MAX_NAME));
                if !needs.iter().any(|n| n.is_called(&name)) {
                    let (optional, notes) = (optional.then_some(true), about.as_deref().and_then(short));
                    needs.push(Need { named, optional, notes, ..Need::new([]) });
                }
            }
            out.push(needs);
        }
        open.dedup();
        if !open.is_empty() {
            self.plan.notes.add(format!("What they need is not known yet in {}.", in_rows(&open)));
        }
        out
    }

    /// The one thing that a name stands for, in a row.
    fn needed(
        &mut self,
        i: usize,
        name: &str,
        index: &Index,
        on: &[Option<Target>],
        open: &mut Vec<usize>,
    ) -> Found {
        let n = self.rows[i].n;
        if is_open(name) {
            open.push(n);
            return Found::Nothing;
        }
        let is_self = |thing: &Thing| thing.meant == Meant::Row(n);
        let mut all: Vec<usize> = index.named(name).to_vec();
        if all.is_empty() {
            all = index.named_on(name);
        }
        if all.iter().any(|i| is_self(&index.things[*i])) {
            all.retain(|i| !is_self(&index.things[*i]));
            if all.is_empty() {
                self.plan.notes.add(format!(
                    "Row {n}: {} does not need itself, so that is passed over.",
                    self.rows[i].own.name
                ));
                return Found::Nothing;
            }
        }
        if all.is_empty() && is_internet(name) {
            return Found::Is(Target::internet());
        }
        // A service comes before a machine of its name, as in the typed list.
        let is_service = |i: &usize| matches!(index.things[*i].meant, Meant::Row(_) | Meant::Service(_));
        if all.iter().any(is_service) {
            all.retain(is_service);
        }
        if all.len() > 1 {
            let here = |i: &usize| match &index.things[*i].meant {
                Meant::Row(n) => self.row(*n).and_then(|at| on[at].clone()),
                Meant::Service(id) => {
                    self.document.services.get(id.as_str()).and_then(|s| s.runs_on.first().cloned())
                }
                _ => None,
            };
            let own = on[i].as_ref();
            let near: Vec<usize> = all
                .iter()
                .copied()
                .filter(|t| own.zip(here(t).as_ref()).is_some_and(|(a, b)| same(a, b)))
                .collect();
            if near.len() == 1 {
                all = near;
            }
        }
        let meant = match all.as_slice() {
            [one] => Some(index.things[*one].meant.clone()),
            [] => {
                let mut near = self.near(name, index);
                near.retain(|i| !is_self(&index.things[*i]));
                self.ask(Asked::Need, name, &[n], index, near)
            }
            _ => self.ask(Asked::Need, name, &[n], index, all),
        };
        let Some(meant) = meant else { return Found::Open };
        let target = match meant {
            Meant::NewService => Some(Target::service(self.other(name))),
            Meant::NewMachine => {
                let own = key(name);
                if !self.machines.contains_key(&own) {
                    self.add_machine(&own, name);
                }
                self.machines.get(&own).cloned().map(Target::device)
            }
            meant => self.target(&meant).filter(|t| t.service_id() != Some(self.rows[i].id())),
        };
        target.map_or(Found::Nothing, Found::Is)
    }

    /// Takes the order to start in from "Priority", or from a column that says just that.
    fn orders(&mut self) {
        let told = order::scale(self.rows.iter().map(|r| r.order.as_str()).filter(|t| !t.is_empty()));
        if told.ends().is_some() {
            // Of an order the first is the first.
            return self.take_steps(&told, false, Field::StartOrder, |row| Some(&row.order));
        }
        let unread: Vec<usize> = self.rows.iter().filter(|r| !r.order.is_empty()).map(|r| r.n).collect();
        if !unread.is_empty() {
            self.plan.left_out.add(format!(
                "What stands in \"{}\" in {} says no order to start in, so it is left out.",
                Field::StartOrder.label(),
                in_rows(&unread)
            ));
            // Left out is left out: the step of a row comes from its priority then, and goes with it.
            self.rows.iter_mut().for_each(|r| r.order.clear());
        }
        let all = self.rows.iter().filter_map(|r| Some((r.n, r.own.priority.clone()?)));
        let all: Vec<(usize, String)> = all.collect();
        let scale = order::scale(all.iter().map(|(_, text)| text.as_str()));
        let Some((first, last)) = scale.ends() else {
            if !all.is_empty() {
                let is_set = self.document.services.iter().any(|s| s.start_order.is_some());
                self.plan.notes.add(if is_set {
                    "What stands in \"Priority\" comes in as it is written. It says no order to start in, so the order your design has stays as it is."
                } else {
                    "What stands in \"Priority\" comes in as it is written. It says no order to start in."
                });
            }
            return;
        };
        let own = "scale".to_owned();
        let is_clear = matches!(scale, Scale::Clear(_));
        let said = self.table.services.answers.get(&own).cloned();
        // Words say it themselves, and so does what a table before made of its numbers. That can still
        // be changed.
        let answer = said.or_else(|| is_clear.then_some(Meant::LowFirst)).or_else(|| self.as_before(&scale));
        let offer = |meant, first: &str, last: &str| Offer {
            meant,
            name: format!("{first} comes first"),
            about: format!("{last} can wait"),
        };
        let mut offers = vec![offer(Meant::LowFirst, first, last)];
        if first != last {
            offers.push(offer(Meant::HighFirst, last, first));
        }
        let mut words: Vec<&str> = Vec::new();
        for (_, text) in &all {
            if !words.contains(&text.as_str()) {
                words.push(text);
            }
        }
        words.truncate(6);
        self.questions.push(Question {
            key: own,
            asked: Asked::Scale,
            name: tidy(&words.join(", "), 100),
            rows: all.iter().map(|(n, _)| *n).collect(),
            near: offers.len(),
            offers,
            answer: answer.clone(),
        });
        let is_turned = match answer {
            Some(Meant::LowFirst) => false,
            Some(Meant::HighFirst) => true,
            _ => return,
        };
        self.take_steps(&scale, is_turned, Field::Priority, |row| row.own.priority.as_ref());
    }

    /// Which end of the numbers came first when they came in before: the one that the services of the
    /// design go by, if they go by one alone. A step in the middle is the same either way and says nothing.
    fn as_before(&self, scale: &Scale) -> Option<Meant> {
        let there = self.document.services.iter();
        let said: Vec<_> =
            there.filter_map(|s| Some((s.priority.as_ref()?, s.start_order.as_ref()?))).collect();
        let fits = |is_turned| {
            said.iter().any(|(text, step)| {
                let own = scale.order(text, is_turned);
                own.as_ref() == Some(*step) && own != scale.order(text, !is_turned)
            })
        };
        // A table with other numbers can have its first step where the design has its last.
        let known = order::is_turned(said.iter().map(|(text, step)| (text.as_str(), *step)));
        match (fits(false), fits(true)) {
            (true, false) if known != Some(true) => Some(Meant::LowFirst),
            (false, true) if known != Some(false) => Some(Meant::HighFirst),
            _ => None,
        }
    }

    /// Gives each row its step. A word that does not say it as the others do is asked about.
    fn take_steps(
        &mut self,
        scale: &Scale,
        is_turned: bool,
        field: Field,
        text_of: impl Fn(&Row) -> Option<&String>,
    ) {
        let mut odd: Vec<(String, Vec<usize>)> = Vec::new();
        for row in &mut self.rows {
            let Some(text) = text_of(row).filter(|t| !t.is_empty()).cloned() else { continue };
            row.own.start_order = scale.order(&text, is_turned);
            if row.own.start_order.is_some() {
                continue;
            }
            match odd.iter_mut().find(|(own, _)| order::plain(own) == order::plain(&text)) {
                Some((_, rows)) => rows.push(row.n),
                None => odd.push((text, vec![row.n])),
            }
        }
        for (text, rows) in odd {
            let own = format!("step|{}", order::plain(&text));
            let answer = self.table.services.answers.get(&own).cloned();
            let order = match answer {
                Some(Meant::First) => Some(StartOrder::First),
                Some(Meant::Soon) => Some(StartOrder::Soon),
                Some(Meant::Later) => Some(StartOrder::Later),
                _ => None,
            };
            if answer.is_none() {
                self.plan.left_out.add(format!(
                    "\"{}\" in {} ({}) does not say when it is started, as the others there do. Until you say it, no order comes from it.",
                    tidy(&text, 60),
                    field.label(),
                    in_rows(&rows)
                ));
            }
            for row in self.rows.iter_mut().filter(|r| rows.contains(&r.n)) {
                row.is_odd |= order.is_none();
                row.own.start_order.clone_from(&order);
            }
            if self.questions.len() >= limits::MAX_QUESTIONS {
                continue;
            }
            let offer = |(meant, name): (Meant, &str)| Offer {
                meant,
                name: name.to_owned(),
                about: "after a power cut".to_owned(),
            };
            let offers = [(Meant::First, "Comes first"), (Meant::Soon, "Soon"), (Meant::Later, "Can wait")];
            self.questions.push(Question {
                key: own,
                asked: Asked::Step,
                name: tidy(&text, 100),
                rows,
                near: offers.len(),
                offers: offers.map(offer).into(),
                answer,
            });
        }
    }

    /// A service that the table only names as something that is needed.
    fn other(&mut self, name: &str) -> Id {
        let own = key(name);
        if let Some(id) = self.others.get(&own) {
            return id.clone();
        }
        let mut made = Service::new(short(name).unwrap_or_default());
        made.kind = own_kind(name).map(|k| k.slug.to_owned());
        made.suggested = made.kind.iter().map(|_| "kind".to_owned()).collect();
        let id = made.id.clone();
        self.others.insert(own.clone(), id.clone());
        let (label, to) = (made.name.clone(), "needed by others in the table".to_owned());
        self.plan.changes.push(Change::new(
            format!("other|{own}"),
            Group::New,
            "Services",
            label,
            to,
            Edit::AddService(Box::new(made)),
        ));
        id
    }

    /// Finds who looks after each, and adds those that nobody knows yet.
    fn keepers(&mut self) {
        let mut known: HashMap<String, Id> = HashMap::new();
        for own in self.document.people.iter() {
            known.entry(key(&own.name)).or_insert_with(|| own.id.clone());
            if let Some(contact) = own.contact.as_deref().filter(|c| c.contains('@')) {
                known.entry(key(contact)).or_insert_with(|| own.id.clone());
            }
        }
        for row in &mut self.rows {
            for piece in row.owner.split([',', ';', '\n', '/', '&', '+']).take(20) {
                let (name, contact) = person(piece);
                if words::is_nothing(&name) || is_open(&name) {
                    continue;
                }
                let ids = [Some(&name), contact.as_ref()].into_iter().flatten().map(|t| key(t));
                let id = ids.clone().find_map(|k| known.get(&k).cloned()).unwrap_or_else(|| {
                    let is_team = |w: &str| {
                        const TEAMS: [&str; 11] = [
                            "team",
                            "it",
                            "ict",
                            "edv",
                            "office",
                            "helpdesk",
                            "support",
                            "department",
                            "abteilung",
                            "group",
                            "operations",
                        ];
                        TEAMS.contains(&w.to_lowercase().as_str())
                    };
                    let kind = if name.split(|c: char| !c.is_alphanumeric()).any(is_team) {
                        PersonKind::Team
                    } else {
                        PersonKind::Person
                    };
                    let made = Person { contact: contact.clone(), ..Person::new(name.clone(), kind) };
                    let id = made.id.clone();
                    self.people.push(made);
                    id
                });
                for own in ids {
                    known.entry(own).or_insert_with(|| id.clone());
                }
                if !row.own.keepers.contains(&id) {
                    row.own.keepers.push(id);
                }
            }
        }
        let there: Vec<&str> = self.document.people.iter().map(|p| p.name.as_str()).collect();
        for made in std::mem::take(&mut self.people) {
            let near = there
                .iter()
                .find(|n| n.chars().count() > 4 && nexmap_services::apart(&key(n), &key(&made.name)) < 2);
            let to = [
                Some(if made.kind == PersonKind::Team { "team" } else { "person" }.to_owned()),
                made.contact.clone(),
            ];
            let to = to.into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let about = near.map(|n| format!("{n} is there. The same?"));
            let id = format!("person|{}", key(&made.name));
            let change =
                Change::new(id, Group::New, "People", made.name.clone(), to, Edit::AddPerson(Box::new(made)));
            self.plan.changes.push(Change { about, ..change });
        }
    }

    /// Makes a line of each row that is new, and one of each thing that a row says of a service
    /// that is there.
    fn changes(&mut self, needs: Vec<Vec<Need>>) {
        let needed: HashSet<Id> =
            needs.iter().flatten().flat_map(|n| &n.any_of).filter_map(|t| t.service_id().cloned()).collect();
        let carrying: HashSet<Id> =
            self.rows.iter().flat_map(|r| &r.own.runs_on).filter_map(|t| t.service_id().cloned()).collect();
        let mut names: HashMap<Id, String> = HashMap::new();
        names.extend(self.document.devices.iter().map(|d| (d.id.clone(), d.name.clone())));
        names.extend(self.document.services.iter().map(|s| (s.id.clone(), s.name.clone())));
        names.extend(self.document.people.iter().map(|p| (p.id.clone(), p.name.clone())));
        names.extend(self.rows.iter().map(|r| (r.id().clone(), r.own.name.clone())));
        for edit in self.plan.changes.iter().flat_map(|c| &c.edits) {
            match edit {
                Edit::AddDevice(own) => names.insert(own.id.clone(), own.name.clone()),
                Edit::AddService(own) => names.insert(own.id.clone(), own.name.clone()),
                Edit::AddPerson(own) => names.insert(own.id.clone(), own.name.clone()),
                _ => None,
            };
        }
        let drawn = Index::new(self.document.devices.iter().map(device_thing).collect());
        let bare = self.rows.iter().filter(|r| r.is_bare).count();
        let is_full = bare * 3 < self.rows.len();
        for (mut row, needs) in std::mem::take(&mut self.rows).into_iter().zip(needs) {
            let there = row.same.as_ref().and_then(|id| self.document.services.get(id.as_str()));
            row.own.needs = needs;
            if let Some(there) = there {
                self.compare(&row, there, &names);
                continue;
            }
            // A virtual machine that is drawn is the same thing.
            if row.own.kind.as_deref() == Some("virtual-machine")
                && let [one] = drawn.named(&row.own.name)
                && let Meant::Device(id) = &drawn.things[*one].meant
                && row.own.runs_on.first().and_then(Target::device_id) != Some(id)
            {
                row.own.device_id = Some(id.clone());
            }
            let id = row.own.id.clone();
            let is_title = row.is_bare && is_full && !needed.contains(&id) && !carrying.contains(&id);
            let (label, to) = (row.own.name.clone(), in_words(&row.own, &names));
            let mut change = Change::new(
                format!("row|{}", row.n),
                Group::New,
                "Services",
                label,
                to,
                Edit::AddService(Box::new(row.own)),
            );
            if is_title {
                (change.group, change.on) = (Group::Conflict, false);
                change.about = Some("Only a name. A title?".into());
            }
            self.plan.changes.push(change);
        }
    }

    /// What a row says of a service that is there. What is blank there is filled, and what says
    /// otherwise waits for a tick.
    fn compare(&mut self, row: &Row, there: &Service, names: &HashMap<Id, String>) {
        let own = &row.own;
        let mut out: Vec<(&str, &str, Option<String>, String, ServiceValue)> = Vec::new();
        let on = |all: &[Target]| all.iter().map(|t| name_of(t, names)).collect::<Vec<_>>().join(", then ");
        let was = |text: String| Some(text).filter(|t| !t.is_empty());
        // A name that is still open is what the design says, unless the table has that name too and it has
        // an answer now.
        let open = there.open_place().filter(|name| !row.places.contains(&key(name)));
        let open = open.map(|name| format!("“{name}”, not known yet"));
        if let Some(name) = own.open_place().filter(|_| there.runs_on.is_empty())
            && there.open_place() != Some(name)
        {
            let words = format!("“{name}”, not known yet");
            out.push(("place", "runs on", open.clone(), words, ServiceValue::RunsOnNamed(name.to_owned())));
        }
        if !own.runs_on.is_empty() && !same_all(&own.runs_on, &there.runs_on) {
            // One place says nothing against others that it can move to.
            let is_part = own.runs_on.iter().all(|t| there.runs_on.iter().any(|o| same(o, t)))
                && own.runs_on.first().zip(there.runs_on.first()).is_some_and(|(a, b)| same(a, b));
            if !is_part {
                out.push((
                    "place",
                    "runs on",
                    was(on(&there.runs_on)).or(open),
                    on(&own.runs_on),
                    ServiceValue::RunsOn(own.runs_on.clone()),
                ));
            }
        }
        let has = |all: &[Need], need: &Need| {
            let is_all = |n: &Need| n.at_least.unwrap_or(1) as usize >= n.any_of.len();
            let is_one = |n: &Need| match need.open_name() {
                Some(name) => n.is_called(name),
                None => same_all(&n.any_of, &need.any_of),
            };
            // "a and b" is one need or two, and says the same.
            let is_in = |t: &Target| all.iter().any(|n| is_all(n) && n.any_of.iter().any(|o| same(o, t)));
            all.iter().any(is_one) || !need.any_of.is_empty() && is_all(need) && need.any_of.iter().all(is_in)
        };
        let mut other = there.needs.to_vec();
        let mut terms: Vec<(Need, Need)> = Vec::new();
        for need in &mut other {
            let Some(own) =
                own.needs.iter().find(|n| !n.any_of.is_empty() && same_all(&n.any_of, &need.any_of))
            else {
                continue;
            };
            let before = need.clone();
            let least = |n: &Need| n.at_least.unwrap_or(1).max(1);
            if own.any_of.len() > 1 && least(own) != least(need) {
                need.at_least = own.at_least;
            }
            // A name alone does not say that it cannot go on without.
            if own.is_optional() || self.table.column(Field::Better).is_some() {
                need.optional = own.is_optional().then_some(true);
            }
            if least(&before) != least(need) || before.is_optional() != need.is_optional() {
                terms.push((before, need.clone()));
            }
        }
        if !terms.is_empty() {
            let (before, now): (Vec<Need>, Vec<Need>) = terms.into_iter().unzip();
            out.push((
                "terms",
                "needs",
                was(needs_in_words(&before, names)),
                needs_in_words(&now, names),
                ServiceValue::Needs(other),
            ));
        }
        let new = own.needs.iter().filter(|n| !has(&there.needs, n)).cloned();
        let (open, new): (Vec<Need>, Vec<Need>) = new.partition(|n| n.open_name().is_some());
        // Names of the table that were open in the design, and have an answer now.
        let is_settled = |n: &&Need| {
            n.open_name().is_some_and(|name| row.named.contains(&key(name)) && !has(&own.needs, n))
        };
        let settled: Vec<&Need> = there.needs.iter().filter(is_settled).collect();
        let settled_ids: Vec<Id> = settled.iter().map(|n| n.id.clone()).collect();
        // What it needs beside the table may be just what an open name means, as somebody has said since.
        let more = there.needs.iter().filter(|n| !n.any_of.is_empty() && !has(&own.needs, n)).count();
        if !new.is_empty() || !settled.is_empty() {
            let words = match new.is_empty() {
                true => format!("no {} any more", needs_in_words_of(&settled, names)),
                false => needs_in_words(&new, names),
            };
            let settled = settled_ids.clone();
            out.push(("needs", "needs as well", None, words, ServiceValue::AddNeeds { needs: new, settled }));
        }
        if open.len() > more {
            let words = needs_in_words(&open, names);
            let value = ServiceValue::AddNeeds { needs: open, settled: Vec::new() };
            out.push(("open", "needs, not known yet", None, words, value));
        }
        let filled = |n: &&Need| {
            let is_settled = settled_ids.contains(&n.id);
            (!n.any_of.is_empty() || n.open_name().is_some()) && !is_settled && n.suggested != Some(true)
        };
        let is_asked =
            |q: &Question| q.answer.is_none() && q.asked != Asked::Scale && q.rows.contains(&row.n);
        let is_open = self.questions.iter().any(is_asked);
        let less = there.needs.iter().filter(filled).any(|n| !has(&own.needs, n));
        if less && !own.needs.is_empty() && !is_open {
            let before: Vec<Need> = there.needs.iter().filter(filled).cloned().collect();
            out.push((
                "only",
                "needs only",
                was(needs_in_words(&before, names)),
                needs_in_words(&own.needs, names),
                ServiceValue::Needs(own.needs.clone()),
            ));
        }
        let new: Vec<Id> = own.keepers.iter().filter(|k| !there.keepers.contains(k)).cloned().collect();
        if !new.is_empty() {
            let all = |ids: &[Id]| {
                ids.iter().filter_map(|id| names.get(id).cloned()).collect::<Vec<_>>().join(", ")
            };
            out.push((
                "keepers",
                "looked after by",
                was(all(&there.keepers)),
                all(&own.keepers),
                ServiceValue::Keepers(own.keepers.clone()),
            ));
        }
        let differs =
            |a: &Option<String>, b: &Option<String>| a.as_ref().filter(|a| b.as_ref() != Some(a)).cloned();
        if let Some(now) = differs(&own.address, &there.address) {
            out.push(("address", "address", there.address.clone(), now.clone(), ServiceValue::Address(now)));
        }
        if let Some(now) = differs(&own.public_name, &there.public_name) {
            out.push((
                "public",
                "name people type",
                there.public_name.clone(),
                now.clone(),
                ServiceValue::PublicName(now),
            ));
        }
        if let Some(now) =
            differs(&own.kind, &there.kind).filter(|_| own.suggested.is_empty() || there.kind.is_none())
        {
            let word = |slug: &str| nexmap_services::find(slug).map_or(slug, |k| k.name).to_owned();
            out.push(("kind", "kind", there.kind.as_deref().map(word), word(&now), ServiceValue::Kind(now)));
        }
        let order = own.start_order.clone().filter(|o| there.start_order.as_ref() != Some(o));
        let priority = differs(&own.priority, &there.priority);
        // The step comes from the priority, so one without the other would say two things.
        let both = order.clone().zip(priority.clone()).filter(|_| row.order.is_empty());
        if let Some((order, priority)) = &both {
            let before = there.priority.iter().cloned();
            let before = before.chain(there.start_order.as_ref().map(|o| order_words(o).to_owned()));
            out.push((
                "priority",
                "priority, and when it is started",
                was(before.collect::<Vec<_>>().join(", ")),
                format!("{priority}, {}", order_words(order)),
                ServiceValue::PriorityAndOrder(priority.clone(), order.clone()),
            ));
        }
        if let Some(now) = order.filter(|_| both.is_none()) {
            let before = there.start_order.as_ref().map(|o| order_words(o).to_owned());
            let words = order_words(&now).to_owned();
            out.push(("order", "start again", before, words, ServiceValue::StartOrder(now)));
        }
        let is_open = self.questions.iter().any(|q| q.asked == Asked::Scale && q.answer.is_none());
        let mut waits = false;
        if let Some(now) = priority.filter(|_| both.is_none()) {
            let before = there.priority.clone();
            if is_open && there.start_order.is_some() {
                // The word alone would say something else than the order it stands beside.
                waits = true;
                self.plan.left_out.add(format!(
                    "The priority of {} in row {} is \"{}\" now. Until you say which end comes first, it stays as it is.",
                    there.name,
                    row.n,
                    tidy(&now, 60)
                ));
            } else {
                out.push(("priority", "priority", before, now.clone(), ServiceValue::Priority(now)));
            }
        }
        // One that nobody has set counts as in use, but "active" says that somebody knows it: that is a change.
        let before = there.status.as_ref();
        if let Some(now) = own.status.clone().filter(|s| before != Some(s)) {
            let before = before.map_or("not set", Lifecycle::as_str).to_owned();
            out.push(("status", "status", Some(before), now.as_str().to_owned(), ServiceValue::Status(now)));
        }
        let is_same = |a: &ServicePort, b: &ServicePort| port_in_words(a) == port_in_words(b);
        // What a port is for stays where the table says nothing of it.
        let now: Vec<ServicePort> = own
            .ports
            .iter()
            .map(|own| match there.ports.iter().find(|p| is_same(p, own)) {
                Some(p) => ServicePort { name: own.name.clone().or_else(|| p.name.clone()), ..p.clone() },
                None => own.clone(),
            })
            .collect();
        let in_words = |all: &[ServicePort]| {
            let one = |p: &ServicePort| match &p.name {
                Some(name) => format!("{} {name}", port_in_words(p)),
                None => port_in_words(p),
            };
            all.iter().map(one).collect::<Vec<_>>().join(", ")
        };
        let is_new = |p: &ServicePort| !there.ports.iter().any(|t| is_same(t, p) && t.name == p.name);
        let mut extra: Vec<ServicePort> = there.ports.to_vec();
        extra.retain(|p| !now.iter().any(|n| is_same(n, p)));
        if now.iter().any(is_new) {
            out.push((
                "ports",
                "ports",
                was(in_words(&there.ports)),
                in_words(&now),
                ServiceValue::Ports(now),
            ));
        } else if !now.is_empty() && !extra.is_empty() {
            waits = true;
            self.plan.notes.add(format!(
                "{} has more ports in your design than in row {}: {}. They stay.",
                there.name,
                row.n,
                tidy(&in_words(&extra), 80)
            ));
        }
        if let Some(now) = differs(&own.notes, &there.notes) {
            out.push((
                "notes",
                "notes",
                there.notes.as_deref().map(|t| tidy(t, 60)),
                tidy(&now, 60),
                ServiceValue::Notes(now),
            ));
        }
        if out.is_empty() && !waits && !row.is_odd {
            self.plan.known += 1;
        }
        for (what, words, from, to, value) in out {
            let group = if from.is_some() { Group::Conflict } else { Group::New };
            let edit = Edit::SetService { id: there.id.clone(), value };
            let label = format!("{} {words}", there.name);
            let mut change = Change::new(
                format!("row|{}|{what}", row.n),
                group,
                "Services that are there",
                label,
                to,
                edit,
            );
            if what == "open" && more > 0 {
                (change.on, change.group) = (false, Group::Conflict);
                change.about = Some("It needs more than the table says. Perhaps it is that.".into());
            }
            self.plan.changes.push(Change { from, ..change });
        }
    }

    /// Hands the questions over, those without an answer first.
    fn tell(&mut self) {
        if self.plan.known > 0 {
            self.plan.notes.add(format!(
                "{} in your design already, just as the table says.",
                count(self.plan.known, "service is", "services are")
            ));
        }
        self.questions.sort_by_key(|q| q.answer.is_some());
        self.plan.questions = std::mem::take(&mut self.questions);
    }
}

/// What a cell means that says where something runs. Where the last step says nothing, the one
/// before it does.
fn place_of(name: &str, way: &[String], index: &Index, found: &HashMap<String, Meant>) -> Option<Meant> {
    let Some((next, rest)) = way.split_first() else { return found.get(&key(name)).cloned() };
    let here = index.on_way(name, way).map(|t| t.meant.clone());
    // One that somebody was asked about, or that is no name of a thing at all.
    let said = || found.get(&key(name)).filter(|_| index.named(name).is_empty()).cloned();
    here.or_else(said).or_else(|| place_of(next, rest, index, found))
}

fn device_thing(own: &Device) -> Thing {
    Thing {
        meant: Meant::Device(own.id.clone()),
        name: own.name.clone(),
        about: own.device_type.label().to_lowercase(),
        kind: None,
        device: Some(own.device_type.clone()),
        on: Vec::new(),
    }
}

fn row_thing(row: &Row) -> Thing {
    Thing {
        meant: Meant::Row(row.n),
        name: row.own.name.clone(),
        about: format!("row {}", row.n),
        kind: row.own.kind.clone(),
        device: None,
        on: Vec::new(),
    }
}

/// "Anna Berg <anna@example.net>" and "Anna Berg (ext. 214)" as the name and how to reach her.
fn person(text: &str) -> (String, Option<String>) {
    let text = tidy(text, limits::MAX_NAME);
    let apart = text
        .split_once(['<', '('])
        .map(|(name, rest)| (name.trim().to_owned(), rest.trim_matches(['>', ')', ' ']).to_owned()));
    match apart.filter(|(name, rest)| !name.is_empty() && !rest.is_empty()) {
        Some((name, contact)) => (name, Some(contact)),
        None => match text.split_once('@').filter(|_| !text.contains(' ')) {
            Some((name, _)) => (name.to_owned(), Some(text.clone())),
            None => (text, None),
        },
    }
}

/// More lines of a cell, as long as there is room.
fn add_lines(cell: &mut String, more: &str) {
    if !more.is_empty() && cell.len() < limits::MAX_TEXT {
        cell.push('\n');
        cell.push_str(more);
    }
}

fn same(a: &Target, b: &Target) -> bool {
    (&a.kind, &a.id) == (&b.kind, &b.id)
}

/// Whether both name the same things, in whatever order.
fn same_all(a: &[Target], b: &[Target]) -> bool {
    a.len() == b.len() && a.iter().all(|t| b.iter().any(|o| same(o, t)))
}

fn name_of(target: &Target, names: &HashMap<Id, String>) -> String {
    match &target.kind {
        TargetKind::Internet => "the internet".into(),
        _ => target.id.as_ref().and_then(|id| names.get(id).cloned()).unwrap_or_default(),
    }
}

fn needs_in_words(all: &[Need], names: &HashMap<Id, String>) -> String {
    needs_in_words_of(&all.iter().collect::<Vec<_>>(), names)
}

fn needs_in_words_of(all: &[&Need], names: &HashMap<Id, String>) -> String {
    let one = |n: &&Need| {
        let all: Vec<String> = n.any_of.iter().map(|t| name_of(t, names)).collect();
        let words = match n.open_name() {
            Some(name) => format!("“{name}”"),
            None => need_words(&all, n.at_least.unwrap_or(1)),
        };
        if n.is_optional() { format!("{words} (optional)") } else { words }
    };
    need_list(&all.iter().map(one).collect::<Vec<_>>())
}

fn port_in_words(own: &ServicePort) -> String {
    let last = own.to.map(|to| format!("-{to}")).unwrap_or_default();
    let protocol = own.protocol.as_ref().map_or("tcp", |p| p.as_str());
    format!("{}{last}/{protocol}", own.port.unwrap_or_default())
}

/// A new service in the words of the typed list.
fn in_words(own: &Service, names: &HashMap<Id, String>) -> String {
    let (mut better, needs): (Vec<Need>, Vec<Need>) = own.needs.iter().cloned().partition(Need::is_optional);
    better.iter_mut().for_each(|n| n.optional = None);
    let on: Vec<String> = own.runs_on.iter().map(|t| name_of(t, names)).collect();
    let keepers: Vec<String> = own.keepers.iter().filter_map(|id| names.get(id).cloned()).collect();
    let said = |words: &str, text: String| (!text.is_empty()).then(|| format!("{words}{text}"));
    let kind = own.kind.as_deref().and_then(nexmap_services::find).filter(|k| key(k.name) != key(&own.name));
    [
        kind.map(|k| k.name.to_owned()),
        match own.open_place() {
            Some(name) => Some(format!("runs on “{name}”")),
            None if on.is_empty() => Some("runs nowhere yet".into()),
            None => said("runs on ", on.join(", then ")),
        },
        said("needs ", needs_in_words(&needs, names)),
        said("works better with ", needs_in_words(&better, names)),
        said("looked after by ", keepers.join(", ")),
        own.address.clone(),
        own.public_name.clone(),
        said("", own.ports.iter().map(port_in_words).collect::<Vec<_>>().join(", ")),
        own.status.as_ref().map(|s| s.as_str().to_owned()),
        own.start_order.as_ref().map(|o| match o {
            StartOrder::Later => "can wait after a power cut".to_owned(),
            o => format!("starts {} after a power cut", order_words(o)),
        }),
        own.priority.as_ref().map(|p| format!("priority {p}")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}
