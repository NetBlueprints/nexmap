//! What is said about a change, and what is said when there is none. Every number comes from the
//! tests of the app: see [`crate::sums::Sums::prove`].

use std::collections::{BTreeSet, HashSet};

use nexmap_engine::{
    analyze_health,
    health::{exits, is_at_provider, is_outside},
    topology::display_name,
};
use nexmap_model::{Device, DeviceType, Id};
use nexmap_plan::{
    blast::{StressTest, Target},
    resilience::{TwinPlan, add_twins, single_points},
};
use nexmap_rack::{Feed, power::RackPower};

use crate::{
    Advice, Change, Cost, Line, Scope, Trouble,
    network::{SMALL, comes_in_pairs, is_home, is_locked, only_providers, takes_two, weak_points},
    power::{says_its_supplies, without_another_feed},
    sums::{Out, Sums, is_theirs, weight},
};

/// "1 device", "3 devices".
fn plural(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// "A", "A and B", "A and 3 others".
pub(crate) fn names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [a, rest @ ..] => format!("{a} and {} others", rest.len()),
    }
}

pub(crate) fn and_alike(note: Option<&str>, others: &[&str]) -> String {
    let same = format!("The same goes for {}.", names(others));
    note.map_or(same.clone(), |note| format!("{note} {same}"))
}

/// What a device is called when there is another of it: "firewall", "switch".
fn kind(device: &Device) -> String {
    match &device.device_type {
        DeviceType::SdwanEdge => "SD-WAN edge".into(),
        DeviceType::WebFirewall => "web firewall".into(),
        DeviceType::AccessPoint => "access point".into(),
        // "NAS" stays as it is.
        known if known.label().chars().all(char::is_uppercase) => known.label().to_owned(),
        known => known.label().to_lowercase(),
    }
}

/// The devices of a line, the one it is for first, then in the order of the drawing.
fn first<'l>(line: &'l Line, one: &'l Id) -> Vec<&'l Id> {
    let own = line.saved.iter().filter(|id| *id == one);
    own.chain(line.saved.iter().filter(|id| *id != one)).collect()
}

