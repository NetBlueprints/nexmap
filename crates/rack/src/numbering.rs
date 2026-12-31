//! Labels for many cables at once, by a pattern such as `{panel}-{port}`. Nothing is written here
//! before somebody has seen it: [`number`] says what each cable would get.

use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use nexmap_model::{Device, DeviceType, Document, Id, Interface, PortRef, RackCable};

use crate::{gear::Side, trace::wired_through};

/// The longest pattern, in characters. It is typed into one line.
const LONGEST: usize = 120;

/// What a pattern can say of a cable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Panel,
    Port,
    From,
    FromPort,
    To,
    ToPort,
    Rack,
    Number,
}

impl Part {
    pub const ALL: [Self; 8] = [
        Self::Panel,
        Self::Port,
        Self::From,
        Self::FromPort,
        Self::To,
        Self::ToPort,
        Self::Rack,
        Self::Number,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Panel => "panel",
            Self::Port => "port",
            Self::From => "from",
            Self::FromPort => "from-port",
            Self::To => "to",
            Self::ToPort => "to-port",
            Self::Rack => "rack",
            Self::Number => "number",
        }
    }

    /// As it stands in a pattern.
    pub fn code(self) -> String {
        match self {
            Self::Number => "{number:001}".into(),
            _ => format!("{{{}}}", self.key()),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Panel => "The name of the patch panel",
            Self::Port => "The port of the patch panel. {port:001} writes it with three digits",
            Self::From => "The device at the first end",
            Self::FromPort => "The port at the first end, as it is called there",
            Self::To => "The device at the second end",
            Self::ToPort => "The port at the second end, as it is called there",
            Self::Rack => "The rack that the panel is in, or else the first end",
            Self::Number => "Counts up. {number:101} starts at 101",
        }
    }

    /// Why a cable has none.
    fn missing(self) -> &'static str {
        match self {
            Self::Panel | Self::Port => "no patch panel at either end",
            Self::Rack => "not in a rack",
            _ => "an end that is gone, or has no name",
        }
    }
}

/// How a number is written: with this many digits, and counting from there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Digits {
    width: usize,
    start: u64,
}

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Words(String),
    Part(Part, Option<Digits>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern(Vec<Piece>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternError {
    Empty,
    /// Every cable would get the same label.
    NoPart,
    Unknown(String),
    Open,
    Digits(String),
    Long,
}

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "Type a pattern, or take one from below."),
            Self::NoPart => {
                write!(
                    f,
                    "Every cable would get the same label. Put in a part that differs, such as {{port}}."
                )
            }
            Self::Unknown(name) => write!(f, "There is no part called {{{name}}}. Take one from below."),
            Self::Open => write!(f, "A brace is open or left over. A part looks like {{port}}."),
            Self::Digits(name) => write!(
                f,
                "{{{name}}} cannot be read. Only {{port}} and {{number}} take digits, as in {{number:001}}."
            ),
            Self::Long => write!(f, "The pattern is too long for a label."),
        }
    }
}

impl std::error::Error for PatternError {}

