//! How well a design copes with failures.
//!
//! The report is linear in devices and links. Path redundancy between two
//! devices costs more, so it is a separate question.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use nexmap_model::{CableKind, Device, DeviceType, Document, Id, LinkMode, PortRef};

use crate::{
    fit::connector,
    graph::{Edge, Graph},
    issue::{Code, Issue},
    topology::{carries_power, display_name},
};

#[derive(Clone, Debug, PartialEq)]
pub struct HealthReport {
    pub issues: Vec<Issue>,
    /// Topology soundness, 0 to 100.
    pub score: u8,
    /// Devices whose loss cuts others off, worst first: those of [`single_points`].
    pub single_points: Vec<Id>,
    /// Links whose loss alone would split the network.
    pub critical_links: Vec<Id>,
    /// Links that disagree with others in their port-channel.
    pub conflicting_links: Vec<Id>,
    /// Separate pieces of the network, not counting unlinked devices.
    pub segments: usize,
    /// Some links were guessed from a scan, so read the rest with care.
    pub scan_derived: bool,
    /// What the numbers take for granted, a sentence each: see [`taken_for_granted`].
    pub granted: Vec<String>,
    /// What is not written down and could be taken along by a device, a sentence each.
    pub open: Vec<String>,
    /// So much of it that a high score would be too much to say.
    pub not_known: bool,
}

/// What a single point of failure takes off the score when it cuts everything else off.
/// One that cuts off less takes that much less, so an access switch with two desks on it
/// does not weigh as much as the only firewall.
pub const SINGLE_POINT_COST: usize = 25;
/// What each port channel whose links disagree takes off.
pub const CONFLICT_COST: usize = 5;
/// What being in separate pieces takes off.
pub const FRAGMENTED_COST: usize = 10;

/// Scores the design and lists the risks that lower the score.
pub fn analyze_health(document: &Document) -> HealthReport {
    let graph = Graph::new(document);
    let devices = graph.devices();
    let bridges = find_cuts(graph.all_edges(), EACH, 0..devices.len()).bridges();

    let mut issues = Vec::new();
    let points = single_points_in(&graph);
    // The racks may join what the drawing does not, and the number goes by the drawing alone.
    let as_drawn =
        if !points.is_empty() && has_more_in_racks(document) { ", as drawn on the diagram" } else { "" };
    for point in &points {
        let name = graph.position(point.device.as_str()).map_or("A device", |i| display_name(devices[i]));
        let others = match point.isolates {
            1 => "1 device".to_owned(),
            n => format!("{n} devices"),
        };
        let theirs = more_at_a_provider(point.theirs);
        let message =
            format!("{name} is a single point of failure. Losing it cuts off {others}{as_drawn}.{theirs}");
        issues.push(Issue::new(Code::SinglePointOfFailure, message, [&point.device]));
    }

    let components = graph.components();
    let segments = (0..devices.len())
        .filter(|&i| !graph.edges(i).is_empty())
        .map(|i| components[i])
        .collect::<HashSet<_>>();
    let segments = segments.len();
    if segments > 1 {
        let message = format!("The network is in {segments} separate pieces with no path between them.");
        issues.push(Issue::new(Code::Fragmented, message, []));
    }

    let is_theirs = |kind| is_outside(kind) || is_at_provider(kind);
    let yours = |&i: &usize| !graph.edges(i).is_empty() && !is_theirs(&devices[i].device_type);
    let others = (0..devices.len()).filter(yours).count().saturating_sub(1).max(1);
    let cut_off = points.iter().fold(0usize, |sum, p| sum.saturating_add(p.isolates.min(others)));
    let lost = cut_off.saturating_mul(SINGLE_POINT_COST).div_ceil(others);
    let conflicts = conflicting_bundles(document);
    let score = 100usize
        .saturating_sub(lost)
        .saturating_sub(conflicts.len().saturating_mul(CONFLICT_COST))
        .saturating_sub(if segments > 1 { FRAGMENTED_COST } else { 0 });
    let conflicting_links = conflicts.iter().flat_map(|issue| issue.objects.clone()).collect();
    issues.extend(conflicts);

    let guessed: Vec<_> = document.links.iter().filter(|l| l.inferred == Some(true)).map(|l| &l.id).collect();
    let scan_derived = !guessed.is_empty();
    if scan_derived {
        let message = "Some links were guessed from a scan, not confirmed by cabling. Failures and redundancy may look different in reality.";
        issues.push(Issue::new(Code::ScanDerived, message, guessed));
    }

    HealthReport {
        issues,
        score: score as u8,
        single_points: points.into_iter().map(|p| p.device).collect(),
        critical_links: bridges.iter().map(|&link| graph.links()[link].id.clone()).collect(),
        conflicting_links,
        segments,
        scan_derived,
        granted: granted_in(devices, graph.all_edges()),
        open: Vec::new(),
        not_known: false,
    }
}