/// Writes the title, the sentence and the note of a line that has been tried.
pub(crate) fn tell(sums: &Sums, line: &mut Line) {
    let name = |id: &Id| sums.name(id);
    let device = |id: &Id| sums.document.devices.get(id.as_str());
    let rack = |id: &Id| sums.document.racks.get(id.as_str()).map_or("the rack", |r| r.name.as_str());
    match &line.change {
        Change::Link { from, to, ports, .. } => {
            let beside = |id: &Id| {
                sums.at(id)
                    .zip(sums.at(from))
                    .is_some_and(|(to, from)| sums.edges[from].iter().any(|e| e.to == to))
            };
            line.title = match beside(to) {
                true => format!("A second cable from {} to {}", name(from), name(to)),
                false => format!("A second link from {} to {}", name(from), name(to)),
            };
            line.note = Some(match ports {
                Some((a, b)) => {
                    let port = |at: &nexmap_model::PortRef| {
                        let port = device(&at.device_id).and_then(|d| d.interface(at.iface_id.as_str()));
                        port.map_or("a port", |p| p.name.as_str()).to_owned()
                    };
                    let free = format!(
                        "Free for it: {} on {} and {} on {}.",
                        port(a),
                        name(from),
                        port(b),
                        name(to)
                    );
                    line.note.take().map_or(free.clone(), |takes| format!("{free} {takes}"))
                }
                None => match line.note.take() {
                    Some(note) => note,
                    None => "Check first that both have a free port.".into(),
                },
            });
        }
        Change::Twin(plan) => {
            let own = device(&plan.device);
            let what = own.map_or("device".into(), kind);
            line.title = format!("A second {what} beside {}", name(&plan.device));
            let to: Vec<&str> = plan.neighbours.iter().map(name).collect();
            let mut note = format!("Joined to {}, as {} is.", names(&to), name(&plan.device));
            if own.is_some_and(|d| d.rack_id.is_some()) {
                note += " It is safest in another rack.";
            }
            if let Some(price) = own.and_then(|d| d.price_usd).filter(|p| p.is_finite() && *p > 0.) {
                note += &format!(" {} is down for ${price:.0}.", name(&plan.device));
            }
            if let Some(ports) = line.note.take() {
                note += &format!(" {ports}");
            }
            line.note = Some(note);
        }
        Change::Cords { rack: at, feed, devices } => {
            line.title = match devices.as_slice() {
                [one] => format!("Plug the second supply of {} into feed {feed}", name(one)),
                more => format!(
                    "Plug the second supplies of {} in {} into feed {feed}",
                    plural(more.len(), "device"),
                    rack(at)
                ),
            };
            let power = sums.racks.iter().find(|r| r.rack == *at).map(|r| &r.power);
            if power.is_some_and(|p| !p.strips.is_empty()) {
                let free =
                    if devices.len() == 1 { "There is a free outlet." } else { "There are free outlets." };
                line.note = Some(free.into());
            }
        }
        Change::Supply { feed, device: one, .. } => {
            line.title = format!("A second power supply in {}, on feed {feed}", name(one));
            line.note = Some("It has an empty bay for one.".into());
        }
        Change::Strip { rack: at, feed, devices } => {
            line.title = format!("A power strip on feed {feed} in {}", rack(at));
            line.note = match devices.as_slice() {
                [] => {
                    let power = sums.racks.iter().find(|r| r.rack == *at).map(|r| &r.power);
                    let moved = power.map_or(0, |p| p.could_move(*feed));
                    let instead = match moved {
                        0 => String::new(),
                        n => format!(
                            " Without a new one, {} with one supply can go on feed {}, which has free outlets.",
                            plural(n, "device"),
                            feed.other()
                        ),
                    };
                    Some(format!("The cords for feed {feed} have no outlet yet.{instead}"))
                }
                [one] => Some(format!("The second supply of {} goes in it.", name(one))),
                more => Some(format!("The second supplies of {} go in it.", plural(more.len(), "device"))),
            };
        }
    }
    let mut off = None;
    let (today, then) = match &line.trouble {
        _ if !line.wakes.is_empty() => {
            let who: Vec<&str> = line.wakes.iter().map(name).collect();
            match who.len() {
                1 => (format!("{} has no power", names(&who)), "it is on".to_owned()),
                _ => (format!("{} have no power", names(&who)), "they are on".to_owned()),
            }
        }
        Trouble::Feed(feed) => feed_words(sums, line, *feed),
        trouble => {
            off = off_already(sums, line, trouble);
            cut_words(sums, line, trouble)
        }
    };
    (line.says, line.today) = match off {
        None => (format!("Today {today}. With this, {then}."), format!("{today}.")),
        Some(None) => (
            format!("Not everything has power today. Once it has, {today}. With this, {then}."),
            format!("once everything has power, {today}."),
        ),
        Some(Some(one)) => (
            format!("{one} has no power today. Once it has, {today}. With this, {then}."),
            format!("once {one} has power, {today}."),
        ),
    };
}

/// What fails may be without power today, or all that hangs on it may be cut off by something that
/// is. Then nothing more is lost today, and the line is about the time after. With the name of
/// what has no power, where that is one device.
fn off_already<'a>(sums: &'a Sums, line: &Line, trouble: &Trouble) -> Option<Option<&'a str>> {
    if let Trouble::Device(id) = trouble
        && let Some(id) = sums.unpowered.get(id)
    {
        return Some(Some(sums.name(id)));
    }
    let cut = sums.cut_today();
    if cut.is_empty() || !line.saved.iter().all(|id| cut.contains(id) || sums.unpowered.contains(id)) {
        return None;
    }
    let off: Vec<&str> = sums.unpowered.iter().map(|id| sums.name(id)).collect();
    Some(match off.as_slice() {
        [one] => Some(one),
        _ => None,
    })
}

