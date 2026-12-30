//! Keeps the user guide in docs/guide whole. Whatever a person can meet in the app has to
//! be in it: the tests below read the app's own lists, and say which page lacks what.
//!
//! The pages in [`written`] are made from those lists. When one is out of date, run
//! `NEXMAP_RECORD=1 cargo test -p nexmap-app --lib guide`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{App, Keystroke, TestAppContext};
use nexmap_engine::fit::cable::Family;
use nexmap_engine::{
    Code,
    rules::{BuiltIn, find_restated, make_rule},
};
use nexmap_export::{config::Syntax, labels};
use nexmap_import::{Command as Output, Format, TableKind};
use nexmap_library::{Priority, ProjectSort, Status, VersionReason};
use nexmap_model::{Document, RuleKind};
use nexmap_plan::{colour::ColourBy, nextext, templates::TEMPLATES};
use nexmap_rack::{
    catalogue::{GEAR, Group, RACK_KINDS},
    rooms::{ROOMS, plain_name},
    templates::TEMPLATES as RACK_TEMPLATES,
};
use serde_json::Value;

use crate::{
    editor::{DEVICE_GROUPS, HARDWARE, SCORE_EXPLAINED, Tab, device_types},
    help::{BY_HAND, GLOSSARY, HelpPage},
    home::data::{Kind, Need},
    palette::commands::{Command, Needs, Scope},
    settings::{self, keymap},
    start::Making,
    transfer::{EXPORTS, ExportKind},
};

/// The fewest and most words a page may have. Shorter ones belong together, and longer
/// ones are hard to find anything in.
const WORDS: (usize, usize) = (300, 2500);
/// The largest picture, in bytes, and the widest, in pixels.
const PICTURE: (u64, f64) = (170 * 1024, 1600.);

const HOW: &str = "The guide is in docs/guide. CONTRIBUTING.md says how it is kept complete.";

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide")
}

/// Every page by its file name.
fn pages() -> BTreeMap<String, String> {
    let read = fs::read_dir(folder()).unwrap().map(|entry| entry.unwrap().path());
    read.filter(|path| path.extension().is_some_and(|e| e == "md"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            // Git may turn line endings on Windows.
            (name, fs::read_to_string(&path).unwrap().replace("\r\n", "\n"))
        })
        .collect()
}

