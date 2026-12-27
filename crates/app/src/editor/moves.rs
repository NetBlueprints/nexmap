//! What is on its way on the diagram. An edit has changed the design by the time anything
//! here hears of it, and pointing, saving and exporting only know the design as it is. This
//! draws the picture catching up, and is empty again when it has.

use std::{collections::HashSet, rc::Rc, time::Instant};

use nexmap_engine::topology::is_parked;
use nexmap_model::{Document, Entities, Entity, Id, ObjectContent, Point, Rect};

use super::scene::{Plane, Scene};
use crate::motion::{Beat, Level, Motion, Run, between, follow, leave, settle};

/// More things than this do not travel. They are there at once, and the drawing clears.
const MOST_GLIDING: usize = 300;
/// The same for things that come or go.
const MOST_FADING: usize = 300;
/// More than this only fade, all together.
const FEW: usize = 40;
/// A shorter way needs no showing, in scene units. So the arrow keys move things at once,
/// however fast they are pressed.
const STEP: f64 = 24.;

/// Something of a design drawn by itself over the rest, while it comes or goes.
pub struct Layer {
    pub document: Document,
    pub scene: Rc<Scene>,
    pub only: Rc<HashSet<Id>>,
    pub clear: f32,
    /// The size of devices, where 1 is their own.
    pub scale: f32,
}

/// How things stand in one frame.
#[derive(Default)]
pub struct Frame {
    /// The drawing with things where they are on their way, if any are.
    pub scene: Option<Rc<Scene>>,
    /// What the layers draw, so that it is not there twice.
    pub hidden: Rc<HashSet<Id>>,
    pub layers: Vec<Layer>,
    /// Links that grow, and how much of them there is. They lie under the devices.
    pub grows: Option<(Rc<HashSet<Id>>, f32)>,
    /// How much of the drawing is veiled, after a change too large to follow.
    pub veiled: f32,
    pub moving: bool,
}

/// A way, from where something was seen to where it now is.
struct Way<T> {
    id: Id,
    from: T,
    to: T,
}

struct Glide {
    run: Run,
    devices: Vec<Way<Point>>,
    objects: Vec<Way<Rect>>,
    bends: Vec<Way<Vec<Point>>>,
    /// The design as it is, which is where all this ends.
    end: Document,
    scene: Rc<Scene>,
    veil: Rc<HashSet<Id>>,
}

/// Things that come together, or go.
struct Batch {
    run: Run,
    ids: Rc<HashSet<Id>>,
    /// Only links, which grow from one device to the other.
    links: bool,
    few: bool,
    /// For what is gone: the drawing it was in.
    from: Option<(Document, Rc<Scene>)>,
}

#[derive(Default)]
pub struct Moves {
    glide: Option<Glide>,
    comes: Option<Batch>,
    goes: Option<Batch>,
    clears: Option<Run>,
}

/// An edit, as the canvas saw it.
pub struct Edit<'a> {
    pub before: &'a Document,
    pub after: &'a Document,
    /// The drawing from before, when something may be gone from it.
    pub old: Option<Rc<Scene>>,
    pub scene: &'a Rc<Scene>,
    pub veil: &'a Rc<HashSet<Id>>,
    /// The person drew the link, and has seen it come already.
    pub by_hand: bool,
}

fn mix(from: Point, to: Point, way: f32) -> Point {
    Point { x: between(from.x, to.x, way), y: between(from.y, to.y, way) }
}

fn mix_box(from: Rect, to: Rect, way: f32) -> Rect {
    Rect {
        x: between(from.x, to.x, way),
        y: between(from.y, to.y, way),
        width: between(from.width, to.width, way),
        height: between(from.height, to.height, way),
    }
}

/// Calls `then` with each object that an edit added or changed, and what it was before.
fn changed<'a, T: Entity>(
    before: &'a Entities<T>,
    after: &'a Entities<T>,
    mut then: impl FnMut(Option<&'a T>, &'a T),
) {
    let mut beside = before.iter();
    for now in after.iter() {
        // Nearly always in the same place, which saves looking for it.
        let was = match beside.next() {
            Some(was) if was.id() == now.id() => Some(was),
            _ => before.get(now.id().as_str()),
        };
        // What did not change is the very same object.
        if !was.is_some_and(|was| std::ptr::eq(was, now)) {
            then(was, now);
        }
    }
}