/// "Today ACC-2 and 13 others lose the internet if CORE-1 fails. With this, they keep it."
fn cut_words(sums: &Sums, line: &Line, trouble: &Trouble) -> (String, String) {
    let (one, many, keep_one, keep_many) = match sums.out {
        Out::Internet => ("loses the internet", "lose the internet", "keeps it", "keep it"),
        Out::Edge => ("loses its way out", "lose their way out", "keeps it", "keep it"),
        Out::Nowhere => ("is cut off", "are cut off", "stays connected", "stay connected"),
    };
    let when = match trouble {
        Trouble::Device(id) => format!("{} fails", sums.name(id)),
        Trouble::Links(ids) => {
            let link = ids.first().and_then(|id| sums.document.links.get(id.as_str()));
            let what = if ids.len() > 1 { "links" } else { "link" };
            let ends = link
                .map_or(["one end", "the other"], |l| [&l.source_id, &l.target_id].map(|id| sums.name(id)));
            let verb = if ids.len() > 1 { "fail" } else { "fails" };
            match &line.change {
                Change::Link { from, to, .. } if link.is_some_and(|l| l.touches(from) && l.touches(to)) => {
                    format!("the one cable to {} is cut", sums.name(to))
                }
                _ => format!("the {what} between {} and {} {verb}", ends[0], ends[1]),
            }
        }
        Trouble::Feed(feed) => format!("feed {feed} fails"),
    };
    // A second device is for all that hang on the first, and so the numbers say it best.
    if matches!(line.change, Change::Twin(_)) {
        let lose = if line.before == 1 { one } else { many };
        let then = match line.after {
            0 => "none does".to_owned(),
            1 => "1 does".to_owned(),
            n => format!("{n} do"),
        };
        return (format!("{} {lose} if {when}", plural(line.before, "device")), then);
    }
    let about = line.change.devices().into_iter().next().unwrap_or_default();
    let saved: Vec<&str> = first(line, &about).into_iter().map(|id| sums.name(id)).collect();
    let (lose, keep) =
        if saved.len() == 1 { (one, format!("it {keep_one}")) } else { (many, format!("they {keep_many}")) };
    (format!("{} {lose} if {when}", names(&saved)), keep)
}

/// "Today File store goes dark if feed A fails. With this, it stays on."
fn feed_words(sums: &Sums, line: &Line, feed: Feed) -> (String, String) {
    let dark: Vec<&str> = line.dark.iter().map(|id| sums.name(id)).collect();
    let still: Vec<&str> = line.still.iter().map(|id| sums.name(id)).collect();
    let cut: Vec<&str> =
        line.saved.iter().filter(|id| !line.dark.contains(id)).map(|id| sums.name(id)).collect();
    let goes = if dark.len() == 1 { "goes" } else { "go" };
    let stay = if dark.len() == 1 { "it stays on" } else { "they stay on" };
    // Power alone does not bring back what hangs on something that is dark. A sentence of its own.
    let because = |who: &str| {
        let (lose, depend) = match (sums.out, still.len()) {
            (Out::Internet, 1) => ("still loses the internet", "it depends"),
            (Out::Internet, _) => ("still lose the internet", "they depend"),
            (Out::Edge, 1) => ("still loses its way out", "it depends"),
            (Out::Edge, _) => ("still lose their way out", "they depend"),
            (Out::Nowhere, 1) => ("is still cut off", "it depends"),
            (Out::Nowhere, _) => ("are still cut off", "they depend"),
        };
        format!("{who} {lose}, because what {depend} on goes dark too")
    };
    if cut.is_empty() {
        let then = match still.len() {
            0 => stay.into(),
            n if n == dark.len() => format!("{stay}. {}", because(if n == 1 { "It" } else { "They" })),
            _ => format!("{stay}. {}", because(&names(&still))),
        };
        return (format!("{} {goes} dark if feed {feed} fails", names(&dark)), then);
    }
    let lose = match (sums.out, cut.len()) {
        (Out::Internet, 1) => "loses the internet with it",
        (Out::Internet, _) => "lose the internet with it",
        (Out::Edge, 1) => "loses its way out with it",
        (Out::Edge, _) => "lose their way out with it",
        (Out::Nowhere, 1) => "is cut off with it",
        (Out::Nowhere, _) => "are cut off with it",
    };
    let today = format!("{} {goes} dark if feed {feed} fails, and {} {lose}", names(&dark), names(&cut));
    let then = match still.is_empty() {
        true => "all of them keep going".into(),
        false => format!("all of them are on. {}", because(&names(&still))),
    };
    (today, then)
}

