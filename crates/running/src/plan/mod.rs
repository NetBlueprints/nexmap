//! A design as a plan: machines with what runs on them, standing on their power and their
//! line, and the people who use it. It is worked out from the document each time, so there
//! is nothing here to keep in step.
//!
//! What is laid out and what is changed is here. Drawing it is for the app and for the
//! exports.

mod alone;
mod ask;
mod chain;
mod change;
mod design;
mod section;
mod who;

pub use alone::{Alone, Alones, is_many};
pub use ask::{
    Ask, Carries, Moment, Standing, Unsaid, Way, Weights, advice, ask_each, need_list, need_words,
    stray_words,
};
pub use change::{
    Joined, Offer, accept, accept_all, add_cord, add_people, add_service, can_carry, change_need, cords,
    decline, join, likeness, move_to, offers, or, outlets, part, parts_of, plug, plug_cord, plug_outlet,
    remove_cord,
};
pub use design::{Design, Gap, Is, Key, Need, Thing, kind_name, purpose, purpose_of};
pub use section::{ALONE, FOOT, HOST, Leg, Part, ROW, Sheet, Spot, WIDE, lay_some};

/// The page a design is laid out for, whatever the window is, so that things stay in place.
pub const PAGE: (f32, f32) = (860., 716.);

/// How a plan is arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Arranged {
    /// By where things stand.
    #[default]
    ByMachine,
    /// By what needs what.
    ByNeed,
}

/// Lays a design out.
pub fn lay(design: &Design, arranged: Arranged, page: (f32, f32)) -> Sheet {
    match arranged {
        Arranged::ByMachine => section::lay(design, page),
        Arranged::ByNeed => chain::lay(design, page),
    }
}

/// The heading over the first of a group, when it is arranged by need.
pub fn heading(design: &Design, thing: usize) -> &'static str {
    chain::head(design, thing)
}