fn gone<'a, T: Entity>(before: &'a Entities<T>, after: &'a Entities<T>) -> impl Iterator<Item = &'a Id> {
    before.iter().map(Entity::id).filter(|id| after.get(id.as_str()).is_none())
}

fn far(a: Point, b: Point) -> bool {
    (a.x - b.x).abs().max((a.y - b.y).abs()) >= STEP
}

impl Moves {
    /// Ends everything at once. What the person does next is about where things are.
    pub fn settle(&mut self) {
        *self = Self::default();
    }

    /// Whether anything is on its way to another place.
    pub fn is_gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// Looks at what an edit did, and sends the picture after it.
    pub fn follow(&mut self, edit: Edit, now: Instant, motion: Motion) {
        if motion.level() == Level::Off {
            return self.settle();
        }
        self.travel(&edit, now, motion);
        self.come_and_go(&edit, now);
    }

    fn travel(&mut self, edit: &Edit, now: Instant, motion: Motion) {
        let Edit { before, after, scene, .. } = *edit;
        let glide = self.glide.take().filter(|g| !g.run.is_over(now, motion));
        let seen = glide.as_ref().map(|g| g.at(g.run.way(now, motion)));
        // Where it is seen now, which may be on the way to somewhere else.
        let seen = seen.as_ref().unwrap_or(before);
        let (mut devices, mut objects, mut bends) = (Vec::new(), Vec::new(), Vec::new());
        let mut long = glide.is_some();
        changed(&seen.devices, &after.devices, |was, d| {
            let Some(was) = was.filter(|w| !is_parked(w) && !is_parked(d)) else { return };
            let (from, to) = (Point { x: was.x, y: was.y }, Point { x: d.x, y: d.y });
            if from != to {
                long |= far(from, to);
                devices.push(Way { id: d.id.clone(), from, to });
            }
        });
        changed(&seen.objects, &after.objects, |was, o| {
            let Some(from) = was.map(|w| w.bounds()) else { return };
            let to = o.bounds();
            if from != to {
                long |= far(Point { x: from.x, y: from.y }, Point { x: to.x, y: to.y });
                objects.push(Way { id: o.id.clone(), from, to });
            }
        });
        if !long || !motion.moves() {
            return;
        }
        let many = devices.len() + objects.len();
        // On the floor, what stands in front of what has to be found out afresh each time.
        let slow = scene.plane == Plane::Iso && scene.nodes.len() > MOST_GLIDING;
        if many > MOST_GLIDING || slow {
            self.clears = Some(Run::new(Beat::Settle, now));
            return;
        }
        changed(&seen.links, &after.links, |was, l| {
            let Some(from) = was.and_then(|w| w.waypoints.as_ref()) else { return };
            // With other bends than before, nothing says which of them went where.
            if let Some(to) = l.waypoints.as_ref().filter(|to| to.len() == from.len() && *to != from) {
                bends.push(Way { id: l.id.clone(), from: from.clone(), to: to.clone() });
            }
        });
        let mut glide = Glide {
            run: Run::new(Beat::Glide, now),
            devices,
            objects,
            bends,
            end: after.clone(),
            scene: scene.clone(),
            veil: edit.veil.clone(),
        };
        glide.scene = Rc::new(Scene::veiled(&glide.at(0.), scene.plane, glide.veil.clone()));
        self.glide = Some(glide);
    }