/// The whole answer, with what is worth knowing beside the lines, or why there are none.
pub(crate) fn advice(sums: &Sums, scope: Scope, lines: Vec<Line>) -> Advice {
    // What the lines are about needs no other word.
    let told = |id: &Id| lines.iter().any(|line| line.wakes.contains(id));
    let mut notes: Vec<String> =
        without_power(sums).into_iter().filter(|_| !sums.unpowered.iter().all(told)).collect();
    if scope == Scope::Racks {
        power_notes(sums, lines.is_empty(), lines.is_empty(), &mut notes);
        return Advice { lines, notes };
    }
    if lines.is_empty() {
        if sums.joined().next().is_none() && !sums.document.racks.is_empty() {
            power_notes(sums, true, true, &mut notes);
            return Advice { lines, notes };
        }
        notes.push(nothing(sums));
        // It is said while there is a list, and is as true after the last line of it.
        let said = |name: &str| notes.iter().any(|note| note.contains(name));
        if sums.joined().next().is_some()
            && !is_home(sums)
            && let Some(name) =
                only_providers(sums).first().map(|p| display_name(p)).filter(|name| !said(name))
        {
            notes.push(format!(
                "All of it still hangs on {name}. A second provider is a contract and nothing to draw."
            ));
        }
        power_notes(sums, false, true, &mut notes);
        return Advice { lines, notes };
    }
    if !lines.iter().any(|l| matches!(l.change, Change::Link { .. } | Change::Twin(_)))
        && let Some(left) = what_hangs(sums)
    {
        notes.push(left);
    }
    let switch =
        |id: &Id| sums.document.devices.get(id.as_str()).is_some_and(|d| d.device_type == DeviceType::Switch);
    if lines.iter().any(|l| matches!(&l.change, Change::Link { from, to, .. } if switch(from) && switch(to)))
    {
        notes.push(
            "A second way between two switches makes a loop. Switches that are managed cope with that, if spanning tree is on."
                .into(),
        );
    }
    if lines.iter().any(|l| l.cost == Cost::Device) && sums.joined().count() <= SMALL {
        notes.push(
            "Most small networks hang on a box or two, and that is fine. A second one is for what must not stop."
                .into(),
        );
    }
    if let Some(provider) = only_providers(sums).first() {
        notes.push(format!(
            "All of it still hangs on {}. A second provider is a contract and nothing to draw, so it is not in the list.",
            display_name(provider)
        ));
        // A modem in the middle of the network takes others with it by itself.
        let boxes = only_providers(sums).into_iter().skip(1);
        let hand_off = |d: &&Device| !is_outside(&d.device_type) && !is_at_provider(&d.device_type);
        if let Some(own) = boxes.filter(hand_off).find(|_| weak_points(sums).is_empty()) {
            let lost = sums.at(&own.id).map_or(0, |i| sums.base.devices[i].devices);
            notes.push(format!(
                "{} still {} on {}, and a second one of those needs a line of its own.",
                plural(lost, "device"),
                if lost == 1 { "hangs" } else { "hang" },
                display_name(own)
            ));
        }
    }
    power_notes(sums, false, false, &mut notes);
    Advice { lines, notes }
}

