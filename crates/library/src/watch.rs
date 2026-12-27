//! Tasks that NexMap ticks when the design has put them right.
//!
//! What a task watches is kept with its notes, on lines of its own, and not in a column.
//! NexMap 0.5.0 uses the same catalogue, also at the same time, and refuses one of a newer
//! form. It keeps the notes of a task whatever they hold: when it changes the task, seals it
//! under a new password, or brings a list over from another place. It would do none of that
//! for a column or a table that it does not know.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_model::Id;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Millis, Task, TaskState};

/// In front of what a task watches, in its notes. An older NexMap finds the first of these
/// lines when somebody searches for one of its words, so it says what it is.
const SAYS: &str = "Watched by NexMap.";
const MARK: &str = "nexmap-watch:";

/// What a task is about, as the checks name it. Not in words, which change with every edit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Subject {
    /// Which checks: [`Subject::FINDING`] and the others. One from a later version is kept,
    /// and its task is like any other here.
    pub kind: String,
    /// The code of the finding, or the id of the rule or suggestion.
    pub code: String,
    /// What it is about. Empty for all findings of this code together.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Whatever a later version adds.
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

impl Subject {
    pub const FINDING: &'static str = "finding";
    /// Every finding of one code.
    pub const ALIKE: &'static str = "alike";
    pub const RULE: &'static str = "rule";
    pub const RACKS: &'static str = "racks";
    /// One device of the several that a suggestion for the racks is about.
    pub const IN_RACKS: &'static str = "in-racks";
    /// Something that is to hold when a thing fails, however that is reached. The code says
    /// what fails: see [`Subject::WHEN_DEVICE`] and the others. Then come the devices that are
    /// to go on.
    pub const HOLDS: &'static str = "holds";
    /// The first of the objects fails.
    pub const WHEN_DEVICE: &'static str = "device";
    /// Any one link of the device itself fails.
    pub const WHEN_LINK: &'static str = "link";
    pub const WHEN_FEEDS: [&'static str; 2] = ["feed-a", "feed-b"];
}

/// Why it cannot be told whether something was put right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Lost {
    /// What it is about was deleted.
    Gone,
    /// The rule is not kept any more.
    RuleOff,
}

/// What a task watches, and what was seen last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watch {
    pub subject: Subject,
    /// What was wrong when the task was made, in the words of the finding.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub says: String,
    /// How many things were wrong when the task was made, and when NexMap looked last.
    #[serde(default)]
    pub of: u32,
    #[serde(default)]
    pub left: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lost: Option<Lost>,
    /// Whether the task was done when NexMap looked last. When it is otherwise now, a person
    /// has said so.
    #[serde(default)]
    done: bool,
    /// The task is as a person said, against what NexMap found or before it did.
    #[serde(default)]
    by_hand: bool,
    /// When any of this changed last.
    #[serde(default)]
    pub at: Millis,
    #[serde(flatten)]
    more: Map<String, Value>,
}

/// What the checks say about the subject of a task, once they have settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    /// So many things are still wrong.
    Left(u32),
    /// Nothing is found any more, and nothing can be said for it.
    Lost(Lost),
}

/// What became of a task because of what was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// It is done.
    Done,
    /// What it is about is back, so it is open again.
    Back,
}

impl Watch {
    pub fn new(subject: Subject, says: impl Into<String>, left: u32) -> Self {
        let of = left.max(1);
        let at = crate::now();
        Self {
            subject,
            says: says.into(),
            of,
            left: of,
            lost: None,
            done: false,
            by_hand: false,
            at,
            more: Map::new(),
        }
    }

    /// How this looks in the notes of a task.
    pub fn stored(&self) -> String {
        join("", Some(self))
    }

    /// Lets the task stand as it is, until what it is about has been seen again.
    pub fn keep(&mut self) {
        self.by_hand = true;
    }
}