    fn come_and_go(&mut self, edit: &Edit, now: Instant) {
        let Edit { before, after, scene, .. } = *edit;
        let mut came = HashSet::new();
        changed(&before.devices, &after.devices, |was, d| {
            if was.is_none_or(is_parked) && scene.node(&d.id).is_some() {
                came.insert(d.id.clone());
            }
        });
        let devices = came.len();
        let words = |content: &ObjectContent| !matches!(content, ObjectContent::Image { .. });
        changed(&before.objects, &after.objects, |was, o| {
            if was.is_none() && words(&o.content) {
                came.insert(o.id.clone());
            }
        });
        let others = came.len();
        changed(&before.links, &after.links, |was, l| {
            // Those of a device that comes, come with it.
            if was.is_none() || came.contains(&l.source_id) || came.contains(&l.target_id) {
                came.insert(l.id.clone());
            }
        });
        if devices > 0 && devices <= MOST_FADING {
            // A device that was in a rack only may have had its links before.
            let links =
                after.links.iter().filter(|l| came.contains(&l.source_id) || came.contains(&l.target_id));
            let links: Vec<Id> = links.map(|l| l.id.clone()).collect();
            came.extend(links);
        }
        let mut went = HashSet::new();
        if let Some(old) = &edit.old {
            went.extend(gone(&before.devices, &after.devices).filter(|id| old.node(id).is_some()).cloned());
            went.extend(gone(&before.links, &after.links).cloned());
            let objects = gone(&before.objects, &after.objects);
            went.extend(
                objects
                    .filter(|id| before.objects.get(id.as_str()).is_some_and(|o| words(&o.content)))
                    .cloned(),
            );
        }
        let few = |ids: &HashSet<Id>| ids.len() <= FEW;
        if came.len().max(went.len()) > MOST_FADING {
            self.clears = Some(Run::new(Beat::Settle, now));
            (self.comes, self.goes) = (None, None);
            return;
        }
        if !came.is_empty() && !(edit.by_hand && others == 0) {
            let links = others == 0 && few(&came);
            self.comes = Some(Batch {
                run: Run::new(if links { Beat::Link } else { Beat::Settle }, now),
                few: few(&came),
                ids: Rc::new(came),
                links,
                from: None,
            });
        }
        if !went.is_empty()
            && let Some(old) = &edit.old
        {
            self.goes = Some(Batch {
                run: Run::new(Beat::Gone, now),
                few: few(&went),
                ids: Rc::new(went),
                links: false,
                from: Some((before.clone(), old.clone())),
            });
        }
    }

    /// Moves everything on to `now`. `scene` is the drawing of the design as it is.
    pub fn frame(&mut self, document: &Document, scene: &Rc<Scene>, now: Instant, motion: Motion) -> Frame {
        self.glide.take_if(|g| g.run.is_over(now, motion));
        self.comes.take_if(|b| b.run.is_over(now, motion));
        self.goes.take_if(|b| b.run.is_over(now, motion));
        self.clears.take_if(|run| run.is_over(now, motion));
        let mut frame = Frame::default();
        if let Some(glide) = &mut self.glide {
            let there = glide.at(glide.run.way(now, motion));
            let veil = glide.veil.clone();
            if !Rc::get_mut(&mut glide.scene).is_some_and(|scene| scene.follow(&there, &veil)) {
                glide.scene = Rc::new(Scene::veiled(&there, scene.plane, veil));
            }
            frame.scene = Some(glide.scene.clone());
        }
        if let Some(batch) = &self.goes
            && let Some((document, scene)) = &batch.from
        {
            let clear = 1. - leave(batch.run.at(now, motion));
            frame.layers.push(Layer {
                document: document.clone(),
                scene: scene.clone(),
                only: batch.ids.clone(),
                clear,
                scale: 1.,
            });
        }
        if let Some(batch) = &self.comes {
            let (t, way) = (batch.run.at(now, motion), batch.run.way(now, motion));
            let moves = motion.moves();
            frame.hidden = batch.ids.clone();
            if batch.links && moves {
                frame.grows = Some((batch.ids.clone(), way));
            } else {
                frame.layers.push(Layer {
                    document: document.clone(),
                    scene: frame.scene.as_ref().unwrap_or(scene).clone(),
                    only: batch.ids.clone(),
                    clear: way,
                    scale: if batch.few && moves { 0.96 + 0.04 * settle(t) } else { 1. },
                });
            }
        }
        if let Some(run) = &self.clears {
            frame.veiled = 0.5 * (1. - run.way(now, motion));
        }
        frame.moving =
            self.glide.is_some() || self.comes.is_some() || self.goes.is_some() || self.clears.is_some();
        frame
    }
}