/// Gear that has no power today, whatever fails, and where to look for an answer.
fn without_power(sums: &Sums) -> Option<String> {
    let none = &sums.unpowered;
    let one = none.iter().next()?;
    let in_racks = || {
        sums.racks.iter().flat_map(|r| {
            let own = none.iter().filter(|id| r.power.cords_of(id).next().is_some());
            own.map(move |id| (&r.power, id))
        })
    };
    let waits = |power: &RackPower, id: &Id| {
        let without = power.cords_of(id).filter(|c| c.plug.is_none());
        without.map(|c| power.coverage(c.feed)).collect::<Vec<_>>()
    };
    // Only where each of its cords waits for a feed that has outlets, and all of them are taken.
    let full = in_racks().all(|(power, id)| {
        let waits = waits(power, id);
        !waits.is_empty() && waits.iter().all(|c| c.outlets > 0 && power.free_outlets(c.feed) == 0)
    });
    let (who, has, them) = match none.len() {
        1 => (sums.name(one).to_owned(), "has", "it"),
        n => (plural(n, "device"), "have", "them"),
    };
    let why = if full { format!(", because no outlet is left for {them}") } else { String::new() };
    // The suggestions in the racks offer a strip under the same condition.
    let offered = in_racks().any(|(power, id)| {
        !power.strips.is_empty() && waits(power, id).iter().any(|c| c.strips == 0 || c.cords > c.outlets)
    });
    let see = if offered { " See Suggestions in the racks." } else { "" };
    Some(format!("{who} {has} no power even now{why}.{see}"))
}

