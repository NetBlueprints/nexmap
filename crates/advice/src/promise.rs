//! What a line promises, kept as something that can be asked of any later design: who goes on when
//! what fails. It is about the effect and never about the link or the device that was proposed,
//! so whatever a person does instead counts as well if it does the same.

use std::{cell::OnceCell, collections::HashSet};

use nexmap_model::{Document, Id};
use nexmap_plan::blast::{StressTest, Target};
use nexmap_rack::Feed;

use crate::{
    Change, Line, Trouble,
    sums::{channel, dark_in},
};

/// What fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    Device(Id),
    /// Any one link of the device itself, with the others of its port channel.
    AnyLink,
    Feed(Feed),
}

/// These devices go on when that fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Promise {
    pub when: When,
    /// In the order of the design. What hangs on one of these goes on with it, and is not named.
    pub keeps: Vec<Id>,
}

impl Line {
    pub fn promise(&self) -> Promise {
        let named: Vec<Id> = match &self.change {
            Change::Link { from, .. } => vec![from.clone()],
            Change::Twin(plan) => plan.neighbours.clone(),
            // What is cut off with them comes back with them.
            _ => self.dark.clone(),
        };
        let mut keeps: Vec<Id> = self.saved.iter().filter(|id| named.contains(id)).cloned().collect();
        if keeps.is_empty() {
            keeps = self.saved.clone();
        }
        let when = match &self.trouble {
            Trouble::Device(id) => When::Device(id.clone()),
            Trouble::Links(_) => When::AnyLink,
            Trouble::Feed(feed) => When::Feed(*feed),
        };
        Promise { when, keeps }
    }

    /// The line as something to do: "Add a second link from ACC-2 to CORE-2".
    pub fn to_do(&self) -> String {
        match self.title.strip_prefix("A ") {
            Some(rest) => format!("Add a {rest}"),
            None => self.title.clone(),
        }
    }
}

/// A design to hold promises against. What the tests need is worked out once.
pub struct Today<'a> {
    document: &'a Document,
    stress: OnceCell<StressTest>,
    dark: OnceCell<[HashSet<Id>; 2]>,
}

impl<'a> Today<'a> {
    pub fn new(document: &'a Document) -> Self {
        Self { document, stress: OnceCell::new(), dark: OnceCell::new() }
    }

    fn stress(&self) -> &StressTest {
        self.stress.get_or_init(|| StressTest::new(self.document))
    }

    /// How many of the devices still go down with it, by the tests of the app. `None` when what
    /// it is about was deleted, and nothing can be said.
    pub fn left(&self, promise: &Promise) -> Option<usize> {
        let there: Vec<&Id> =
            promise.keeps.iter().filter(|id| self.document.devices.contains(id.as_str())).collect();
        if there.is_empty() {
            return None;
        }
        // A device that is cut off already is not kept going by anything.
        let lost = |blast: &nexmap_plan::blast::Blast, id: &Id| !blast.survived.contains(id);
        Some(match &promise.when {
            When::Device(id) => {
                self.document.devices.get(id.as_str())?;
                let blast = self.stress().fail([id], &Target::AnyExit);
                there.iter().filter(|id| lost(&blast, id)).count()
            }
            When::AnyLink => there.iter().filter(|id| self.hangs_on_a_link(id)).count(),
            When::Feed(feed) => {
                let dark = self.dark.get_or_init(|| dark_in(self.document));
                let dark = &dark[*feed as usize];
                there.iter().filter(|id| dark.contains(**id)).count()
            }
        })
    }

    fn hangs_on_a_link(&self, id: &Id) -> bool {
        let own: Vec<_> = self.document.links.iter().filter(|l| l.touches(id)).collect();
        let whole = |link: &nexmap_model::Link| -> HashSet<Id> {
            let (name, far) = (channel(link), link.far_end(id));
            let same = own
                .iter()
                .filter(|l| l.id == link.id || name.is_some() && channel(l) == name && l.far_end(id) == far);
            same.map(|l| l.id.clone()).collect()
        };
        own.is_empty()
            || own.iter().any(|link| !self.stress().cut(&whole(link), &Target::AnyExit).survived.contains(id))
    }
}