impl Glide {
    /// The design with things so far on their way. It is only ever drawn.
    fn at(&self, way: f32) -> Document {
        let mut there = self.end.clone();
        for w in &self.devices {
            let at = mix(w.from, w.to, way);
            there.devices.update(w.id.as_str(), |d| (d.x, d.y) = (at.x, at.y));
        }
        for w in &self.objects {
            let at = mix_box(w.from, w.to, way);
            there.objects.update(w.id.as_str(), |o| {
                (o.x, o.y, o.width, o.height) = (at.x, at.y, at.width, at.height);
            });
        }
        for w in &self.bends {
            let bends = w.from.iter().zip(&w.to).map(|(a, b)| mix(*a, *b, way)).collect();
            there.links.update(w.id.as_str(), |l| l.waypoints = Some(bends));
        }
        there
    }
}

/// The rings and lines over the drawing, as they are in one frame.
#[derive(Clone, Default)]
pub struct Marks {
    /// What was just selected, and how clear the frame round it is.
    pub fresh: Option<(Rc<HashSet<Id>>, f32)>,
    /// Where the ring of the keyboard is on its way, on the plane.
    pub ring: Option<Rect>,
    /// The device that a link being drawn would join, how clear its ring is and how far
    /// it still has to close.
    pub joins: Option<(Id, f32, f32)>,
    /// How many links of a path have not been followed yet.
    pub ahead: f32,
    /// Devices whose dot comes or goes, and how clear it is.
    pub dots: Vec<(Id, f32)>,
}

/// Rings and lines that come, slide or are followed. They stand for what is chosen, pointed
/// at or asked, which counts from the first moment.
#[derive(Default)]
pub struct Signs {
    chosen: HashSet<Id>,
    fresh: Option<(Rc<HashSet<Id>>, Run)>,
    ring: Option<(Rect, Run)>,
    joins: Option<(Id, Run)>,
    path: Option<Run>,
    /// The devices whose dot came, and those whose went.
    dots: Option<(Vec<Id>, Vec<Id>, Run)>,
}

impl Signs {
    /// Other things are selected now.
    pub fn select(&mut self, chosen: &HashSet<Id>, now: Instant) {
        let fresh: HashSet<Id> = chosen.difference(&self.chosen).take(FEW + 1).cloned().collect();
        self.fresh = (1..=FEW).contains(&fresh.len()).then(|| (Rc::new(fresh), Run::new(Beat::Frame, now)));
        self.chosen.clone_from(chosen);
    }

    /// The keyboard goes from this device to another.
    pub fn step(&mut self, from: Option<Rect>, now: Instant) {
        self.ring = from.map(|from| (from, Run::new(Beat::Mark, now)));
    }

    /// A link being drawn is over this device now.
    pub fn join(&mut self, device: Option<&Id>, now: Instant) {
        if self.joins.as_ref().map(|(id, _)| id) != device {
            self.joins = device.map(|id| (id.clone(), Run::new(Beat::Ring, now)));
        }
    }

    /// Other devices have tasks now.
    pub fn dot(&mut self, before: &HashSet<Id>, after: &HashSet<Id>, now: Instant) {
        let only = |a: &HashSet<Id>, b: &HashSet<Id>| a.difference(b).take(FEW).cloned().collect();
        self.dots = Some((only(after, before), only(before, after), Run::new(Beat::Dot, now)));
    }

    /// Another path is shown.
    pub fn trace(&mut self, now: Instant) {
        self.path = Some(Run::new(Beat::Trace, now));
    }