/// What the racks leave open. `alone` is where nothing else is asked about, and `last` where
/// there is no line.
fn power_notes(sums: &Sums, alone: bool, last: bool, notes: &mut Vec<String>) {
    let lost: std::collections::BTreeSet<&Id> = sums.feeds.iter().flat_map(|f| &f.dark).collect();
    // Without a strip nobody knows what a feed carries, so nothing is said to be well there.
    let open: Vec<&Id> = sums.racks.iter().filter(|r| r.power.is_open()).map(|r| &r.rack).collect();
    let waits = without_another_feed(sums);
    // Where gear waits for a second feed, the words about that ask for the strips too.
    if alone && !open.is_empty() && (waits == 0 || !last) {
        let (whose, there) = match open.as_slice() {
            [one] => {
                let rack = sums.document.racks.get(one.as_str());
                let name = rack.map_or("The rack", |r| r.name.as_str());
                (format!("{name} has"), "it")
            }
            more => (format!("{} racks have", more.len()), "each"),
        };
        let more = if lost.is_empty() { "" } else { "else " };
        notes.push(format!(
            "{whose} no power strip yet, so nobody can say what {more}goes dark there when a feed fails. Add one to {there} first."
        ));
    }
    if lost.is_empty() {
        if alone {
            let rest = sums.racks.iter().filter(|r| !r.power.is_open());
            let need: usize = rest.map(|r| r.power.powered()).sum();
            let words = match sums.unpowered.len() {
                _ if need == 0 && !open.is_empty() => return,
                0 if need == 0 => "There is nothing here yet that needs power.",
                0 if !open.is_empty() => "Nothing goes dark in the other racks, whichever feed fails.",
                0 => "Nothing goes dark here, whichever feed fails. There is nothing to add.",
                none if none == need => return,
                _ => "Whatever else has power stays on, whichever feed fails.",
            };
            notes.push(words.into());
        }
        return;
    }
    let silent: Vec<&Device> = lost
        .iter()
        .filter_map(|id| sums.document.devices.get(id.as_str()))
        .filter(|d| !says_its_supplies(d))
        .collect();
    // A transfer switch with one input helps nobody until the other is in, and that is no new part.
    let of = |full: bool| -> Vec<&str> {
        let all = sums.racks.iter().flat_map(|r| {
            let one = r.power.inputs.iter().filter(|(_, (_, on))| on[0] != on[1]);
            one.filter(move |(id, _)| r.power.waits_on(id).is_empty() != full)
        });
        all.map(|(_, (name, _))| name.as_str()).collect()
    };
    let (halves, full) = (of(false), of(true));
    if waits > 0 && last {
        // Nothing is promised of a feed that nobody has drawn.
        let (goes, their) = if lost.len() == 1 { ("goes", "its") } else { ("go", "their") };
        notes.push(format!(
            "{} {goes} dark if {their} feed fails. {waits} of them {} or could have two power supplies, but nothing there says that there is a second feed. If there is one, draw a power strip on each.",
            plural(lost.len(), "device"),
            if waits == 1 { "has" } else { "have" },
        ));
    } else if alone {
        let (goes, their) = if lost.len() == 1 { ("goes", "its") } else { ("go", "their") };
        // Something helps while there is gear without power: an outlet for it.
        let none = match silent.is_empty() {
            _ if !sums.unpowered.is_empty() || !halves.is_empty() => "",
            true => ", and no single change helps that",
            false => ", and by what is drawn no single change helps that",
        };
        notes.push(format!(
            "{} {goes} dark if {their} feed fails{none}. Only gear with two power supplies, or in a transfer switch, stays on.",
            plural(lost.len(), "device")
        ));
    }
    match halves.as_slice() {
        [] => {}
        [one] => notes.push(format!(
            "{one} has only one input in use. Plug the second one into the other feed, and what hangs on it stays on."
        )),
        more => notes.push(format!(
            "{} transfer switches have only one input in use. Plug the second one into the other feed, and what hangs on them stays on.",
            more.len()
        )),
    }
    if !full.is_empty() {
        let (has, its) = if full.len() == 1 { ("has", "its") } else { ("have", "their") };
        let them: Vec<&str> = full;
        notes.push(format!("{} {has} no free outlet for {its} second input.", names(&them)));
    }
    match silent.as_slice() {
        [] => {}
        [one] => notes.push(format!(
            "{} does not say how many power supplies it has. If it has two, choose A and B under Power.",
            display_name(one)
        )),
        more => notes.push(format!(
            "{} do not say how many power supplies there are. If one of them has two, choose A and B under Power.",
            plural(more.len(), "device")
        )),
    }
}

/// Why nothing would help, in a sentence.
fn nothing(sums: &Sums) -> String {
    if sums.joined().next().is_none() {
        return "Nothing is connected yet, so nothing hangs on anything.".into();
    }
    let unpowered = !sums.unpowered.is_empty();
    if is_home(sums) {
        let none = if unpowered { "" } else { "Nothing needs adding. " };
        // A modem is the provider's, and is named where nothing else is there once.
        let theirs = || single_points(sums.document).first().and_then(|weak| sums.at(&weak.device));
        return match weak_points(sums).first().copied().or_else(theirs) {
            Some(weak) => format!(
                "{none}That so much hangs on {} is normal at home, and a second one rarely pays.",
                display_name(sums.devices[weak])
            ),
            None => format!("{none}One router is normal at home, and a second one rarely pays."),
        };
    }
    // Where the power could still be better, by what nobody has drawn, that is said as well.
    let open = unpowered || without_another_feed(sums) > 0;
    let none_single = if open { "Nothing more stands out." } else { "Nothing single would make this safer." };
    if let Some(left) = what_hangs(sums) {
        return format!("{none_single} {left}");
    }
    // Both the provider and its box, where each of them is there once.
    let theirs = only_providers(sums);
    if !theirs.is_empty() {
        let only = format!(
            "Only {} {} there once, and a second provider is a contract and nothing to draw.",
            theirs.iter().map(|d| display_name(d)).collect::<Vec<_>>().join(" and "),
            if theirs.len() == 1 { "is" } else { "are" }
        );
        return match unbacked(sums, true) {
            Some(left) => format!("Nothing more stands out. {only} {left}"),
            None => format!("{none_single} {only}"),
        };
    }
    // Where no way out is drawn, a cloud can be what all of it goes through.
    let most = sums.base.devices.iter().enumerate().rev().max_by_key(|(_, loss)| loss.weight);
    if let Some((hub, loss)) = most.filter(|(_, loss)| loss.devices > 0) {
        return format!(
            "{none_single} {} still {} on {}.",
            plural(loss.devices, "device"),
            if loss.devices == 1 { "hangs" } else { "hang" },
            display_name(sums.devices[hub])
        );
    }
    // Health's own word for it: a router is a way out itself, so it is not lost with the
    // firewall behind it, and only its link says that it is parted from the rest.
    let keep = match sums.out {
        Out::Nowhere => "the others stay connected",
        _ => "the others keep their way out",
    };
    match unbacked(sums, false) {
        Some(left) => format!("Nothing more stands out. Whatever single device fails, {keep}. {left}"),
        None => {
            let none = if open { "Nothing more stands out." } else { "Nothing would make this safer." };
            format!("{none} Whatever single device or link fails, {keep}.")
        }
    }
}

