//! Trying out failures. Nothing here changes the design.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    time::{Duration, Instant},
};

use nexmap_model::{Document, Id};
use nexmap_plan::blast::{Blast, StressTest, Target};

use super::{paint, scene::Scene};

/// How long one device takes to go dark.
const FADE: Duration = Duration::from_millis(260);
/// The wait between one hop and the next, so an outage is seen to spread.
const HOP: Duration = Duration::from_millis(80);
const LONGEST_WAIT: Duration = Duration::from_millis(800);

struct Fade {
    from: f32,
    to: f32,
    starts: Instant,
}

impl Fade {
    fn at(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.starts).as_secs_f32() / FADE.as_secs_f32();
        let t = 1. - (1. - t.clamp(0., 1.)).powi(3);
        self.from + (self.to - self.from) * t
    }

    fn over(&self, now: Instant) -> bool {
        now >= self.starts + FADE
    }
}

pub struct Stress {
    test: StressTest,
    pub failed: HashSet<Id>,
    pub target: Target,
    pub blast: Rc<Blast>,
    fades: HashMap<Id, Fade>,
}

impl Stress {
    pub fn new(document: &Document) -> Self {
        let test = StressTest::new(document);
        let blast = Rc::new(test.fail([], &Target::AnyExit));
        Self { test, failed: HashSet::new(), target: Target::AnyExit, blast, fades: HashMap::new() }
    }

    pub fn exits(&self) -> impl Iterator<Item = &Id> {
        self.test.exits()
    }

    /// Fails a device, or brings it back. Returns true when it failed.
    pub fn toggle(&mut self, id: &Id, scene: &Scene, still: bool, now: Instant) -> bool {
        let fails = !self.failed.remove(id);
        if fails {
            self.failed.insert(id.clone());
        }
        self.measure(Some(id), scene, still, now);
        fails
    }

    pub fn reset(&mut self, scene: &Scene, still: bool, now: Instant) {
        self.failed.clear();
        self.measure(None, scene, still, now);
    }

    pub fn set_target(&mut self, target: Target, scene: &Scene, still: bool, now: Instant) {
        self.target = target;
        self.measure(None, scene, still, now);
    }

    #[cfg(feature = "frames")]
    pub fn settle(&mut self, now: Instant) {
        let long_ago = now.checked_sub(FADE).unwrap_or(now);
        self.fades.values_mut().for_each(|f| f.starts = long_ago);
    }

    /// The design changed underneath.
    pub fn renew(&mut self, document: &Document, scene: &Scene, now: Instant) {
        self.test = StressTest::new(document);
        self.failed.retain(|id| document.devices.contains(id.as_str()));
        self.measure(None, scene, true, now);
    }

    fn measure(&mut self, from: Option<&Id>, scene: &Scene, still: bool, now: Instant) {
        self.blast = Rc::new(self.test.fail(&self.failed, &self.target));
        let hops = from.map(|id| hops(scene, id)).unwrap_or_default();
        let dark: HashSet<&Id> = self.blast.failed.iter().chain(&self.blast.isolated).collect();
        let mut next = HashMap::new();
        for id in dark.iter().copied().chain(self.fades.keys()) {
            let level = self.fades.get(id).map_or(0., |f| f.at(now));
            let to = if dark.contains(id) { 1. } else { 0. };
            if still || (level - to).abs() < 0.01 {
                if to > 0. {
                    next.insert(id.clone(), Fade { from: to, to, starts: now - FADE });
                }
                continue;
            }
            let wait = (HOP * hops.get(id).copied().unwrap_or(0)).min(LONGEST_WAIT);
            next.insert(id.clone(), Fade { from: level, to, starts: now + wait });
        }
        self.fades = next;
    }

    /// What to draw now, and whether anything is still changing.
    pub fn frame(&mut self, now: Instant) -> (paint::Stress, bool) {
        self.fades.retain(|_, f| f.to > 0. || !f.over(now));
        let moving = self.fades.values().any(|f| !f.over(now));
        let dark = self.fades.iter().map(|(id, f)| (id.clone(), f.at(now))).collect();
        (paint::Stress { blast: self.blast.clone(), dark: Rc::new(dark) }, moving)
    }
}

/// How many links away every device is.
fn hops(scene: &Scene, from: &Id) -> HashMap<Id, u32> {
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    for wire in &scene.wires {
        next.entry(wire.from).or_default().push(wire.to);
        next.entry(wire.to).or_default().push(wire.from);
    }
    let Some(start) = scene.nodes.iter().position(|n| n.id == *from) else { return HashMap::new() };
    let mut seen = HashMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        let far = seen[&at] + 1;
        for &to in next.get(&at).into_iter().flatten() {
            if let std::collections::hash_map::Entry::Vacant(slot) = seen.entry(to) {
                slot.insert(far);
                queue.push_back(to);
            }
        }
    }
    seen.into_iter().map(|(i, far)| (scene.nodes[i].id.clone(), far)).collect()
}