    /// The signs now, and whether any is still on its way. `ring` is where the keyboard is,
    /// and `links` how many the path has.
    pub fn frame(&mut self, ring: Option<Rect>, links: usize, now: Instant, motion: Motion) -> (Marks, bool) {
        self.fresh.take_if(|(_, run)| run.is_over(now, motion));
        self.ring.take_if(|(_, run)| run.is_over(now, motion));
        self.path.take_if(|run| run.is_over(now, motion));
        let joining = self.joins.as_ref().is_some_and(|(_, run)| !run.is_over(now, motion));
        self.dots.take_if(|(.., run)| run.is_over(now, motion));
        let dots = self.dots.iter().flat_map(|(came, went, run)| {
            let way = run.way(now, motion);
            let went = went.iter().map(move |id| (id.clone(), 1. - way));
            came.iter().map(move |id| (id.clone(), way)).chain(went)
        });
        let dots = dots.collect();
        let marks = Marks {
            dots,
            // It is seen from the first frame, so that a click never seems to do nothing.
            fresh: self.fresh.as_ref().map(|(ids, run)| (ids.clone(), 0.4 + 0.6 * run.way(now, motion))),
            ring: self.ring.zip(ring).map(|((from, run), to)| mix_box(from, to, run.way(now, motion))),
            joins: self.joins.as_ref().map(|(id, run)| {
                let way = run.way(now, motion);
                (id.clone(), way, if motion.moves() { 1. - way } else { 0. })
            }),
            ahead: self.path.map_or(0., |run| (1. - follow(run.at(now, motion))) * links as f32),
        };
        let moving = self.fresh.is_some()
            || self.ring.is_some()
            || self.path.is_some()
            || joining
            || self.dots.is_some();
        (marks, moving)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        rc::Rc,
        time::{Duration, Instant},
    };

    use nexmap_model::{Device, DeviceType, Document, Id, Link, Point, Rect};

    use super::{Edit, Moves, Plane, Scene, Signs};
    use crate::motion::{Beat, Level, Motion};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// So many devices in a row, each joined to the next.
    fn row(many: usize) -> Document {
        let mut document = Document::new("Test");
        let layer = document.layers.iter().next().map(|l| l.id.clone()).expect("a layer");
        for i in 0..many {
            let device = Device::new(DeviceType::Switch, i as f64 * 100., 0., layer.clone());
            document.devices.insert(Device { id: format!("d{i}").into(), ..device });
        }
        for i in 1..many {
            let ends = (format!("d{}", i - 1).into(), format!("d{i}").into());
            let link = Link::new(ends.0, ends.1, layer.clone());
            document.links.insert(Link { id: format!("l{i}").into(), ..link });
        }
        document
    }

    struct Board {
        document: Document,
        scene: Rc<Scene>,
        moves: Moves,
        motion: Motion,
        now: Instant,
        by_hand: bool,
    }

    impl Board {
        fn new(document: Document, level: Level) -> Self {
            let scene = Rc::new(Scene::new(&document, Plane::Flat));
            Self {
                document,
                scene,
                moves: Moves::default(),
                motion: Motion::at(level),
                now: Instant::now(),
                by_hand: false,
            }
        }

        fn edit(&mut self, edit: impl FnOnce(&mut Document)) {
            let before = self.document.clone();
            edit(&mut self.document);
            let old = std::mem::replace(&mut self.scene, Rc::new(Scene::new(&self.document, Plane::Flat)));
            let edit = Edit {
                before: &before,
                after: &self.document,
                old: Some(old),
                scene: &self.scene,
                veil: &Rc::default(),
                by_hand: self.by_hand,
            };
            self.moves.follow(edit, self.now, self.motion);
        }

        fn frame(&mut self) -> super::Frame {
            self.moves.frame(&self.document, &self.scene, self.now, self.motion)
        }

        /// Where a device is seen: how far across its picture is.
        fn seen(&mut self, id: &str) -> f64 {
            let frame = self.frame();
            frame.scene.as_ref().unwrap_or(&self.scene).node(&id.into()).expect("the device").tile.x
        }

        fn there(&self, id: &str) -> f64 {
            self.scene.node(&id.into()).expect("the device").tile.x
        }
    }

    fn put(document: &mut Document, id: &str, x: f64) {
        document.devices.update(id, |d| d.x = x);
    }