impl Pattern {
    pub fn read(text: &str) -> Result<Self, PatternError> {
        let mut rest = text.trim();
        if rest.is_empty() {
            return Err(PatternError::Empty);
        }
        if rest.chars().count() > LONGEST {
            return Err(PatternError::Long);
        }
        let mut pieces = Vec::new();
        while !rest.is_empty() {
            let words = &rest[..rest.find('{').unwrap_or(rest.len())];
            if words.contains('}') {
                return Err(PatternError::Open);
            }
            if !words.is_empty() {
                pieces.push(Piece::Words(words.to_owned()));
                rest = &rest[words.len()..];
                continue;
            }
            let end = rest.find('}').ok_or(PatternError::Open)?;
            let inside = &rest[1..end];
            if inside.contains('{') {
                return Err(PatternError::Open);
            }
            rest = &rest[end + 1..];
            let (name, digits) = match inside.split_once(':') {
                Some((name, digits)) => (name, Some(digits.trim())),
                None => (inside, None),
            };
            let name = name.trim().to_lowercase();
            let part = Part::ALL
                .into_iter()
                .find(|p| p.key() == name)
                .ok_or_else(|| PatternError::Unknown(inside.to_owned()))?;
            let digits = match digits {
                None => None,
                Some(digits) => {
                    let start = digits.parse().ok().filter(|_| {
                        matches!(part, Part::Port | Part::Number)
                            && digits.len() <= 9
                            && digits.bytes().all(|b| b.is_ascii_digit())
                    });
                    let start = start.ok_or_else(|| PatternError::Digits(inside.to_owned()))?;
                    Some(Digits { width: digits.len(), start })
                }
            };
            pieces.push(Piece::Part(part, digits));
        }
        if !pieces.iter().any(|p| matches!(p, Piece::Part(..))) {
            return Err(PatternError::NoPart);
        }
        Ok(Self(pieces))
    }
}

/// What a cable would be called.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbered {
    pub cable: Id,
    pub now: Option<String>,
    /// The new label, or why there is none.
    pub new: Result<String, &'static str>,
    /// Whether another cable would have the same one.
    pub double: bool,
}

/// The label a cable has, if that says anything.
pub fn label_of(cable: &RackCable) -> Option<&str> {
    cable.label.as_deref().map(str::trim).filter(|l| !l.is_empty())
}

/// One label is another, for whoever reads them on two cables.
fn same(label: &str) -> String {
    label.trim().to_lowercase()
}

/// What `cables` would be called, in their order. All others keep their labels, and a number that
/// counts up passes over those.
pub fn number(document: &Document, cables: &[Id], pattern: &Pattern) -> Vec<Numbered> {
    let mut names = Names { document, panels: HashMap::new() };
    // What gets no new label keeps the one it has, as all others do.
    let mut chosen: HashSet<&Id> = cables.iter().collect();
    chosen.retain(|id| {
        document.rack_cables.get(id.as_str()).is_some_and(|c| names.fill(pattern, c, 0).is_ok())
    });
    let kept = document.rack_cables.iter().filter(|c| !chosen.contains(&c.id));
    let kept: HashSet<String> = kept.filter_map(label_of).map(same).collect();
    let mut held = kept.clone();
    let counts = pattern.0.iter().any(|p| matches!(p, Piece::Part(Part::Number, _)));
    // Where counting is, for each text round the number: every panel starts anew.
    let mut next: HashMap<String, u64> = HashMap::new();
    let mut out = Vec::new();
    for cable in cables.iter().filter_map(|id| document.rack_cables.get(id.as_str())) {
        let new = names.fill(pattern, cable, 0).and_then(|round| {
            if !counts {
                return Ok(round);
            }
            let next = next.entry(same(&round)).or_default();
            loop {
                let label = names.fill(pattern, cable, *next)?;
                *next += 1;
                if held.insert(same(&label)) {
                    return Ok(label);
                }
            }
        });
        let now = label_of(cable).map(str::to_owned);
        out.push(Numbered { cable: cable.id.clone(), now, new, double: false });
    }
    let mut times: HashMap<String, usize> = HashMap::new();
    for label in out.iter().filter_map(|n| n.new.as_ref().ok()) {
        *times.entry(same(label)).or_default() += 1;
    }
    for own in &mut out {
        let label = own.new.as_deref().map(same);
        own.double = label.is_ok_and(|label| times[&label] > 1 || kept.contains(&label));
    }
    out
}

/// Writes the labels. Returns how many have changed.
pub fn write(document: &mut Document, cables: &[Id], pattern: &Pattern) -> usize {
    let new = number(document, cables, pattern).into_iter();
    let new: Vec<_> =
        new.filter_map(|n| Some((n.cable, n.new.ok().filter(|new| Some(new) != n.now.as_ref())?))).collect();
    for (id, label) in &new {
        document.rack_cables.update(id.as_str(), |c| c.label = Some(label.clone()));
    }
    new.len()
}