/// The links that Health counts as without a backup: the one that parts the most, by name, and
/// how many more there are. `ours` leaves out those between a provider and its box.
fn unbacked(sums: &Sums, ours: bool) -> Option<String> {
    let critical: HashSet<Id> = analyze_health(sums.document).critical_links.into_iter().collect();
    if critical.is_empty() {
        return None;
    }
    let count = sums.devices.len();
    let weights: Vec<usize> = sums.devices.iter().map(|d| weight(&d.device_type)).collect();
    let mut leads = vec![false; count];
    exits(&sums.devices, &sums.edges).into_iter().for_each(|i| leads[i] = true);

    // Each part as a tree. A link without a backup is always in it, and parts what is beyond it.
    let (mut order, mut up) = (Vec::with_capacity(count), vec![None; count]);
    let mut root = vec![usize::MAX; count];
    for start in 0..count {
        if root[start] != usize::MAX {
            continue;
        }
        root[start] = start;
        let mut next = order.len();
        order.push(start);
        while let Some(&at) = order.get(next) {
            next += 1;
            for edge in &sums.edges[at] {
                if root[edge.to] == usize::MAX {
                    root[edge.to] = start;
                    up[edge.to] = Some((at, edge.link));
                    order.push(edge.to);
                }
            }
        }
    }
    // What each device weighs with all that is beyond it, how many that are, and how many of
    // them lead out.
    let mut beyond: Vec<[usize; 3]> = (0..count).map(|i| [weights[i], 1, usize::from(leads[i])]).collect();
    for &at in order.iter().rev() {
        if let Some((to, _)) = up[at] {
            let own = beyond[at];
            beyond[to].iter_mut().zip(own).for_each(|(all, more)| *all += more);
        }
    }
    let theirs = |i: usize| is_theirs(&sums.devices[i].device_type);
    let mut found = Vec::new();
    for far in 0..count {
        let Some((near, link)) = up[far] else { continue };
        if !critical.contains(&sums.links[link].id) || (ours && theirs(far) && theirs(near)) {
            continue;
        }
        let own = beyond[far];
        let all = beyond[root[far]];
        let rest = [all[0] - own[0], all[1] - own[1], all[2] - own[2]];
        // Cut off is the side without a way out, or else the smaller one.
        let swap = match (own[2] > 0, rest[2] > 0) {
            (true, false) => true,
            (false, true) => false,
            _ => (rest[1], rest[0]) < (own[1], own[0]),
        };
        let (cut, kept, lost) = if swap { (near, far, rest) } else { (far, near, own) };
        found.push(((lost[0], lost[1], std::cmp::Reverse(link)), cut, kept));
    }
    let &(_, cut, kept) = found.iter().max_by_key(|(most, ..)| *most)?;
    // Who that is: the one at the link first, then in the order of the document.
    let mut off = vec![false; count];
    let mut stack = vec![cut];
    while let Some(at) = stack.pop() {
        if !std::mem::replace(&mut off[at], true) {
            stack.extend(
                sums.edges[at].iter().map(|e| e.to).filter(|&to| !off[to] && (at, to) != (cut, kept)),
            );
        }
    }
    let name = |i: usize| display_name(sums.devices[i]);
    let others = (0..count).filter(|&i| off[i] && i != cut);
    let parted: Vec<&str> = std::iter::once(cut).chain(others).map(name).collect();
    let mut says = format!(
        "The link between {} and {} has no backup, though: if it fails, {} {} cut off from the rest.",
        name(kept),
        name(cut),
        names(&parted),
        if parted.len() == 1 { "is" } else { "are" }
    );
    match found.len() - 1 {
        0 => {}
        1 => says.push_str(" 1 other link has no backup either."),
        n => says.push_str(&format!(" {n} other links have no backup either.")),
    }
    Some(says)
}