/// Text as it is compared: any case, any quotes and spacing, no marks.
fn plain(text: &str) -> String {
    let text = text.replace(['*', '`'], "").replace(['\u{2019}', '\u{2018}'], "'").to_lowercase();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Problems found, to be told all at once.
#[derive(Default)]
struct Missing(Vec<String>);

impl Missing {
    /// `what` has to be named on the page `file`.
    fn need(&mut self, pages: &BTreeMap<String, String>, file: &str, what: &str, name: &str) {
        let Some(page) = pages.get(file) else {
            return self
                .0
                .push(format!("docs/guide/{file} is not there. It should tell of {what} \"{name}\"."));
        };
        if !plain(page).contains(&plain(name)) {
            self.0.push(format!("docs/guide/{file} does not mention {what} \"{name}\"."));
        }
    }

    fn tell(self) {
        assert!(
            self.0.is_empty(),
            "{} problems in the guide:\n  {}\n{HOW}",
            self.0.len(),
            self.0.join("\n  ")
        );
    }
}

// ---------- the pages made from the app's lists ----------

/// The pages made from the app's own lists, by file name.
fn written(cx: &App) -> [(&'static str, String); 4] {
    [
        ("shortcuts.md", shortcuts(cx)),
        ("device-types.md", device_type_page()),
        ("rack-gear.md", rack_gear()),
        ("glossary.md", glossary()),
    ]
}

/// A cell of a table, in which a bar would end it.
fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// Keys as they are printed on the keyboard, on Windows and Linux or on a Mac.
fn key_names(keys: &Keystroke, mac: bool) -> String {
    let held = &keys.modifiers;
    let main = match keys.key.as_str() {
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "backspace" if mac => "Delete",
        "backspace" => "Backspace",
        "delete" if mac => "Fn Delete",
        "delete" => "Delete",
        "escape" => "Esc",
        "enter" if mac => "Return",
        "enter" => "Enter",
        "space" => "Space",
        "tab" => "Tab",
        "menu" => "Menu",
        "home" => "Home",
        "end" => "End",
        "pageup" => "Page Up",
        "pagedown" => "Page Down",
        _ => "",
    };
    let main = if main.is_empty() { keys.key.to_uppercase() } else { main.to_owned() };
    let mut names = Vec::new();
    if held.control || held.platform {
        names.push(if mac { "Cmd".to_owned() } else { "Ctrl".to_owned() });
    }
    if held.alt {
        names.push(if mac { "Option".into() } else { "Alt".into() });
    }
    if held.shift {
        names.push("Shift".into());
    }
    names.push(main);
    names.iter().map(|n| format!("<kbd>{n}</kbd>")).collect::<Vec<_>>().join("+")
}

fn shortcuts(cx: &App) -> String {
    let mut out = String::from(
        "# Every command and its keys

This page lists everything NexMap can do by name. Press <kbd>Ctrl</kbd>+<kbd>K</kbd> \
(<kbd>Cmd</kbd>+<kbd>K</kbd> on a Mac) and type part of a name to run it, wherever you are. The same \
list is in the app under **Keyboard shortcuts**, which <kbd>F1</kbd> or <kbd>?</kbd> opens.

You can give any command other keys: see [Change a shortcut](settings.md#change-a-shortcut). A dash \
means that the command has no keys until you choose some.

> [!NOTE]
> Keys that are a single letter work while the drawing has the keyboard. In a text field they type, as \
you would expect. Click the drawing, or press <kbd>Esc</kbd>, to give it the keyboard again.

",
    );
    for scope in Scope::ALL {
        let about = match scope {
            Scope::Everywhere => "These work on every screen. Those about a project need one to be open.",
            Scope::Diagram => "These work in the network diagram.",
            Scope::Racks => "These work in the rack designer, in 3D too.",
            Scope::Plan => "These work where you say what runs on the machines.",
            Scope::Floors => "These work on the floors, where you say where everything stands.",
            Scope::Home => "These work in the project library.",
            Scope::Writing => "These format the text of a note or a description.",
        };
        let _ = writeln!(
            out,
            "## {}\n\n{about}\n\n| Command | Windows and Linux | Mac |\n| --- | --- | --- |",
            scope.label()
        );
        for command in Command::all().filter(|c| c.scope == scope) {
            let keys = keymap::keys_for(&*(command.action)(), cx);
            let names = |mac: bool| {
                let names: Vec<_> = keys.iter().map(|k| key_names(k, mac)).collect();
                if names.is_empty() { "-".to_owned() } else { names.join(" or ") }
            };
            let _ = writeln!(out, "| {} | {} | {} |", cell(command.title), names(false), names(true));
        }
        out.push('\n');
    }
    out += "On a Mac, <kbd>Cmd</kbd>+<kbd>Ctrl</kbd>+<kbd>F</kbd> is full screen, <kbd>Cmd</kbd>+<kbd>H</kbd> \
hides NexMap, <kbd>Cmd</kbd>+<kbd>M</kbd> puts the window in the Dock and <kbd>Cmd</kbd>+<kbd>W</kbd> closes it.\n\n## Mouse and touchpad\n\n\
| Do this | To |\n| --- | --- |\n";
    for (how, what) in BY_HAND {
        let _ = writeln!(out, "| {how} | {what} |");
    }
    out += "\n[Move around with the keyboard](accessibility.md#use-the-keyboard-alone) shows how these fit \
together, and [Present](present.md#keys-while-presenting) has the keys for showing a design to others.\n";
    out
}

fn device_type_page() -> String {
    let mut out = format!(
        "# Every type of device

NexMap draws {} types of device, in the groups the library shows. Most come in several **looks**: the forms \
that kind of thing has in life. A look changes how a device is drawn and nothing else. The first look \
listed is the usual one. [Add and describe devices](devices.md) shows how to add one and choose its look.

The words in the second column stand for the type in [NexText](nextext.md); any of them will do. The word \
after each look is what NexText and spreadsheets call it, as in `camera Yard-1 look=dome`.

> [!TIP]
> Not sure what to pick? Search the library for what you call the thing. It also knows other words, such \
as wifi, till and cctv. **Device**, in the first group, suits anything that has no type of its own.

",
        device_types().count()
    );
    for (group, kinds) in DEVICE_GROUPS {
        let _ = writeln!(out, "## {group}\n\n| Type | In NexText | Looks |\n| --- | --- | --- |");
        for (kind, _, name, _) in device_types().filter(|(kind, ..)| kinds.contains(kind)) {
            let words: Vec<String> =
                nextext::type_words(&kind).split(' ').map(|w| format!("`{w}`")).collect();
            let looks: Vec<String> =
                kind.looks().iter().map(|look| format!("{} `{}`", look.label, look.key)).collect();
            let looks = if looks.is_empty() { "One look".to_owned() } else { looks.join("; ") };
            let _ = writeln!(out, "| {name} | {} | {} |", words.join(" "), cell(&looks));
        }
        out.push('\n');
    }
    out += "## Hardware NexMap knows\n\nSearch the library for one of these models, or pick it under \
**Hardware** in the inspector. NexMap then fills in the maker, model, height, ports, power, weight and \
depth from what the maker publishes.\n\n| Type | Models |\n| --- | --- |\n";
    let mut models: Vec<(&str, Vec<String>)> = Vec::new();
    for hardware in &HARDWARE {
        let kind = hardware.device_type();
        let name = device_types().find(|(k, ..)| *k == kind).map_or("", |(_, _, name, _)| name);
        let model = format!("{} {}", hardware.vendor, hardware.model);
        match models.iter_mut().find(|(n, _)| *n == name) {
            Some((_, list)) => list.push(model),
            None => models.push((name, vec![model])),
        }
    }
    for (name, list) in models {
        let _ = writeln!(out, "| {name} | {} |", list.join(", "));
    }
    out + "\nMakers and models are named only so that you can find them. NexMap has nothing to do with these companies.\n"
}

fn rack_gear() -> String {
    let mut out = format!(
        "# Racks, gear and ready-made racks

This page lists what the rack designer offers: {} kinds of gear, {} kinds of rack and {} complete racks to \
start from. [Put a rack together](rack-designer.md) shows how to use them.

Sizes, power, weight and depth are typical of each kind, not of any one maker's product. Change them in the \
inspector when you know the real figures, or use **Fill in from a known model**.

Gear that has a back of its own comes with it: power supplies, network and other cards, and the management \
and console ports. Servers and storage have their network ports there too. Press <kbd>F</kbd> to see the \
back, and choose **Ports and parts** to [change it](rack-ports.md). Two supplies are one on each feed. The \
ports in the lists below are those for data. Gear in designs you made before stays as it is.

## Kinds of rack

| Kind | For | Units | Depth |\n| --- | --- | --- | --- |\n",
        GEAR.len(),
        RACK_KINDS.len(),
        RACK_TEMPLATES.len()
    );
    for kind in &RACK_KINDS {
        let depth = kind.depth_mm.map_or("Open".to_owned(), |d| format!("{d} mm"));
        let _ = writeln!(out, "| {} | {} | {} | {depth} |", kind.label, kind.hint, kind.height);
    }
    out += "\nThe height can be anything from 1 to 1000 units. NexMap counts units from 1 at the bottom. A vertical bracket has at most 6, counted from the wall.\n\n\
## Complete racks\n\n| Rack | What is in it |\n| --- | --- |\n";
    for template in &RACK_TEMPLATES {
        let _ = writeln!(out, "| {} | {} |", template.label, template.hint);
    }
    out += "\n## Gear\n\nHeights are in rack units (U). Gear marked 0U hangs on the side rails and takes no units.\n\n";
    for group in Group::ALL {
        let _ = writeln!(out, "### {}\n\n| Gear | Figures |\n| --- | --- |", group.label());
        for gear in GEAR.iter().filter(|g| g.group == group) {
            let _ = writeln!(out, "| {} | {} |", cell(gear.label), gear.summary());
        }
        out.push('\n');
    }
    out.trim_end().to_owned() + "\n"
}

fn glossary() -> String {
    let mut out = String::from(
        "# Glossary

The words NexMap and this guide use, in plain English. The same list is in the app: open **Help**, then \
**Glossary**, or press <kbd>Ctrl</kbd>+<kbd>K</kbd> (<kbd>Cmd</kbd>+<kbd>K</kbd> on a Mac) and type \
glossary. The search box there finds a word, and other words that mention it.

| Word | Meaning |\n| --- | --- |\n",
    );
    for word in &GLOSSARY {
        let _ = writeln!(out, "| **{}** | {} |", word.word, cell(word.meaning));
    }
    out + "\nFor the names of the things you can draw, see [Every type of device](device-types.md).\n"
}

/// The usual shortcuts, as the app sets them up.
fn with_keys<T>(cx: &mut TestAppContext, read: impl FnOnce(&App) -> T) -> T {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::editor::init(cx);
        crate::home::init(cx);
        crate::rack::init(cx);
        crate::transfer::init(cx);
        crate::shell::init(cx);
        read(cx)
    })
}

// Command stands where Control does on a Mac, so the lists are compared elsewhere.
#[gpui_kit::test]
fn the_lists_in_the_guide_are_those_of_the_app(cx: &mut TestAppContext) {
    if cfg!(target_os = "macos") {
        return;
    }
    let written = with_keys(cx, written);
    let pages = pages();
    let mut old = Vec::new();
    for (name, text) in written {
        if pages.get(name) != Some(&text) {
            if std::env::var_os("NEXMAP_RECORD").is_some() {
                fs::write(folder().join(name), text).unwrap();
            }
            old.push(name);
        }
    }
    assert!(
        old.is_empty(),
        "These pages no longer say what the app does: {}.\nRun `NEXMAP_RECORD=1 cargo test -p nexmap-app --lib guide` twice, and look at the difference.\n{HOW}",
        old.join(", ")
    );
}

// ---------- everything has its place ----------

/// Every page that people wrote, in one text, so that a list alone does not count as
/// telling about something.
fn told(pages: &BTreeMap<String, String>) -> String {
    let lists = ["shortcuts.md", "device-types.md", "rack-gear.md", "glossary.md"];
    plain(
        &pages
            .iter()
            .filter(|(name, _)| !lists.contains(&name.as_str()))
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[test]
fn every_command_is_explained() {
    let told = told(&pages());
    let mut missing = Missing::default();
    for command in Command::all().filter(|c| c.needs != Needs::Keyboard) {
        if !told.contains(&plain(command.title)) {
            let page = match command.scope {
                Scope::Everywhere => "the page it belongs to",
                Scope::Diagram => "the diagram's page it belongs to",
                Scope::Racks => {
                    "rack-designer.md, rack-cabling.md, rack-3d.md, rack-power.md or rack-handoff.md"
                }
                Scope::Plan => "services.md",
                Scope::Floors => "whereabouts.md or floor-plans.md",
                Scope::Home => "library.md",
                Scope::Writing => "notes-and-zones.md",
            };
            missing
                .0
                .push(format!("The command \"{}\" is only listed. Explain it in {page}.", command.title));
        }
    }
    missing.tell();
}

#[test]
fn every_setting_and_choice_is_explained() {
    let pages = pages();
    let mut missing = Missing::default();
    for (section, label) in settings::every_setting() {
        missing.need(&pages, "settings.md", "the settings under", section);
        missing.need(&pages, "settings.md", "the setting", label);
    }
    fn labels<T: Copy>(all: &[T], label: fn(T) -> &'static str) -> Vec<&'static str> {
        all.iter().map(|c| label(*c)).collect()
    }
    let choices = [
        labels(settings::Spark::ALL, settings::Spark::label),
        labels(settings::Density::ALL, settings::Density::label),
        labels(settings::TextSize::ALL, settings::TextSize::label),
        labels(settings::Grid::ALL, settings::Grid::label),
        labels(settings::NameSize::ALL, settings::NameSize::label),
        labels(settings::LinkShape::ALL, settings::LinkShape::label),
        labels(settings::LinkArrow::ALL, settings::LinkArrow::label),
        labels(settings::Wheel::ALL, settings::Wheel::label),
        labels(settings::Motion::ALL, settings::Motion::label),
        vec!["Once a day", "Only when I ask"],
    ];
    for choice in choices.concat() {
        missing.need(&pages, "settings.md", "the choice", choice);
    }
    missing.tell();
}

/// The heading in findings.md that explains a finding. A new check does not compile
/// until it is here: write its part of the page too.
fn heading(code: Code) -> &'static str {
    match code {
        Code::DuplicateIp => "An address is used twice",
        Code::InvalidIp | Code::InvalidCidr => "An address is not valid",
        Code::IpOutsideSubnet => "An address is in none of your subnets",
        Code::InvalidSubnet => "A range is not valid",
        Code::OverlappingSubnet => "Subnets overlap",
        Code::SubnetNoGateway => "A subnet has no gateway",
        Code::GatewayInvalid => "A gateway is not an address",
        Code::GatewayOutside | Code::GatewayUnusable => "A gateway cannot work",
        Code::Ipv6Subnet => "An IPv6 range is not checked",
        Code::DuplicateVlan => "A VLAN is defined twice",
        Code::VlanRange => "A VLAN number is out of range",
        Code::TrunkWithoutVlans => "A trunk carries no VLANs",
        Code::AccessWithSeveralVlans => "An access link carries several VLANs",
        Code::MissingEndpoint => "A link has a loose end",
        Code::UnnamedDevice => "A device has no name",
        Code::DuplicateName => "Devices share a name",
        Code::DisconnectedDevice => "A device has no links",
        Code::CabledNotDrawn => "Cabled in the rack, not drawn",
        Code::FoldersElsewhere => "Services use folders on a machine that is not here",
        Code::MissingPort => "A link uses a port that is gone",
        Code::OverloadedPort => "Several links use one port",
        Code::PortMisfit => "Two ports do not fit",
        Code::PortBetween => "Something belongs in between",
        Code::RackCollision => "Gear overlaps in a rack",
        Code::RackOverflow => "Gear is outside its rack",
        Code::RackTooDeep | Code::RackDepthClash => "Gear is too deep",
        Code::PanelOverCapacity => "A patch panel has too many ports",
        Code::CouplingSelf | Code::CouplingMissing | Code::CouplingCrossDevice | Code::CouplingOneSided => {
            "A panel port is wired wrongly"
        }
        Code::LocationLoop => "Places are inside each other",
        Code::LocationOrphan | Code::LocationMissing => "A place no longer exists",
        Code::LocationDuplicate => "Places share a name",
        Code::LocationNesting => "Places are in an unusual order",
        Code::MoreFindings => "More than can be listed",
        Code::SinglePointOfFailure => "A single point of failure",
        Code::Fragmented => "The network is in pieces",
        Code::ConflictingParallelLinks => "A port channel disagrees with itself",
        Code::ScanDerived => "Links were guessed from a scan",
    }
}

#[test]
fn every_finding_is_explained() {
    let pages = pages();
    let page = pages.get("findings.md").map(String::as_str).unwrap_or_default();
    let mut missing = Missing::default();
    for code in Code::ALL {
        if !page
            .lines()
            .any(|line| line.trim_start_matches('#').trim() == heading(*code) && line.starts_with('#'))
        {
            missing.0.push(format!(
                "docs/guide/findings.md has no part headed \"{}\", for {}.",
                heading(*code),
                code.as_str()
            ));
        }
    }
    missing.tell();
}

#[test]
fn everything_else_the_app_offers_is_in_the_guide() {
    let pages = pages();
    let mut missing = Missing::default();
    for tab in Tab::ALL {
        missing.need(&pages, "network-designer.md", "the panel", tab.label());
    }
    for (.., label) in HelpPage::ALL {
        missing.need(&pages, "help.md", "the part of Help", label);
    }
    for by in ColourBy::ALL {
        missing.need(&pages, "views-and-colours.md", "colouring by", by.label());
    }
    for template in TEMPLATES {
        missing.need(&pages, "examples.md", "the template", template.name);
        missing.need(&pages, "examples.md", "what is in a template", template.description);
    }
    for ready in &nexmap_rack::layouts::READY {
        missing.need(&pages, "rack-ports.md", "the layout", ready.label);
    }
    for part in &nexmap_rack::layouts::PARTS {
        missing.need(&pages, "rack-ports.md", "the part", part.label);
    }
    for family in Family::ALL.iter().filter(|f| **f != Family::Unknown) {
        missing.need(&pages, "rack-cabling.md", "the kind of cable", family.label());
    }
    for (_, spellings) in nextext::details() {
        for spelling in spellings.iter().flat_map(|s| s.split(' ')) {
            missing.need(&pages, "nextext.md", "the detail", &format!("{spelling}="));
        }
    }
    for rule in BuiltIn::ALL {
        missing.need(&pages, "rules.md", "the rule", rule.label());
    }
    for (group, kinds) in EXPORTS {
        missing.need(&pages, "export.md", "the exports under", group);
        for kind in kinds {
            missing.need(&pages, "export.md", "the export", kind.name());
        }
    }
    assert_eq!(ExportKind::all().count(), EXPORTS.iter().map(|(_, kinds)| kinds.len()).sum::<usize>());
    for syntax in Syntax::ALL {
        missing.need(&pages, "device-configs.md", "the syntax", syntax.label());
    }
    for sheet in labels::sheets() {
        missing.need(&pages, "rack-labels.md", "the sheet", sheet.name);
    }
    for tape in labels::tapes() {
        missing.need(&pages, "rack-labels.md", "the tape", tape.name);
    }
    for status in Status::ALL {
        missing.need(&pages, "library.md", "the status", status.label());
    }
    for sort in ProjectSort::ALL {
        missing.need(&pages, "library.md", "the order", sort.label());
    }
    for kind in Kind::ALL {
        missing.need(&pages, "library.md", "the kind of project", kind.label());
    }
    for making in Making::ALL {
        missing.need(&pages, "getting-started.md", "the choice", making.name());
    }
    for room in &ROOMS {
        missing.need(&pages, "rack-designer.md", "the starting point", room.label);
    }
    for kind in &RACK_KINDS {
        missing.need(&pages, "rack-designer.md", "the empty rack", plain_name(kind));
    }
    for need in Need::ALL {
        missing.need(&pages, "library.md", "the filter", need.label());
    }
    for priority in Priority::ALL {
        missing.need(&pages, "tasks.md", "the priority", priority.label());
    }
    for reason in VersionReason::ALL {
        missing.need(&pages, "versions.md", "the kind of version", reason.label());
    }
    missing.tell();
}

/// The words import.md uses for a kind of file. A new kind does not compile until it is
/// here: add it to the list in the test below as well.
fn import_name(format: Format) -> &'static str {
    match format {
        Format::Table => "Spreadsheet",
        Format::Visio => "Visio",
        Format::DrawIo => "draw.io",
        Format::GraphMl => "GraphML",
        Format::Nmap => "Nmap",
        Format::NetBox => "NetBox",
        Format::Topology => "Topology JSON",
        Format::CommandOutput => "Command output",
    }
}

#[test]
fn every_import_is_explained() {
    let pages = pages();
    let mut missing = Missing::default();
    use Format::*;
    for format in [Table, Visio, DrawIo, GraphMl, Nmap, NetBox, Topology, CommandOutput] {
        missing.need(&pages, "import.md", "importing a", import_name(format));
    }
    for table in TableKind::ALL {
        let page = if table == TableKind::Services { "import-services.md" } else { "import-spreadsheets.md" };
        for field in table.fields() {
            missing.need(&pages, page, "the column", field.label());
        }
    }
    // Every command it reads has to be on the page, as it is typed.
    let known = |output: Output| match output {
        Output::CdpDetail
        | Output::CdpBrief
        | Output::LldpDetail
        | Output::LldpBrief
        | Output::Arp
        | Output::InterfaceStatus
        | Output::Vlans
        | Output::IpBrief
        | Output::MacTable
        | Output::Inventory
        | Output::Version
        | Output::Config => output.typed(),
    };
    use Output::*;
    for output in [
        CdpDetail,
        CdpBrief,
        LldpDetail,
        LldpBrief,
        Arp,
        InterfaceStatus,
        Vlans,
        IpBrief,
        MacTable,
        Inventory,
        Version,
        Config,
    ] {
        missing.need(&pages, "import-from-devices.md", "the command", known(output));
    }
    missing.tell();
}

// ---------- what the guide says is so ----------

/// The blocks of a language, with the page each is on.
fn blocks(pages: &BTreeMap<String, String>, language: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (name, page) in pages {
        let mut inside: Option<String> = None;
        for line in page.lines() {
            match (&mut inside, line.strip_prefix("```")) {
                (None, Some(word)) if word == language => inside = Some(String::new()),
                (None, Some(_)) => inside = Some("\0".into()),
                (Some(_), Some(_)) => {
                    let text = inside.take().unwrap_or_default();
                    if !text.starts_with('\0') {
                        found.push((name.clone(), text));
                    }
                }
                (Some(text), None) => *text += &format!("{line}\n"),
                (None, None) => {}
            }
        }
    }
    found
}

#[test]
fn every_example_in_the_guide_works() {
    let pages = pages();
    let mut missing = Missing::default();
    let nothing = Document::new("Example");
    let texts = blocks(&pages, "nextext");
    for (page, text) in &texts {
        for problem in nextext::parse(text).problems {
            missing
                .0
                .push(format!("docs/guide/{page} has NexText that does not read well: {problem}\n{text}"));
        }
    }
    let rules = blocks(&pages, "rules");
    let mut kinds = BTreeSet::new();
    for (page, text) in &rules {
        for line in text.lines().filter(|l| !l.is_empty()) {
            match nexmap_engine::rules::parse_rule(&nothing, line) {
                Some(rule) => drop(kinds.insert(rule.kind.to_string())),
                None => missing.0.push(format!("docs/guide/{page} has a rule NexMap cannot read: {line}")),
            }
        }
    }
    for kind in RuleKind::ALL {
        if !kinds.contains(kind.as_str()) {
            missing.0.push(format!("docs/guide/rules.md has no example of a rule about {kind}."));
        }
    }
    // Links go by the names of devices, so a page's samples build on each other.
    let imports: Vec<_> = ["csv", "json", "text"].iter().flat_map(|l| blocks(&pages, l)).collect();
    let mut made: BTreeMap<&str, Document> = BTreeMap::new();
    for (page, text) in imports.iter().filter(|(page, _)| page.starts_with("import")) {
        let design = made.entry(page).or_insert_with(|| nothing.clone());
        match nexmap_import::read_text(text, design) {
            Ok(preview) if preview.changes.is_empty() => {
                missing.0.push(format!("docs/guide/{page} has a sample that adds nothing:\n{text}"));
            }
            Ok(preview) => {
                let before = design.clone();
                preview.apply(design);
                if *design == before {
                    missing.0.push(format!("docs/guide/{page} has a sample that changes nothing:\n{text}"));
                }
            }
            Err(error) => {
                missing.0.push(format!("docs/guide/{page} has a sample that is not read. {error}\n{text}"));
            }
        }
    }
    assert!(!texts.is_empty() && !rules.is_empty() && imports.len() >= 6, "the guide has lost its examples");
    missing.tell();
}

/// The install page tells of every file of a release how to start it, the archive too.
#[test]
fn every_file_to_download_has_its_steps() {
    let page = &pages()["install.md"];
    let sections: Vec<&str> = page.split("\n## ").collect();
    for ending in [".exe", ".dmg", ".deb", ".rpm", ".pkg.tar.zst", ".AppImage", ".flatpak", ".tar.gz"] {
        let is_told = |s: &&str| s.contains(ending) && !s.starts_with("Pick the right file");
        assert!(sections[1..].iter().any(is_told), "docs/guide/install.md: how to start {ending}");
    }
    // As the script for the packages makes it: everything is in "usr".
    let script = include_str!("../../../packaging/linux/package.sh");
    let program = "usr/bin/nexmap";
    assert!(script.contains("$name.tar.gz\" usr\n") && script.contains(program));
    assert!(sections.iter().any(|s| s.contains(".tar.gz -C nexmap\n./nexmap/usr/bin/nexmap\n")));
}

/// What stays apart in rules is said to, and is.
#[test]
fn words_that_stay_apart_in_rules_are_told_as_such() {
    let page = &pages()["rules.md"];
    let line = page.lines().find(|l| l.starts_with("Some words stay apart")).unwrap();
    let pairs = [("workstation", "pc"), ("nvr", "dvr"), ("ids", "ips"), ("website", "web app")];
    for (one, other) in pairs {
        assert!(line.contains(&format!("`{one}` and `{other}`")), "{one} and {other}");
        let rule = |word: &str| make_rule(RuleKind::Count, word, "", 3);
        let mut document = Document::new("Test");
        document.custom_rules.insert(rule(one));
        assert!(find_restated(&document, &rule(one)).is_some());
        assert!(find_restated(&document, &rule(other)).is_none(), "{one} and {other}");
    }
    let mut document = Document::new("Test");
    document.custom_rules.insert(make_rule(RuleKind::Count, "desktop", "", 3));
    let also = page.split_once("a **Desktop** is also ").unwrap().1.split_once(", and an").unwrap().0;
    for word in also.split('`').skip(1).step_by(2) {
        let again = make_rule(RuleKind::Count, word, "", 3);
        assert!(find_restated(&document, &again).is_some(), "a desktop is also a {word}");
    }
}

#[test]
fn the_guide_says_what_helps_most_as_the_app_does() {
    let pages = pages();
    let mut missing = Missing::default();
    let page = "health-and-tests.md";
    for (weight, what) in nexmap_advice::WEIGHTS {
        missing.need(&pages, page, "what counts for how much,", &format!("| {what} | {weight} |"));
    }
    for cost in nexmap_advice::Cost::ALL {
        missing.need(&pages, page, "what a change takes,", &format!("| {} |", cost.label()));
    }
    missing.tell();
}

#[test]
fn the_guide_explains_the_score_as_the_app_does() {
    let pages = pages();
    let mut missing = Missing::default();
    let page = "health-and-tests.md";
    missing.need(&pages, page, "how the score is made,", SCORE_EXPLAINED);
    use nexmap_engine::health::{CONFLICT_COST, FRAGMENTED_COST, SINGLE_POINT_COST};
    for (what, cost) in [
        ("when it fails takes", SINGLE_POINT_COST),
        ("that disagrees takes", CONFLICT_COST),
        ("separate pieces take", FRAGMENTED_COST),
    ] {
        assert!(
            SCORE_EXPLAINED.contains(&format!("{what} {cost}")),
            "The score is explained wrongly: {what}"
        );
    }
    for (key, words) in [
        ("three-tier-app", "scores"),
        ("redundant-office", "**Redundant office**"),
        ("campus", "with one firewall"),
        ("small-office", "with no backups"),
    ] {
        let design = nexmap_plan::templates::build(key).unwrap();
        let score = nexmap_engine::analyze_health(&design).score;
        missing.need(&pages, page, "the score of a ready-made design,", &format!("{words} {score}"));
    }
    missing.tell();
}

// ---------- the pages hold together ----------

/// The part of an address after `#` for a heading, as GitHub makes it.
fn anchor(heading: &str) -> String {
    let heading = heading.replace(['*', '`'], "").to_lowercase();
    let kept = heading.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn headings(page: &str) -> Vec<(usize, String)> {
    let mut code = false;
    let mut found = Vec::new();
    for line in page.lines() {
        if line.starts_with("```") {
            code = !code;
        }
        let level = line.len() - line.trim_start_matches('#').len();
        if !code && level > 0 && line[level..].starts_with(' ') {
            found.push((level, line[level..].trim().to_owned()));
        }
    }
    found
}

/// Where the links of a page lead, with those of its pictures.
fn links(page: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (open, close) in [("](", ')'), ("srcset=\"", '"'), ("src=\"", '"')] {
        found.extend(page.split(open).skip(1).filter_map(|rest| Some(rest.split_once(close)?.0.to_owned())));
    }
    found
}

#[test]
fn the_guide_holds_together() {
    let pages = pages();
    let mut missing = Missing::default();
    let nav: Value = serde_json::from_str(&fs::read_to_string(folder().join("nav.json")).unwrap()).unwrap();
    if nav["version"] != env!("CARGO_PKG_VERSION") {
        missing.0.push(format!(
            "docs/guide/nav.json is for version {}, and this is {}. See docs/RELEASING.md.",
            nav["version"],
            env!("CARGO_PKG_VERSION")
        ));
    }
    let mut listed: BTreeMap<&str, usize> = BTreeMap::new();
    for page in nav["sections"].as_array().unwrap().iter().flat_map(|s| s["pages"].as_array().unwrap()) {
        let file = page["file"].as_str().unwrap();
        *listed.entry(file).or_default() += 1;
        if page["title"].as_str().is_none_or(str::is_empty)
            || page["summary"].as_str().is_none_or(str::is_empty)
        {
            missing.0.push(format!("docs/guide/nav.json gives {file} no title or no summary."));
        }
        if !pages.contains_key(file) {
            missing.0.push(format!("docs/guide/nav.json lists {file}, which is not there."));
        }
    }
    let mut used = BTreeSet::new();
    for (name, page) in &pages {
        if listed.get(name.as_str()) != Some(&1) {
            missing.0.push(format!("docs/guide/{name} has to be in nav.json once."));
        }
        let titles = headings(page);
        if titles.iter().filter(|(level, _)| *level == 1).count() != 1 || !page.starts_with("# ") {
            missing.0.push(format!("docs/guide/{name} has to begin with its one title."));
        }
        let mut anchors = BTreeSet::new();
        for (_, title) in &titles {
            if !anchors.insert(anchor(title)) {
                missing.0.push(format!("docs/guide/{name} has two parts headed \"{title}\"."));
            }
        }
        let words = page
            .split(|c: char| c.is_whitespace() || c == '>')
            .filter(|w| w.starts_with(char::is_alphanumeric))
            .count();
        if !(WORDS.0..=WORDS.1).contains(&words) {
            missing
                .0
                .push(format!("docs/guide/{name} has {words} words. Keep to {} to {}.", WORDS.0, WORDS.1));
        }
        for link in links(page) {
            if link.starts_with("https://") {
                continue;
            }
            let (file, part) = link.split_once('#').unwrap_or((&link, ""));
            if let Some(picture) = file.strip_prefix("images/") {
                used.insert(picture.to_owned());
                if !folder().join(file).is_file() {
                    missing.0.push(format!("docs/guide/{name} shows {file}, which is not there."));
                }
                continue;
            }
            let there = if file.is_empty() { Some(page) } else { pages.get(file) };
            match there {
                None => missing.0.push(format!("docs/guide/{name} links to {link}, which is not there.")),
                Some(there)
                    if !part.is_empty() && !headings(there).iter().any(|(_, t)| anchor(t) == part) =>
                {
                    missing
                        .0
                        .push(format!("docs/guide/{name} links to {link}, and that page has no such part."));
                }
                Some(_) => {}
            }
        }
        // Only what the website understands: pictures in light and dark, and keys.
        let mut code = false;
        for line in page.lines() {
            if line.starts_with("```") {
                code = !code;
            }
            // Code within a line may hold anything.
            let text: String = line.split('`').step_by(2).collect();
            if !code
                && text.contains("<img")
                && !text.split("alt=\"").nth(1).is_some_and(|alt| alt.len() > 20)
            {
                missing.0.push(format!(
                    "docs/guide/{name} has a picture without words for those who cannot see it."
                ));
            }
            for tag in text.split('<').skip(1).filter(|_| !code) {
                let word: String =
                    tag.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect();
                let known = ["picture", "source", "img", "kbd"].contains(&word.as_str());
                if !known && !word.is_empty() {
                    missing
                        .0
                        .push(format!("docs/guide/{name} uses <{word}>, which the website does not show."));
                }
            }
        }
    }
    for entry in fs::read_dir(folder().join("images")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !used.contains(&name) {
            missing.0.push(format!("docs/guide/images/{name} is on no page."));
        }
        let bytes = fs::read(&path).unwrap();
        if bytes.len() as u64 > PICTURE.0 {
            missing.0.push(format!(
                "docs/guide/images/{name} is {} KB. Make it {} KB or less.",
                bytes.len() / 1024,
                PICTURE.0 / 1024
            ));
        }
        match nexmap_picture::read(&bytes) {
            Ok(picture) if picture.width <= PICTURE.1 => {}
            Ok(picture) => missing.0.push(format!(
                "docs/guide/images/{name} is {} pixels wide. Make it {} or less.",
                picture.width, PICTURE.1
            )),
            Err(error) => missing.0.push(format!("docs/guide/images/{name} cannot be read. {error}")),
        }
    }
    missing.tell();
}

#[test]
fn the_guide_is_for_this_version() {
    let version = env!("CARGO_PKG_VERSION");
    let read = |name: &str| fs::read_to_string(folder().join(name)).unwrap();
    assert!(read("nav.json").contains(&format!("\"version\": \"{version}\"")), "docs/guide/nav.json");
    assert!(read("index.md").contains(&format!("for version {version} of")), "docs/guide/index.md");
    assert!(read("install.md").contains(&format!("nexmap-{version}-")), "docs/guide/install.md");
}

/// Tests run on every system, and a Mac has Command where others have Control.
#[test]
fn tests_press_the_keys_of_the_system_they_run_on() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for file in fs::read_dir(tests).unwrap().map(|entry| entry.unwrap().path()) {
        let Ok(text) = fs::read_to_string(&file) else { continue };
        for (i, line) in text.lines().enumerate() {
            let fixed = line.contains("simulate_keystrokes(\"ctrl-") && !line.contains("cfg!");
            assert!(!fixed, "{}:{}: write secondary- instead of ctrl-", file.display(), i + 1);
        }
    }
}