    #[test]
    fn a_moved_device_glides_with_its_link_and_the_design_is_never_on_the_way() {
        let mut board = Board::new(row(3), Level::Full);
        let first = board.there("d1");
        board.edit(|d| put(d, "d1", 500.));
        assert_eq!(board.document.devices.get("d1").map(|d| d.x), Some(500.));
        assert!((board.seen("d1") - first).abs() < 1e-9, "it begins where it was");
        board.now += ms(60);
        let (from, to) = (board.seen("d1"), board.there("d1"));
        assert!(from > first && from < to);
        let frame = board.frame();
        let scene = frame.scene.expect("a drawing on its way");
        let node = scene.node(&"d1".into()).expect("the device");
        let wire = scene.wires.iter().find(|w| w.id.as_str() == "l1").expect("the link");
        assert_eq!(wire.path.last().copied(), Some(node.tile.center()), "its link holds on to it");
        board.now += ms(200);
        let frame = board.frame();
        assert!(frame.scene.is_none() && !frame.moving, "then only the design itself is drawn");
    }

    #[test]
    fn a_new_way_begins_where_it_is_seen_and_what_still_moves_goes_on() {
        let mut board = Board::new(row(3), Level::Full);
        board.edit(|d| {
            put(d, "d0", 900.);
            put(d, "d1", 900.);
        });
        board.now += ms(80);
        let (one, other) = (board.seen("d1"), board.seen("d0"));
        board.edit(|d| put(d, "d1", 100.));
        assert!((board.seen("d1") - one).abs() < 1e-6, "no jump");
        assert!((board.seen("d0") - other).abs() < 1e-6, "nor for the one left alone");
        board.now += ms(300);
        assert_eq!(board.seen("d0"), board.there("d0"));
        assert!(!board.frame().moving);
    }

    #[test]
    fn a_nudge_is_there_at_once_and_so_is_everything_that_is_too_much() {
        let mut board = Board::new(row(400), Level::Full);
        board.edit(|d| put(d, "d1", 104.));
        assert!(!board.frame().moving);
        board.edit(|d| (0..400).for_each(|i| put(d, &format!("d{i}"), i as f64 * 100. + 700.)));
        let frame = board.frame();
        assert!(frame.scene.is_none() && frame.veiled > 0., "it only clears");
        board.now += ms(150);
        assert!(!board.frame().moving);
        board.edit(|d| d.devices.retain(|d| d.id.as_str() == "d0"));
        assert!(board.frame().layers.is_empty());
    }

    #[test]
    fn what_is_deleted_fades_and_undo_brings_it_back_at_its_place() {
        let mut board = Board::new(row(3), Level::Full);
        let whole = board.document.clone();
        board.edit(|d| {
            d.devices.remove("d1");
            d.links.retain(|l| l.source_id.as_str() != "d1" && l.target_id.as_str() != "d1");
        });
        let frame = board.frame();
        assert!(frame.hidden.is_empty() && frame.layers.len() == 1);
        assert_eq!(frame.layers[0].only.len(), 3, "the device and its two links");
        assert!(frame.layers[0].scene.node(&"d1".into()).is_some(), "drawn as it was");
        board.now += ms(40);
        let clear = board.frame().layers[0].clear;
        assert!(clear > 0. && clear < 1.);
        board.edit(|d| *d = whole);
        let frame = board.frame();
        assert_eq!(frame.hidden.len(), 3, "it comes back, and not twice");
        let back = frame.layers.last().expect("what comes");
        assert!(back.clear < 0.01 && (back.scale - 0.96).abs() < 1e-6);
        board.now += ms(130);
        let frame = board.frame();
        assert!(frame.hidden.is_empty() && frame.layers.is_empty() && !frame.moving);
    }