/// What is said where an answer counts on a way to the internet of which the line is not drawn, by
/// the names of the boxes: see [`own_ways`].
pub fn undrawn_lines(names: &[&str]) -> Option<String> {
    let (last, all) = names.split_last()?;
    Some(match (all.len(), all) {
        (0, _) => format!("The line behind {last} is not drawn. NexMap takes it that it works."),
        (1..=3, _) => {
            let all = all.join(", ");
            format!("The lines behind {all} and {last} are not drawn. NexMap takes it that they work.")
        }
        (n, all) => {
            let (all, more) = (all[..3].join(", "), n - 2);
            format!("The lines behind {all} and {more} more are not drawn. NexMap takes it that they work.")
        }
    })
}

/// What is said where an answer counts somebody as reached over a VPN.
pub const OVER_A_VPN: &str = "Sites are joined by a VPN here. NexMap takes it that the VPN still works. \
    A VPN needs the internet line at both ends, so check the site whose line failed.";

/// What every number about failures in a design takes for granted, a sentence each: lines that are
/// not drawn, and VPNs. To be said once beside a list of them.
pub fn taken_for_granted(document: &Document) -> Vec<String> {
    let graph = Graph::new(document);
    granted_in(graph.devices(), graph.all_edges())
}

fn granted_in(devices: &[&Device], edges: &[Vec<Edge>]) -> Vec<String> {
    let names: Vec<&str> = own_ways(devices, edges).into_iter().map(|i| display_name(devices[i])).collect();
    // Where nothing leads out, nothing is said to be reached from anywhere.
    let is_vpn = edges.iter().flatten().any(|e| e.tunnel) && {
        let mut seen = vec![false; devices.len()];
        let mut stack = exits(devices, edges);
        let mut found = false;
        while let Some(at) = stack.pop() {
            if !std::mem::replace(&mut seen[at], true) {
                found |= edges[at].iter().any(|e| e.tunnel);
                stack.extend(edges[at].iter().map(|e| e.to).filter(|&to| !seen[to]));
            }
        }
        found
    };
    undrawn_lines(&names).into_iter().chain(is_vpn.then(|| OVER_A_VPN.to_owned())).collect()
}