/// The names that go into patterns, with what was worked out about each panel.
struct Names<'a> {
    document: &'a Document,
    panels: HashMap<Id, HashMap<Id, PortName<'a>>>,
}

#[derive(Clone, Copy)]
enum PortName<'a> {
    /// The number, and how many digits the highest of the panel has.
    Number(u64, usize),
    Words(&'a str),
}

impl<'a> Names<'a> {
    fn port(&self, end: &PortRef) -> Option<(&'a Device, &'a Interface)> {
        let device = self.document.devices.get(end.device_id.as_str())?;
        Some((device, device.interface(end.iface_id.as_str())?))
    }

    fn fill(&mut self, pattern: &Pattern, cable: &RackCable, by: u64) -> Result<String, &'static str> {
        let mut out = String::new();
        for piece in &pattern.0 {
            match piece {
                Piece::Words(words) => out += words,
                Piece::Part(Part::Number, digits) => {
                    let digits = digits.unwrap_or(Digits { width: 1, start: 1 });
                    out += &format!("{:0width$}", digits.start + by, width = digits.width);
                }
                Piece::Part(part, digits) => {
                    let word = self.word(*part, *digits, cable);
                    out += word.as_deref().map(str::trim).filter(|w| !w.is_empty()).ok_or(part.missing())?;
                }
            }
        }
        Ok(out)
    }

    fn word(&mut self, part: Part, digits: Option<Digits>, cable: &RackCable) -> Option<String> {
        let ends = [&cable.a_end, &cable.b_end];
        let panel = ends
            .into_iter()
            .filter_map(|end| self.port(end))
            .find(|(device, _)| device.device_type == DeviceType::PatchPanel);
        match part {
            Part::Panel => Some(panel?.0.name.clone()),
            Part::Port => {
                let (device, port) = panel?;
                let names = self.panels.entry(device.id.clone()).or_insert_with(|| port_names(device));
                Some(match names.get(&port.id)? {
                    PortName::Words(words) => (*words).to_owned(),
                    PortName::Number(number, width) => {
                        format!("{number:0width$}", width = digits.map_or(*width, |d| d.width))
                    }
                })
            }
            Part::From | Part::To => {
                let end = ends[usize::from(part == Part::To)];
                Some(self.document.devices.get(end.device_id.as_str())?.name.clone())
            }
            Part::FromPort | Part::ToPort => {
                Some(self.port(ends[usize::from(part == Part::ToPort)])?.1.name.clone())
            }
            Part::Rack => {
                let device = panel
                    .map(|p| p.0)
                    .or_else(|| self.document.devices.get(cable.a_end.device_id.as_str()))?;
                Some(self.document.racks.get(device.rack_id.as_ref()?.as_str())?.name.clone())
            }
            Part::Number => None,
        }
    }
}

/// What each port of a panel is called on a label. A port at the back is called as the one in
/// front that it goes to. The number at the end is enough, unless two ports share it.
fn port_names(panel: &Device) -> HashMap<Id, PortName<'_>> {
    let front = |port: &Interface| Side::of(port.side.as_ref()) == Side::Front;
    let number = |name: &str| {
        let name = name.trim();
        let digits = name.bytes().rev().take_while(u8::is_ascii_digit).count();
        name[name.len() - digits..].parse::<u64>().ok()
    };
    let ports: Vec<(&Id, &Interface)> = panel
        .interfaces
        .iter()
        .map(|p| (&p.id, wired_through(panel, p).filter(|other| front(other) && !front(p)).unwrap_or(p)))
        .collect();
    // Each port once, by what it is called.
    let own: HashMap<&Id, &Interface> = ports.iter().map(|(_, p)| (&p.id, *p)).collect();
    let numbers: Option<HashSet<u64>> = own.values().map(|p| number(&p.name)).collect();
    let highest = numbers.filter(|n| n.len() == own.len()).and_then(|n| n.into_iter().max());
    let name = |port: &'_ Interface| highest.zip(number(&port.name));
    ports
        .into_iter()
        .map(|(id, port)| {
            let name = match name(port) {
                Some((highest, n)) => PortName::Number(n, highest.to_string().len()),
                None => PortName::Words(&port.name),
            };
            (id.clone(), name)
        })
        .collect()
}