    #[test]
    fn a_link_between_two_that_are_there_grows_and_fades_where_nothing_may_move() {
        let link = |document: &mut Document| {
            let layer = document.layers.iter().next().map(|l| l.id.clone()).expect("a layer");
            document.links.insert(Link::new("d0".into(), "d2".into(), layer));
        };
        let mut full = Board::new(row(3), Level::Full);
        full.edit(link);
        let frame = full.frame();
        assert!(frame.layers.is_empty() && frame.grows.is_some_and(|(_, drawn)| drawn == 0.));
        let mut subtle = Board::new(row(3), Level::Subtle);
        subtle.edit(link);
        let frame = subtle.frame();
        assert!(frame.grows.is_none() && frame.layers[0].clear == 0.);
        // One that was drawn by hand is there.
        let mut hand = Board::new(row(3), Level::Full);
        hand.by_hand = true;
        hand.edit(link);
        assert!(!hand.frame().moving);
    }

    #[test]
    fn without_motion_nothing_travels_and_with_none_nothing_is_on_its_way() {
        let change = |d: &mut Document| {
            put(d, "d1", 700.);
            d.devices.remove("d2");
            d.links.retain(|l| l.target_id.as_str() != "d2");
        };
        let mut subtle = Board::new(row(3), Level::Subtle);
        subtle.edit(change);
        let frame = subtle.frame();
        assert!(frame.scene.is_none() && frame.layers.iter().all(|l| l.scale == 1.));
        let mut off = Board::new(row(3), Level::Off);
        off.edit(change);
        let frame = off.frame();
        assert!(!frame.moving && frame.layers.is_empty() && frame.hidden.is_empty());
        // Turned off in the middle, it is over.
        let mut full = Board::new(row(3), Level::Full);
        full.edit(change);
        assert!(full.frame().moving);
        full.motion = Motion::still();
        let frame = full.frame();
        assert!(!frame.moving && frame.scene.is_none() && frame.layers.is_empty());
    }

    #[test]
    fn signs_are_seen_from_the_first_frame_and_come_to_rest() {
        let (now, full) = (Instant::now(), Motion::at(Level::Full));
        let mut signs = Signs::default();
        signs.select(&[Id::from("a")].into(), now);
        let (marks, moving) = signs.frame(None, 0, now, full);
        assert!(moving && marks.fresh.is_some_and(|(ids, clear)| ids.len() == 1 && clear >= 0.4));
        signs.join(Some(&"b".into()), now);
        signs.join(Some(&"b".into()), now + ms(500));
        let (marks, moving) = signs.frame(None, 0, now + ms(500), full);
        assert_eq!(marks.joins, Some(("b".into(), 1., 0.)), "the same device is the same ring");
        assert!(!moving && marks.fresh.is_none());
        signs.trace(now);
        assert_eq!(signs.frame(None, 4, now, full).0.ahead, 4.);
        assert_eq!(signs.frame(None, 4, now, Motion::still()).0.ahead, 0.);
        signs.trace(now);
        signs.dot(&[Id::from("a")].into(), &[Id::from("b")].into(), now);
        let (marks, _) = signs.frame(None, 0, now + ms(60), full);
        assert!(marks.dots.len() == 2 && marks.dots.iter().all(|(_, clear)| *clear > 0. && *clear < 1.));
        assert!(signs.frame(None, 0, now, Motion::still()).0.dots.is_empty(), "with Off they are there");
        let area = |x: f64| Rect { x, y: 0., width: 10., height: 10. };
        signs.step(Some(area(0.)), now);
        let ring = signs.frame(Some(area(100.)), 0, now + ms(50), full).0.ring.expect("a ring");
        assert!(ring.x > 0. && ring.x < 100.);
        assert!(Beat::ALL.iter().all(|b| Motion::still().time(*b).is_zero()));
    }

    #[test]
    fn part_of_a_line_is_as_long_as_it_should_be() {
        let line = [(0., 0.), (10., 0.), (10., 30.)].map(|(x, y)| Point { x, y });
        assert_eq!(
            super::super::paint::first_part(&line, 0.5),
            vec![line[0], line[1], Point { x: 10., y: 10. }]
        );
        assert_eq!(super::super::paint::first_part(&line, 1.).last(), Some(&line[2]));
        assert_eq!(super::super::paint::first_part(&line, 0.).len(), 2);
    }
}