/// Whether a cable in the racks joins two devices that no link joins, also over patch panels.
fn has_more_in_racks(document: &Document) -> bool {
    let port = |end: &PortRef| {
        let device = document.devices.get(end.device_id.as_str())?;
        Some((device, device.interface(end.iface_id.as_str())?))
    };
    let panel =
        |id: &Id| document.devices.get(id.as_str()).is_some_and(|d| d.device_type == DeviceType::PatchPanel);
    let is_panel = |end: &PortRef| port(end).is_some() && panel(&end.device_id);
    let gives_power = |end: &PortRef| port(end).is_some_and(|(d, p)| connector(d, p).is_power());
    let mut beside: HashMap<&PortRef, Vec<&PortRef>> = HashMap::new();
    for cable in document.rack_cables.iter() {
        if cable.kind == Some(CableKind::Console) || gives_power(&cable.a_end) || gives_power(&cable.b_end) {
            continue;
        }
        beside.entry(&cable.a_end).or_default().push(&cable.b_end);
        beside.entry(&cable.b_end).or_default().push(&cable.a_end);
    }
    let links = || document.links.iter().filter(|l| !carries_power(l));
    // The last stretch behind a panel is often a link of the diagram, to an outlet in a room.
    let mut behind: HashMap<PortRef, Vec<&Id>> = HashMap::new();
    let mut at_panel: HashMap<&Id, Vec<&Id>> = HashMap::new();
    for link in links() {
        let (source, target) =
            ((&link.source_id, &link.source_iface_id), (&link.target_id, &link.target_iface_id));
        for ((id, port), (other, _)) in [(source, target), (target, source)] {
            if panel(id) {
                at_panel.entry(id).or_default().push(other);
                if let Some(iface_id) = port.clone().filter(|_| !panel(other)) {
                    behind.entry(PortRef { device_id: id.clone(), iface_id }).or_default().push(other);
                }
            }
        }
    }
    // Whether the drawing itself leads from a panel to a device, over panels alone.
    let leads_to = |from: &Id, to: &Id| {
        let (mut seen, mut next) = (HashSet::from([from.clone()]), vec![from.clone()]);
        while let Some(at) = next.pop() {
            if at == *to {
                return true;
            }
            next.extend(
                at_panel
                    .get(&at)
                    .into_iter()
                    .flatten()
                    .map(|i| (*i).clone())
                    .filter(|i| seen.insert(i.clone())),
            );
        }
        false
    };
    // Where a run that starts at a port comes out. A panel hands it on to its other face.
    let ends = |from: &PortRef| -> Vec<Id> {
        let (mut seen, mut next, mut out) = (HashSet::from([from.clone()]), vec![from.clone()], Vec::new());
        while let Some(at) = next.pop() {
            let linked = behind.get(&at).filter(|_| !leads_to(&at.device_id, &from.device_id));
            out.extend(linked.into_iter().flatten().map(|to| (*to).clone()));
            let face = port(&at).filter(|_| is_panel(&at)).and_then(|(_, p)| p.through_to.clone());
            let face = face.map(|iface_id| PortRef { device_id: at.device_id.clone(), iface_id });
            for to in beside.get(&at).into_iter().flatten().map(|to| (*to).clone()).chain(face) {
                if !is_panel(&to) {
                    out.push(to.device_id);
                } else if seen.insert(to.clone()) {
                    next.push(to);
                }
            }
        }
        out
    };
    let pair = |a: &Id, b: &Id| if a < b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
    let drawn: HashSet<(Id, Id)> = links().map(|l| pair(&l.source_id, &l.target_id)).collect();
    let starts = beside.keys().filter(|p| !is_panel(p));
    starts.into_iter().any(|from| {
        ends(from).iter().any(|to| *to != from.device_id && !drawn.contains(&pair(to, &from.device_id)))
    })
}

/// What is said beside a number of devices that lost their path, for those at a provider that did too.
pub fn more_at_a_provider(theirs: usize) -> String {
    match theirs {
        0 => String::new(),
        1 => " 1 more at a provider is not counted.".into(),
        n => format!(" {n} more at a provider are not counted."),
    }
}

/// Links of one port-channel must agree on VLANs and mode, or the bundle does
/// not come up. Links side by side without one may well differ on purpose.
fn conflicting_bundles(document: &Document) -> Vec<Issue> {
    let mut bundles: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for link in document.links.iter() {
        let Some(name) = link.lacp.as_deref().map(str::trim).filter(|name| !name.is_empty()) else {
            continue;
        };
        if link.source_id == link.target_id {
            continue;
        }
        let (a, b) = (&link.source_id, &link.target_id);
        bundles.entry((a.min(b), a.max(b), name.to_lowercase())).or_default().push(link);
    }
    let mut issues = Vec::new();
    for links in bundles.into_values().filter(|links| links.len() > 1) {
        let vlans: HashSet<String> = links
            .iter()
            .filter_map(|l| l.vlan.as_deref())
            .map(|v| v.split_whitespace().collect::<String>())
            .filter(|v| !v.is_empty())
            .collect();
        let modes: HashSet<&LinkMode> = links.iter().filter_map(|l| l.mode.as_ref()).collect();
        let subject = match (vlans.len() > 1, modes.len() > 1) {
            (true, _) => "which VLANs they carry",
            (_, true) => "access or trunk mode",
            _ => continue,
        };
        let name = links[0].lacp.as_deref().unwrap_or_default().trim();
        let message = format!("The links in port-channel {name} disagree on {subject}.");
        issues.push(Issue::new(Code::ConflictingParallelLinks, message, links.iter().map(|l| &l.id)));
    }
    issues
}

/// A device others depend on to reach the way out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SinglePoint {
    pub device: Id,
    /// How many other devices lose the network with it.
    pub isolates: usize,
    /// How many at a provider lose it too. They run on there and are not counted.
    pub theirs: usize,
}