impl Task {
    /// Whether NexMap ticked it.
    pub fn is_done_by_design(&self) -> bool {
        self.state == TaskState::Done && self.watch.as_ref().is_some_and(|w| w.done && !w.by_hand)
    }

    /// Why somebody has to say whether it is still to do.
    pub fn question(&self) -> Option<Lost> {
        let watch = self.watch.as_ref().filter(|w| !w.by_hand && self.state != TaskState::Done)?;
        watch.lost
    }

    /// How many things are left, for a task about several.
    pub fn left(&self) -> Option<(u32, u32)> {
        let watch = self.watch.as_ref().filter(|w| self.state != TaskState::Done && w.lost.is_none())?;
        (watch.of.max(watch.left) > 1).then_some((watch.left, watch.of.max(watch.left)))
    }

    /// The task after a look at what it is about. `None` when that changes nothing.
    pub fn seen(&self, sight: Sight, now: Millis) -> Option<(Self, Option<Turn>)> {
        let mut task = self.clone();
        let done = self.state == TaskState::Done;
        let watch = task.watch.as_mut()?;
        if watch.done != done {
            (watch.done, watch.by_hand) = (done, true);
        }
        let was_there = watch.left > 0;
        let mut turn = None;
        match sight {
            Sight::Left(0) => {
                (watch.left, watch.lost) = (0, None);
                if !done && (was_there || !watch.by_hand) {
                    (watch.done, watch.by_hand) = (true, false);
                    turn = Some(Turn::Done);
                }
            }
            Sight::Left(left) => {
                (watch.left, watch.lost) = (left, None);
                if done && !watch.by_hand {
                    watch.done = false;
                    turn = Some(Turn::Back);
                } else if !done && !was_there {
                    watch.by_hand = false;
                }
            }
            Sight::Lost(why) => watch.lost = Some(why),
        }
        if task.watch == self.watch {
            return None;
        }
        if let Some(watch) = &mut task.watch {
            watch.at = now;
        }
        match turn {
            Some(Turn::Done) => task.state = TaskState::Done,
            Some(Turn::Back) => task.state = TaskState::ToDo,
            None => {}
        }
        Some((task, turn))
    }
}

/// The notes as they are stored: a person's own, and what the task watches.
pub(crate) fn join(notes: &str, watch: Option<&Watch>) -> String {
    let Some(text) = watch.and_then(|w| serde_json::to_string(w).ok()) else { return notes.to_owned() };
    // In letters that nobody finds by searching for a name or an address.
    let sealed = STANDARD.encode(text);
    let gap = if notes.is_empty() { "" } else { "\n" };
    format!("{notes}{gap}{SAYS}\n{MARK}{sealed}")
}