/// What still hangs on the device that most hangs on, and why no single change keeps it.
/// `None` when nothing hangs on one device.
fn what_hangs(sums: &Sums) -> Option<String> {
    let weak = *weak_points(sums).first()?;
    let own = sums.devices[weak];
    let (name, what) = (display_name(own), kind(own));
    let lost = sums.lost(&Trouble::Device(own.id.clone()));
    // In the order of the document, so that it is always the same.
    let cut: Vec<&Device> = sums.devices.iter().copied().filter(|d| lost.contains(&d.id)).collect();
    let all = names(&cut.iter().map(|d| display_name(d)).collect::<Vec<_>>());
    let hang = if cut.len() == 1 { "hangs" } else { "hang" };
    let (it, has) = if cut.len() == 1 { ("It", "has") } else { ("Each of them", "has") };
    let twice = |i: &usize| takes_two(&sums.devices[*i].device_type);
    let beside: BTreeSet<usize> = sums.edges[weak].iter().map(|e| e.to).collect();
    let direct: Vec<usize> = beside.iter().copied().filter(|&i| lost.contains(&sums.devices[i].id)).collect();
    let why = if !cut.iter().any(|d| takes_two(&d.device_type)) {
        format!("{it} {has} one cable by nature.")
    } else if is_locked(sums, weak) {
        format!("{name} is on a layer that is locked, so nothing is added beside it.")
    } else if !comes_in_pairs(&own.device_type) {
        format!("A second {what} does not take over from {name} by a cable alone.")
    } else if !direct.iter().any(twice) {
        let through: Vec<&str> = direct.iter().map(|&i| display_name(sums.devices[i])).collect();
        let has = if through.len() == 1 { "has" } else { "have" };
        format!("The way there goes through {}, which {has} one cable by nature.", names(&through))
    } else {
        // What a second one would keep, by the test that people have in the app.
        let neighbours = beside.iter().filter(|i| twice(i) || is_theirs(&sums.devices[**i].device_type));
        let neighbours = neighbours.map(|&i| sums.devices[i].id.clone()).collect();
        let mut with = sums.document.clone();
        add_twins(&mut with, &[TwinPlan { device: own.id.clone(), neighbours }]);
        let left = StressTest::new(&with).fail([&own.id], &Target::AnyExit).isolated;
        match cut.iter().filter(|d| !left.contains(&d.id)).count() {
            0 => format!("A second {what} beside it would keep none of them."),
            kept if kept < cut.len() => format!("A second {what} beside it would keep only {kept} of them."),
            _ => format!(
                "A second {what} beside it would keep them, but something else would get worse, or a rule that holds today would be broken."
            ),
        }
    };
    Some(format!("{all} still {hang} on {name}. {why}"))
}