/// Devices whose failure cuts others off, worst first. The one meaning of a single point
/// of failure: the score, the rule, the stress test and planned backups all go by it.
///
/// Cut off is losing every way out, so a provider beyond the edge is not cut off by losing
/// the edge. In a design that draws no way out, it is losing the larger part of the network, or
/// what all of it went through: a router with a till, a printer and a camera on it takes all
/// three with it, and also an access point with its phone.
///
/// What stands at a provider runs on whatever fails here, so it is never counted as cut off:
/// see [`is_at_provider`].
/// Providers and clouds are not listed: see [`is_outside`].
pub fn single_points(document: &Document) -> Vec<SinglePoint> {
    single_points_in(&Graph::new(document))
}

pub(crate) fn single_points_in(graph: &Graph) -> Vec<SinglePoint> {
    let lost = losses(graph.devices(), graph.all_edges().to_vec(), &[]).devices;
    let mut points: Vec<_> = graph
        .devices()
        .iter()
        .zip(lost)
        .filter(|(device, loss)| loss.devices > 0 && !is_outside(&device.device_type))
        .map(|(device, loss)| SinglePoint {
            device: device.id.clone(),
            isolates: loss.devices,
            theirs: loss.theirs,
        })
        .collect();
    // Equals go by their names, "SW-2" before "SW-10": an id says nothing to anybody, and is
    // another one in every copy.
    let name = |id: &Id| {
        let name = graph.position(id.as_str()).map_or("", |i| display_name(graph.devices()[i]));
        (name.chars().count(), name)
    };
    points.sort_by(|a, b| {
        let by_name = || name(&a.device).cmp(&name(&b.device));
        b.isolates.cmp(&a.isolates).then_with(by_name).then_with(|| a.device.cmp(&b.device))
    });
    points
}

/// Whether a device stands for something outside the design, such as a provider. A second
/// one is a decision and not a drawing fix, so it is never a single point of failure here.
/// The stress test can still fail it.
pub fn is_outside(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(kind, Isp | Cloud | Vpc | CloudSubnet | Cdn)
}

/// Whether a kind of device only ever stands for something at a provider: it runs there, on power and
/// lines that are none of ours. A VPN gateway, a cluster or an object store can be one's own.
pub fn is_at_provider(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Cloud
            | Vpc
            | CloudSubnet
            | InternetGateway
            | NatGateway
            | RouteTable
            | SecurityGroup
            | ManagedDb
            | Serverless
            | Cdn
    )
}

/// How many single points of failure there would be with one device gone.
pub(crate) fn weak_points_without(graph: &Graph, gone: usize) -> usize {
    let mut edges = graph.all_edges().to_vec();
    if let Some(own) = edges.get_mut(gone) {
        for edge in std::mem::take(own) {
            edges[edge.to].retain(|e| e.to != gone);
        }
    }
    let outside = |i: usize| is_outside(&graph.devices()[i].device_type);
    let lost = losses(graph.devices(), edges, &[]).devices;
    lost.into_iter().enumerate().filter(|&(i, loss)| loss.devices > 0 && !outside(i)).count()
}

/// What is cut off when one thing fails: how many devices, and what they weigh together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loss {
    pub devices: usize,
    pub weight: usize,
    /// What is at a provider and loses its path too. The other two leave it out.
    pub theirs: usize,
}

/// What every single failure of a device or a link cuts off, worked out in one go.
#[derive(Clone, Debug, Default)]
pub struct Losses {
    /// In the order of the devices. What fails itself is not counted.
    pub devices: Vec<Loss>,
    /// Those of the links whose loss cuts something off, by [`Edge::link`].
    pub links: Vec<(usize, Loss)>,
}