/// The two apart. What cannot be read stays with the notes, and so is kept.
pub(crate) fn split(stored: String) -> (String, Option<Watch>) {
    let read = || {
        let (rest, sealed) = stored.rsplit_once(MARK)?;
        let watch = serde_json::from_slice(&STANDARD.decode(sealed.trim_end()).ok()?).ok()?;
        let rest = rest.strip_suffix('\n')?.strip_suffix(SAYS)?;
        Some((rest.strip_suffix('\n').unwrap_or(rest).to_owned(), watch))
    };
    match read() {
        Some((notes, watch)) => (notes, Some(watch)),
        None => (stored, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(left: u32) -> Task {
        let subject =
            Subject { kind: Subject::ALIKE.into(), code: "device-no-name".into(), ..Subject::default() };
        Task {
            id: "t".into(),
            project: "p".into(),
            title: "Devices have no name".into(),
            notes: String::new(),
            state: TaskState::ToDo,
            priority: Default::default(),
            due: None,
            object: None,
            watch: Some(Watch::new(subject, "Six devices have no name.", left)),
            created_at: 0,
            done_at: None,
        }
    }

    /// What is seen, one look after another, and what became of the task each time.
    fn look(task: &mut Task, sight: Sight) -> Option<Turn> {
        let (next, turn) = task.seen(sight, 1)?;
        *task = next;
        turn
    }

    #[test]
    fn a_task_is_done_when_nothing_is_left_and_open_when_it_is_back() {
        let mut task = task(6);
        assert_eq!(look(&mut task, Sight::Left(6)), None);
        assert_eq!(look(&mut task, Sight::Left(4)), None);
        assert_eq!(task.left(), Some((4, 6)));
        assert_eq!(look(&mut task, Sight::Left(1)), None);
        assert_eq!(look(&mut task, Sight::Left(0)), Some(Turn::Done));
        assert!(task.is_done_by_design());
        assert_eq!(task.seen(Sight::Left(0), 1), None, "nothing to write the second time");
        assert_eq!(look(&mut task, Sight::Left(2)), Some(Turn::Back));
        assert_eq!((task.state, task.left()), (TaskState::ToDo, Some((2, 6))));
        assert_eq!(task.seen(Sight::Left(2), 1), None, "it says so once");
        assert_eq!(look(&mut task, Sight::Left(0)), Some(Turn::Done));
    }

    #[test]
    fn what_a_person_ticked_stays_ticked() {
        let mut task = task(1);
        task.state = TaskState::Done;
        for left in [1, 0, 1, 0, 3] {
            assert_eq!(look(&mut task, Sight::Left(left)), None);
            assert_eq!(task.state, TaskState::Done);
            assert!(!task.is_done_by_design());
        }
    }

    #[test]
    fn what_a_person_opened_again_stays_open_until_the_finding_changes() {
        let mut task = task(1);
        assert_eq!(look(&mut task, Sight::Left(0)), Some(Turn::Done));
        task.state = TaskState::Doing;
        assert_eq!(look(&mut task, Sight::Left(0)), None);
        assert_eq!(look(&mut task, Sight::Left(0)), None);
        assert_eq!(task.state, TaskState::Doing);
        assert_eq!(look(&mut task, Sight::Left(1)), None);
        assert_eq!(look(&mut task, Sight::Left(0)), Some(Turn::Done));
    }

    #[test]
    fn what_was_deleted_is_a_question_and_not_an_answer() {
        let mut task = task(1);
        assert_eq!(look(&mut task, Sight::Lost(Lost::Gone)), None);
        assert_eq!((task.state, task.question()), (TaskState::ToDo, Some(Lost::Gone)));
        // Undo brings it back.
        assert_eq!(look(&mut task, Sight::Left(1)), None);
        assert_eq!(task.question(), None);
        look(&mut task, Sight::Lost(Lost::Gone));
        task.watch.as_mut().unwrap().keep();
        assert_eq!(task.question(), None, "asked once");
        assert_eq!(look(&mut task, Sight::Left(1)), None);
        assert_eq!(look(&mut task, Sight::Left(0)), Some(Turn::Done));
    }

    #[test]
    fn what_is_watched_is_kept_beside_the_notes() {
        let watch = task(3).watch;
        for notes in ["", "One line", "Two\nlines\n"] {
            let stored = join(notes, watch.as_ref());
            assert_eq!(split(stored), (notes.to_owned(), watch.clone()));
            assert_eq!(split(join(notes, None)), (notes.to_owned(), None));
        }
        let odd = format!("Mine\n{SAYS}\n{MARK}not to be read");
        assert_eq!(split(odd.clone()), (odd, None));
    }

    #[test]
    fn what_a_later_version_adds_is_kept() {
        let later = r#"{"subject":{"kind":"weather","code":"rain","where":[1,2]},"left":2,"until":"dusk"}"#;
        let stored = format!("{SAYS}\n{MARK}{}", STANDARD.encode(later));
        let (_, watch) = split(stored);
        let again = serde_json::to_value(watch.unwrap()).unwrap();
        assert_eq!((&again["subject"]["where"][1], &again["until"]), (&2.into(), &"dusk".into()));
    }
}