/// Patterns to start from, the likeliest first: the one this design had last, the way its cables
/// are labelled already, and then what suits their ends.
pub fn ideas(document: &Document, cables: &[Id]) -> Vec<String> {
    let mut out: Vec<String> = document.project.label_scheme.iter().cloned().collect();
    out.extend(as_labelled(document));
    let cables = || cables.iter().filter_map(|id| document.rack_cables.get(id.as_str()));
    let panel = |cable: &RackCable| {
        let ends = [&cable.a_end, &cable.b_end].into_iter();
        let mut devices = ends.filter_map(|end| document.devices.get(end.device_id.as_str()));
        devices.find(|d| d.device_type == DeviceType::PatchPanel).map(|d| &d.id)
    };
    let panels: Vec<&Id> = cables().filter_map(panel).collect();
    let by_panel = panels.len() * 2 >= cables().count().max(1);
    let one = panels.iter().collect::<HashSet<_>>().len() == 1;
    let count = |head: &str| match cables().count() {
        0..1000 => format!("{head}{{number:001}}"),
        _ => format!("{head}{{number:0001}}"),
    };
    let mut usual = vec![count("C-"), "{from}-{from-port}".into()];
    let mut at_panel = vec!["{panel}-{port}".to_owned()];
    if one {
        at_panel.push("P-{port}".into());
    }
    if by_panel {
        out.extend(at_panel);
        out.extend(usual);
    } else {
        if !panels.is_empty() {
            usual.extend(at_panel);
        }
        out.extend(usual);
    }
    let mut seen = HashSet::new();
    out.retain(|p| Pattern::read(p).is_ok() && seen.insert(p.trim().to_owned()));
    out
}

/// The patterns that go on as most labels of the design are: "P-{port}" if their numbers are those
/// of the panel's ports, and "P-{number:001}", which counts on.
fn as_labelled(document: &Document) -> Vec<String> {
    let mut heads: HashMap<(&str, usize), usize> = HashMap::new();
    for label in document.rack_cables.iter().filter_map(label_of) {
        let digits = label.bytes().rev().take_while(u8::is_ascii_digit).count();
        let head = &label[..label.len() - digits];
        if (1..=9).contains(&digits) && !head.contains(['{', '}']) {
            *heads.entry((head, digits)).or_default() += 1;
        }
    }
    let most = heads.into_iter().max_by(|a, b| (a.1, b.0).cmp(&(b.1, a.0)));
    let Some(((head, digits), count)) = most.filter(|(_, count)| *count > 1) else { return Vec::new() };
    let by_port = format!("{head}{{port:{:0digits$}}}", 1);
    let all: Vec<Id> = document.rack_cables.ids().cloned().collect();
    let found = Pattern::read(&by_port).map(|p| number(document, &all, &p)).unwrap_or_default();
    let same = found.iter().filter(|n| n.now.is_some() && n.new.as_ref().ok() == n.now.as_ref()).count();
    let counting = format!("{head}{{number:{:0digits$}}}", 1);
    if same * 2 > count { vec![by_port, counting] } else { vec![counting] }
}

#[cfg(test)]
mod tests {
    use nexmap_model::Face;

    use super::*;
    use crate::testing::*;