/// What each device and each link cuts off when it fails, in the sense of [`single_points`].
/// `weights` says what each device counts for, and is empty when they count alike. What stands at a
/// provider counts for nothing.
///
/// Two links side by side are each other's backup, so whoever sees a port channel as one
/// thing gives it one edge.
pub fn losses(devices: &[&Device], mut edges: Vec<Vec<Edge>>, weights: &[usize]) -> Losses {
    let mut exits = exits(devices, &edges);
    let (root, drawn) = (devices.len(), !exits.is_empty());
    // A way of its own at the other end of a VPN helps nobody here. Then it takes a second look.
    let own = own_ways(devices, &edges);
    let is_mixed = !own.is_empty() && edges.iter().flatten().any(|e| e.tunnel);
    if is_mixed {
        exits.retain(|i| !own.contains(i));
    }
    let mixed = is_mixed.then(|| (edges.clone(), exits.clone(), own));
    let real = edges.iter().flatten().map(|e| e.link + 1).max().unwrap_or(0);
    // Joining every exit to one extra root turns "cut off from all exits" into
    // the ordinary cut-vertex question.
    edges.push(Vec::with_capacity(exits.len()));
    for (i, exit) in exits.into_iter().enumerate() {
        let link = real + i;
        edges[root].push(Edge { to: exit, link, tunnel: false });
        edges[exit].push(Edge { to: root, link, tunnel: false });
    }
    let size = |i: usize| match devices.get(i) {
        Some(device) if is_at_provider(&device.device_type) => Size { all: 1, ..Size::default() },
        _ => Size { all: 1, devices: 1, weight: weights.get(i).copied().unwrap_or(1) },
    };
    let cuts = find_cuts(&edges, size, std::iter::once(root).chain(0..root));
    // What nobody else can take is found by the lines alone. Of the rest, who still gets out by a way of
    // its own is looked up.
    let again = |loss: Loss, gone: Option<usize>, cut: Option<usize>| -> Loss {
        let Some((edges, lines, own)) = &mixed else { return loss };
        if loss == Loss::default() {
            return loss;
        }
        let walk = |from: &[usize], tunnels: bool| {
            let mut seen = vec![false; root];
            let mut stack: Vec<usize> = from.iter().copied().filter(|i| Some(*i) != gone).collect();
            while let Some(at) = stack.pop() {
                if !std::mem::replace(&mut seen[at], true) {
                    let on = edges[at].iter().filter(|e| (tunnels || !e.tunnel) && Some(e.link) != cut);
                    stack.extend(on.map(|e| e.to).filter(|&to| !seen[to] && Some(to) != gone));
                }
            }
            seen
        };
        let (line, way) = (walk(lines, true), walk(own, false));
        let lost = |i: &usize| Some(*i) != gone && !line[*i] && !way[*i] && cuts.start[*i] == root;
        let mut all = Size::default();
        (0..root).filter(lost).for_each(|i| all += size(i));
        all.loss()
    };
    let of = |i: usize| match drawn {
        true if cuts.start[i] == root => again(cuts.isolates[i].loss(), Some(i), None),
        // This part had no way out to begin with.
        true => Loss::default(),
        false => cuts.breaks_off[i].loss(),
    };
    let links = cuts.parted.iter().filter(|cut| cut.link < real).filter_map(|cut| match drawn {
        true => (cuts.start[cut.beyond] == root)
            .then(|| (cut.link, again(cut.isolates.loss(), None, Some(cut.link)))),
        false => Some((cut.link, cut.breaks_off.loss())),
    });
    Losses { devices: (0..root).map(of).collect(), links: links.collect() }
}

/// Where a design meets the outside world: the devices a way out leads to.
///
/// In a part that draws its line to the internet that counts: a firewall behind a dead provider gets
/// nobody out, and a modem or an ONT is gear like any other, whose own line would have to be drawn. The
/// line is the provider, or a carrier's cloud where the part has none. Beside it only [`own_ways`]
/// lead out. In a part without a line it is what hands off to one, such as a modem, and failing that
/// every device at the edge, such as a router or firewall. Only where there is none of these is it a
/// load balancer, the way in to an application drawn on its own. Beside a firewall it stands in
/// the middle, and leads nobody out. A part with none of all these has no exit.
pub fn exits(devices: &[&Device], edges: &[Vec<Edge>]) -> Vec<usize> {
    use DeviceType::*;
    let kind = |i: usize| &devices[i].device_type;
    let linked: Vec<usize> = (0..devices.len()).filter(|&i| !edges[i].is_empty()).collect();
    let of =
        |wanted: &dyn Fn(usize) -> bool| linked.iter().copied().filter(|&i| wanted(i)).collect::<Vec<_>>();
    // Handing off to a drawn provider makes it part of the way out, not an exit.
    let is_gateway = |i: usize| *kind(i) == InternetGateway && !edges[i].iter().any(|e| *kind(e.to) == Isp);
    let lines = of(&|i| *kind(i) == Isp || is_gateway(i));
    let clouds = of(&|i| *kind(i) == Cloud);
    let hand_off = of(&|i| matches!(kind(i), Modem | Ont | SatelliteTerminal));
    let edge = of(&|i| {
        matches!(
            kind(i),
            InternetGateway | NatGateway | VpnGateway | Router | SdwanEdge | CellularRouter | Firewall
        )
    });
    let balancers = of(&|i| *kind(i) == LoadBalancer);
    let mut settled = vec![false; devices.len()];
    let mut exits = Vec::new();
    for found in [lines, clouds, hand_off, edge, balancers] {
        let found: Vec<usize> = found.into_iter().filter(|&i| !settled[i]).collect();
        let mut stack = found.clone();
        exits.extend(found);
        while let Some(at) = stack.pop() {
            if !std::mem::replace(&mut settled[at], true) {
                stack.extend(edges[at].iter().map(|e| e.to).filter(|&to| !settled[to]));
            }
        }
    }
    exits.extend(own_ways(devices, edges));
    exits
}

/// Whether a kind of device only passes a line on, so that what is behind it hangs on that line.
fn hands_on(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Modem
            | Ont
            | MediaConverter
            | PoeInjector
            | PatchPanel
            | SatelliteTerminal
            | BaseStation
            | MicrowaveLink
            | Olt
            | Dslam
            | OpticalMux
            | NetworkTap
    )
}

/// The satellite terminals and cellular routers that have a way to the internet of their own beside a
/// line that is drawn in the same part of the network. One that a line comes through has none: it is
/// linked to the line itself or over boxes that only pass it on. Nobody has drawn the line behind
/// such a one, so whoever counts on it says so: see [`undrawn_lines`].
pub fn own_ways(devices: &[&Device], edges: &[Vec<Edge>]) -> Vec<usize> {
    use DeviceType::*;
    let is = |i: usize, kind: DeviceType| devices[i].device_type == kind;
    let is_own = |&i: &usize| is(i, SatelliteTerminal) || is(i, CellularRouter);
    if !(0..devices.len()).any(|i| is_own(&i)) {
        return Vec::new();
    }
    let isps: Vec<usize> = (0..devices.len()).filter(|&i| is(i, Isp)).collect();
    let near_isp = spread(edges, isps.clone(), |_| true);
    let clouds = (0..devices.len()).filter(|&i| is(i, Cloud) && !near_isp[i]);
    let lines: Vec<usize> = isps.into_iter().chain(clouds).collect();
    ways_beside(devices, edges, lines)
}

/// Which devices one of these lines comes to, directly or over boxes that only pass it on.
pub fn on_a_line(devices: &[&Device], edges: &[Vec<Edge>], lines: &[usize]) -> Vec<bool> {
    let passes = |i: usize| lines.contains(&i) || hands_on(&devices[i].device_type);
    spread(edges, lines.to_vec(), passes)
}

/// The same beside these lines.
pub fn ways_beside(devices: &[&Device], edges: &[Vec<Edge>], lines: Vec<usize>) -> Vec<usize> {
    use DeviceType::*;
    let near = spread(edges, lines.clone(), |_| true);
    let behind = on_a_line(devices, edges, &lines);
    let is_own = |i: &usize| matches!(devices[*i].device_type, SatelliteTerminal | CellularRouter);
    (0..devices.len()).filter(is_own).filter(|&i| near[i] && !behind[i]).collect()
}

/// What is reached from some devices, going on only through those that `passes` accepts.
fn spread(edges: &[Vec<Edge>], from: Vec<usize>, passes: impl Fn(usize) -> bool) -> Vec<bool> {
    let mut seen = vec![false; edges.len()];
    let mut stack = from;
    while let Some(at) = stack.pop() {
        if !std::mem::replace(&mut seen[at], true) && passes(at) {
            stack.extend(edges[at].iter().map(|e| e.to).filter(|&to| !seen[to]));
        }
    }
    seen
}

/// How much there is of a piece of the network.
#[derive(Clone, Copy, Debug, Default)]
struct Size {
    /// All that is joined in it, also what stands at a provider.
    all: usize,
    /// Of that what counts.
    devices: usize,
    weight: usize,
}