    /// Two panels and a switch. Two cables go to the first panel, one to the second and one to none.
    fn design() -> Document {
        let named = |mut device: Device, name: &str| {
            device.name = name.into();
            device
        };
        let gear = [
            named(panel("p1", 24), "PP-01"),
            named(panel("p2", 8), "PP-02"),
            named(with_ports(racked("sw", DeviceType::Switch, 10, 1), 8), "SW"),
        ];
        let mut doc = document([rack("r1", 42)], gear, []);
        for (id, a, b) in [
            ("c1", front(&doc, "p1", 2), ("sw", "sw-0")),
            ("c2", front(&doc, "p1", 11), ("sw", "sw-1")),
            ("c3", front(&doc, "p2", 2), ("sw", "sw-2")),
        ] {
            // The panel is at the second end of one.
            let ends = (at(b.0, b.1), a);
            let (a, b) = if id == "c2" { ends } else { (ends.1, ends.0) };
            doc.rack_cables.insert(RackCable { id: id.into(), ..RackCable::new(a, b, "#000") });
        }
        doc.rack_cables.insert(cable("c4", ("sw", "sw-3"), ("sw", "sw-4")));
        doc
    }

    fn front(doc: &Document, id: &str, n: usize) -> PortRef {
        let device = doc.devices.get(id).unwrap();
        let mut ports = device.interfaces.iter().filter(|p| Side::of(p.side.as_ref()) == Side::Front);
        at(id, ports.nth(n - 1).unwrap().id.as_str())
    }

    fn ids(doc: &Document) -> Vec<Id> {
        doc.rack_cables.iter().map(|c| c.id.clone()).collect()
    }

    fn labels(doc: &Document, pattern: &str) -> Vec<String> {
        let pattern = Pattern::read(pattern).unwrap();
        let word = |n: Numbered| match n.new {
            Ok(label) if n.double => format!("{label}!"),
            Ok(label) => label,
            Err(_) => "-".into(),
        };
        number(doc, &ids(doc), &pattern).into_iter().map(word).collect()
    }

    fn label(doc: &mut Document, id: &str, label: &str) {
        doc.rack_cables.update(id, |c| c.label = Some(label.into()));
    }

    #[test]
    fn a_pattern_is_read_or_refused_in_words() {
        for good in ["{panel}-{port}", " {Panel}/{ port } ", "C-{number:001}", "{from}:{from-port} é"] {
            assert!(Pattern::read(good).is_ok(), "{good}");
        }
        for (bad, why) in [
            ("  ", "Type a pattern"),
            ("P-01", "the same label"),
            ("{panle}-{port}", "no part called {panle}"),
            ("{port", "brace"),
            ("port}", "brace"),
            ("{{port}}", "brace"),
            ("{panel:01}", "take digits"),
            ("{number:}", "take digits"),
            ("{number:-1}", "take digits"),
            ("{number:0000000001}", "take digits"),
        ] {
            let said = Pattern::read(bad).unwrap_err().to_string();
            assert!(said.contains(why), "{bad}: {said}");
        }
        for part in Part::ALL {
            assert!(Pattern::read(&part.code()).is_ok(), "{part:?}");
        }
    }

    #[test]
    fn a_number_says_where_the_cable_is_and_what_has_no_panel_says_so() {
        let mut doc = design();
        assert_eq!(labels(&doc, "{panel}-{port}"), ["PP-01-02", "PP-01-11", "PP-02-2", "-"]);
        assert_eq!(labels(&doc, "P-{port:1}"), ["P-2!", "P-11", "P-2!", "-"]);
        assert_eq!(labels(&doc, "{from}>{to}")[1], "SW>PP-01");
        assert_eq!(labels(&doc, "{from-port}")[3], doc.devices.get("sw").unwrap().interfaces[3].name);
        // A name of nothing but blanks is none, and so is a rack that something is not in.
        doc.devices.update("p1", |d| (d.name, d.rack_id) = (" ".into(), None));
        assert_eq!(labels(&doc, "{panel}-{port}"), ["-", "-", "PP-02-2", "-"]);
        assert_eq!(labels(&doc, "{rack}/{number}")[0], "-");
    }