/// Where every device counts alike.
const EACH: fn(usize) -> Size = |_| Size { all: 1, devices: 1, weight: 1 };

struct Cuts {
    /// The starting point each device was found from.
    start: Vec<usize>,
    /// Devices cut off from the starting point by losing this one.
    isolates: Vec<Size>,
    /// Devices outside the largest part that is left by losing this one.
    breaks_off: Vec<Size>,
    parted: Vec<Parted>,
}

/// A link whose loss alone splits the network.
struct Parted {
    link: usize,
    /// The device at its far end, seen from the starting point.
    beyond: usize,
    /// What the starting point can no longer reach.
    isolates: Size,
    /// The smaller of the two parts.
    breaks_off: Size,
    /// The first device on the far side, in document order.
    first: usize,
}

impl Cuts {
    /// In document order.
    fn bridges(&self) -> Vec<usize> {
        let mut links: Vec<usize> = self.parted.iter().map(|p| p.link).collect();
        links.sort_unstable();
        links
    }
}

impl std::ops::AddAssign for Size {
    fn add_assign(&mut self, more: Self) {
        self.all += more.all;
        self.devices += more.devices;
        self.weight += more.weight;
    }
}

impl Size {
    fn loss(self) -> Loss {
        Loss { devices: self.devices, weight: self.weight, theirs: self.all - self.devices }
    }

    fn less(self, part: Self) -> Self {
        Self {
            all: self.all.saturating_sub(part.all),
            devices: self.devices.saturating_sub(part.devices),
            weight: self.weight.saturating_sub(part.weight),
        }
    }
}

/// Tarjan's low-link search. Keeps its own stack: a long daisy chain would
/// overflow the real one.
fn find_cuts(
    edges: &[Vec<Edge>],
    own: impl Fn(usize) -> Size,
    starts: impl IntoIterator<Item = usize>,
) -> Cuts {
    struct Visit {
        device: usize,
        /// The link it was reached by; `usize::MAX` at a start.
        via: usize,
        next: usize,
        size: Size,
        /// The first device in it, in document order.
        first: usize,
    }
    const UNSEEN: usize = usize::MAX;

    let mut found = vec![UNSEEN; edges.len()];
    let mut low = vec![UNSEEN; edges.len()];
    let mut cuts = Cuts {
        start: vec![UNSEEN; edges.len()],
        isolates: vec![Size::default(); edges.len()],
        breaks_off: vec![Size::default(); edges.len()],
        parted: Vec::new(),
    };
    // Of the parts below each device that only it holds on to, with the first device in it.
    let mut largest = vec![(Size::default(), UNSEEN); edges.len()];
    let mut piece = Vec::new();
    let mut time = 0;
    let mut stack: Vec<Visit> = Vec::new();
    for start in starts {
        if found[start] != UNSEEN {
            continue;
        }
        let mut enter = |stack: &mut Vec<Visit>, found: &mut [usize], low: &mut [usize], device, via| {
            found[device] = time;
            low[device] = time;
            time += 1;
            stack.push(Visit { device, via, next: 0, size: own(device), first: device });
        };
        enter(&mut stack, &mut found, &mut low, start, usize::MAX);
        piece.clear();
        let parted_before = cuts.parted.len();
        let mut whole = (Size::default(), UNSEEN);
        while let Some(visit) = stack.last_mut() {
            let device = visit.device;
            if let Some(edge) = edges[device].get(visit.next) {
                visit.next += 1;
                if edge.link == visit.via {
                    continue;
                }
                if found[edge.to] == UNSEEN {
                    enter(&mut stack, &mut found, &mut low, edge.to, edge.link);
                } else {
                    low[device] = low[device].min(found[edge.to]);
                }
                continue;
            }
            let Some(done) = stack.pop() else { break };
            cuts.start[device] = start;
            piece.push(device);
            whole = (done.size, done.first);
            let Some(parent) = stack.last_mut() else { break };
            parent.size += done.size;
            parent.first = parent.first.min(done.first);
            low[parent.device] = low[parent.device].min(low[device]);
            if low[device] > found[parent.device] {
                // Its smaller part is known once all of this piece has been seen.
                cuts.parted.push(Parted {
                    link: done.via,
                    beyond: device,
                    isolates: done.size,
                    breaks_off: Size::default(),
                    first: done.first,
                });
            }
            if low[device] >= found[parent.device] {
                cuts.isolates[parent.device] += done.size;
                let best = &mut largest[parent.device];
                if (done.size.devices, best.1) > (best.0.devices, done.first) {
                    *best = (done.size, done.first);
                }
            }
        }
        let (all, first) = whole;
        for cut in &mut cuts.parted[parted_before..] {
            let (far, near) = (cut.isolates, all.less(cut.isolates));
            // Of two parts of one size, the one with the first device goes on.
            let far_goes_on = far.devices > near.devices || far.devices == near.devices && cut.first == first;
            let (goes_on, off) = if far_goes_on { (far, near) } else { (near, far) };
            // As below: one device on its own is no network, whatever at a provider is joined to it.
            cut.breaks_off = if all.all > 2 && goes_on.devices < 2 { all } else { off };
        }
        for &device in &piece {
            let others = all.less(own(device));
            let rest = others.less(cuts.isolates[device]);
            let (below, its_first) = largest[device];
            let below_goes_on =
                below.devices > rest.devices || below.devices == rest.devices && its_first == first;
            let left = if below_goes_on { below } else { rest };
            // What everything went through is gone when no half of it holds together. One
            // device on its own is no network either. Then all have lost it.
            let alone = others.all > 1 && (left.devices < 2 || left.devices * 2 < others.devices);
            cuts.breaks_off[device] = if alone { others } else { others.less(left) };
        }
        // Nothing is cut off from the starting point by itself.
        cuts.isolates[start] = Size::default();
    }
    cuts
}

/// "If one cable fails, can these two still talk?"
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathRedundancy {
    /// Paths that share no link. 0 when there is no path at all.
    pub paths: usize,
    /// With exactly one path, the links whose loss alone separates the two, in
    /// order from the first device.
    pub critical_links: Vec<Id>,
}

/// Counts independent paths between two devices. Too slow to run on every edit
/// of a very large design; ask it when the person does.
pub fn path_redundancy(document: &Document, from: &str, to: &str) -> PathRedundancy {
    let graph = Graph::new(document);
    let (Some(from), Some(to)) = (graph.position(from), graph.position(to)) else {
        return PathRedundancy::default();
    };
    if from == to {
        return PathRedundancy::default();
    }
    // Each link carries one path. `flow` holds the device it is leaving, so a
    // later path may cancel it by crossing the other way.
    let mut flow: HashMap<usize, usize> = HashMap::new();
    let mut paths = 0;
    let mut first_path = Vec::new();
    while let Some(path) =
        shortest_path(&graph, from, to, |device, edge| flow.get(&edge.link) != Some(&device))
    {
        for &(device, link) in &path {
            match flow.get(&link) {
                Some(_) => flow.remove(&link),
                None => flow.insert(link, device),
            };
        }
        if paths == 0 {
            first_path = path;
        }
        paths += 1;
    }
    let mut critical_links = Vec::new();
    if paths == 1 {
        // A link separates the pair exactly when it is on this path and a bridge.
        let bridges = find_cuts(graph.all_edges(), EACH, [from]).bridges();
        critical_links = first_path
            .iter()
            .filter(|(_, link)| bridges.binary_search(link).is_ok())
            .map(|&(_, link)| graph.links()[link].id.clone())
            .collect();
    }
    PathRedundancy { paths, critical_links }
}

/// The shortest way over allowed edges, as each device left and the link taken.
fn shortest_path(
    graph: &Graph,
    from: usize,
    to: usize,
    allowed: impl Fn(usize, &Edge) -> bool,
) -> Option<Vec<(usize, usize)>> {
    let mut reached_by: Vec<Option<(usize, usize)>> = vec![None; graph.devices().len()];
    let mut queue = VecDeque::from([from]);
    while let Some(device) = queue.pop_front() {
        for edge in graph.edges(device).iter().filter(|edge| allowed(device, edge)) {
            if edge.to == from || reached_by[edge.to].is_some() {
                continue;
            }
            reached_by[edge.to] = Some((device, edge.link));
            if edge.to == to {
                let mut path = Vec::new();
                let mut at = to;
                while let Some(step) = reached_by[at] {
                    path.push(step);
                    at = step.0;
                }
                path.reverse();
                return Some(path);
            }
            queue.push_back(edge.to);
        }
    }
    None
}

#[cfg(test)]
mod tests;