    #[test]
    fn a_cable_at_the_back_of_a_panel_is_called_as_the_port_in_front() {
        let mut doc = design();
        let device = doc.devices.get("p1").unwrap();
        let first = front(&doc, "p1", 2);
        let back = wired_through(device, device.interface(first.iface_id.as_str()).unwrap()).unwrap();
        assert_eq!(back.side, Some(Face::Rear));
        let behind = at("p1", back.id.as_str());
        doc.rack_cables
            .insert(RackCable { id: "c5".into(), ..RackCable::new(behind, at("sw", "sw-6"), "#000") });
        // Both sides of one port get one number, which is said.
        assert_eq!(labels(&doc, "{panel}-{port}"), ["PP-01-02!", "PP-01-11", "PP-02-2", "-", "PP-01-02!"]);
    }

    #[test]
    fn ports_that_share_their_number_keep_their_whole_name() {
        let mut doc = design();
        doc.devices.update("p1", |d| {
            for (i, port) in d.interfaces.iter_mut().enumerate() {
                port.name = format!("{}{}", ["A", "B"][i / 2 % 2], i / 4 + 1);
            }
        });
        let found = labels(&doc, "{port}");
        assert!(found[0].starts_with(['A', 'B']) && found[1].starts_with(['A', 'B']), "{found:?}");
    }

    #[test]
    fn counting_passes_over_what_is_taken_and_starts_anew_for_each_panel() {
        let mut doc = design();
        assert_eq!(labels(&doc, "C-{number:001}"), ["C-001", "C-002", "C-003", "C-004"]);
        assert_eq!(labels(&doc, "C-{number:99}")[1], "C-100");
        assert_eq!(labels(&doc, "{panel}.{number}"), ["PP-01.1", "PP-01.2", "PP-02.1", "-"]);
        label(&mut doc, "c2", "c-001 ");
        let rest: Vec<Id> = ["c1", "c3", "c4"].map(Id::from).into();
        assert_eq!(write(&mut doc, &rest, &Pattern::read("C-{number:001}").unwrap()), 3);
        let now: Vec<&str> = doc.rack_cables.iter().filter_map(label_of).collect();
        assert_eq!(now, ["C-002", "c-001", "C-003", "C-004"]);
    }

    #[test]
    fn a_label_that_stays_makes_a_double() {
        let mut doc = design();
        label(&mut doc, "c4", "pp-01-02");
        // It has no panel, so it keeps the label it has.
        assert_eq!(labels(&doc, "{panel}-{port}"), ["PP-01-02!", "PP-01-11", "PP-02-2", "-"]);
        let pattern = Pattern::read("{panel}-{port}").unwrap();
        let all = ids(&doc);
        assert_eq!(write(&mut doc, &all, &pattern), 3);
        assert_eq!(write(&mut doc, &all, &pattern), 0, "nothing changes the second time");
    }

    #[test]
    fn the_likeliest_pattern_comes_first() {
        let mut doc = design();
        let all = ids(&doc);
        assert_eq!(ideas(&doc, &all), ["{panel}-{port}", "C-{number:001}", "{from}-{from-port}"]);
        assert_eq!(ideas(&doc, &all[..2])[1], "P-{port}");
        assert_eq!(ideas(&doc, &all[3..]), ["C-{number:001}", "{from}-{from-port}"]);
        for (id, own) in [("c1", "K-07"), ("c2", "K-08"), ("c3", "spare")] {
            label(&mut doc, id, own);
        }
        assert_eq!(ideas(&doc, &all)[..2], ["K-{number:01}", "{panel}-{port}"]);
        doc.project.label_scheme = Some("{rack}-{number:001}".into());
        assert_eq!(ideas(&doc, &all)[..2], ["{rack}-{number:001}", "K-{number:01}"]);
        // Labels that are those of the ports are known as such.
        for (id, own) in [("c1", "K-02"), ("c2", "K-11")] {
            label(&mut doc, id, own);
        }
        doc.project.label_scheme = None;
        assert_eq!(ideas(&doc, &all)[..2], ["K-{port:01}", "K-{number:01}"]);
        // One that a newer version wrote and nobody here can read is passed over.
        doc.project.label_scheme = Some("{moon}".into());
        assert_eq!(ideas(&doc, &all)[0], "K-{port:01}");
    }
}
