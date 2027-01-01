//! Choosing one thing of the design from a list one can type in: what something runs on, what
//! it needs, who looks after it.

use std::collections::HashSet;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Id, PersonKind, Target};
use nexmap_running::plan::{self, Is, Key};
use nexmap_services::{Kind, search};

use super::view::{Answer, Plan};
use crate::{
    assets::icon,
    audio::{self, Sound},
    home::pieces::icon_button,
    ui::eyebrow,
};

/// What the choice is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    /// Something this cannot do without.
    Needs(Key),
    /// Another that will do as well for a need.
    Or(Key, Id),
    /// Who or what cannot do without this.
    UsedBy(Key),
    /// Where the chosen services run.
    RunsOn,
    /// Where one service runs, of which nobody has said it.
    PlaceOf(Id),
    /// What a machine is joined to by a cable.
    Cable(Id),
    /// Where a service goes when its place is gone.
    MovesTo(Id),
    DataOn(Id),
    BackupTo(Id),
    Keeper(Id),
    /// The devices somebody is at.
    At(Id),
    /// The teams somebody is in.
    Team(Id),
    /// What a machine is plugged into.
    Into(Id),
    /// What one of its cords is in, by its place among them.
    Cord(Id, usize),
    /// What another cord of it goes into.
    AnotherCord(Id),
    /// Which outlet of what it is plugged into: the machine, and the strip or the UPS.
    Outlet(Id, Id),
    /// What a service is, in the catalogue.
    Kind(Id),
    /// What a name of somebody's table is, for everything that waits for it.
    Named(String),
}

impl Purpose {
    fn title(&self) -> SharedString {
        let words = match self {
            Self::Named(name) => return format!("What is “{name}”?").into(),
            Self::Needs(Key::Person(_)) => "What do they use?",
            Self::Needs(_) => "What does it need?",
            Self::Or(..) => "What else will do?",
            Self::UsedBy(_) => "Who or what uses it?",
            Self::RunsOn | Self::PlaceOf(_) => "Where does it run?",
            Self::Cable(_) => "What is it cabled to?",
            Self::MovesTo(_) => "Where does it go instead?",
            Self::DataOn(_) => "What is its data on?",
            Self::BackupTo(_) => "What copies it?",
            Self::Keeper(_) => "Who looks after it?",
            Self::At(_) => "What do they work at?",
            Self::Team(_) => "Which team are they in?",
            Self::Into(_) | Self::Cord(..) => "What is it plugged into?",
            Self::AnotherCord(_) => "What does the other cord go into?",
            Self::Outlet(..) => "Which outlet?",
            Self::Kind(_) => "What is it?",
        };
        words.into()
    }
}

pub struct Picking {
    pub purpose: Purpose,
    pub typed: Entity<InputState>,
    /// The line that Enter takes.
    pub at: usize,
    _events: Subscription,
}

/// One line of the list.
#[derive(Clone)]
enum Choice {
    Thing(usize),
    Kind(&'static Kind),
    /// An outlet, with its name and what is in it.
    Outlet(Id, String, Option<String>),
    /// Somebody who is not in the design yet, by the name that was typed.
    Somebody(String),
    /// What a name of a table can be beside one thing that is here.
    Answer(Answer, &'static str, &'static str, Icon),
}

/// Lines shown at once. Typing narrows them down.
const SHOWN: usize = 7;

impl Plan {
    pub(super) fn pick(&mut self, purpose: Purpose, window: &mut Window, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| session.finish_typing(cx));
        let hint =
            if matches!(purpose, Purpose::Kind(_)) { "Search services" } else { "Type a part of its name" };
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let events = cx.subscribe_in(&typed, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                if let Some(picking) = &mut this.picking {
                    picking.at = 0;
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                let Some(at) = this.picking.as_ref().map(|p| p.at) else { return };
                if let Some(choice) = this.choices(cx).into_iter().nth(at) {
                    this.take(choice, window, cx);
                }
            }
            _ => {}
        });
        typed.update(cx, |input, cx| input.focus(window, cx));
        self.adding = None;
        self.panel_open = Some(true);
        self.picking = Some(Picking { purpose, typed, at: 0, _events: events });
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    /// Whether the choice is open for this.
    pub(super) fn is_picking(&self, purpose: &Purpose) -> bool {
        self.picking.as_ref().is_some_and(|p| p.purpose == *purpose)
    }

    /// Moves to the next line. Returns whether there is a list.
    pub(super) fn pick_step(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        if self.picking.is_none() {
            return false;
        }
        let count = self.choices(cx).len();
        if let Some(picking) = &mut self.picking
            && count > 0
        {
            picking.at = if down { (picking.at + 1) % count } else { (picking.at + count - 1) % count };
            cx.notify();
        }
        true
    }

    fn choices(&self, cx: &App) -> Vec<Choice> {
        self.offered(cx).0
    }

    /// The lines of the list, and how many there would be.
    fn offered(&self, cx: &App) -> (Vec<Choice>, usize) {
        let Some(picking) = &self.picking else { return (Vec::new(), 0) };
        let text = picking.typed.read(cx).value().trim().to_owned();
        let typed = text.to_lowercase();
        if let Purpose::Kind(_) = picking.purpose {
            let mut found = search(&text, usize::MAX);
            let all = found.len();
            found.truncate(SHOWN);
            return (found.into_iter().map(Choice::Kind).collect(), all);
        }
        let document = self.document(cx);
        if let Purpose::Outlet(device, source) = &picking.purpose {
            let name = |id: &Id| {
                let own = document.devices.get(id.as_str());
                own.map(|d| nexmap_engine::topology::display_name(d).to_owned())
            };
            // What is in one already is no answer, but the one it is in itself is.
            let all = plan::outlets(document, source).into_iter();
            let free = all.filter(|(_, _, has)| has.as_ref().is_none_or(|has| has == device));
            let fits = free.filter(|(_, name, _)| name.to_lowercase().contains(&typed));
            let mut found: Vec<Choice> =
                fits.map(|(id, own, has)| Choice::Outlet(id, own, has.as_ref().and_then(name))).collect();
            let all = found.len();
            found.truncate(SHOWN * 2);
            return (found, all);
        }
        let things = &self.design.things;
        let service = |id: &Id| document.services.get(id.as_str());
        let need = |owner: &Key, id: &Id| {
            let needs = match owner {
                Key::Service(own) => service(own).map(|s| &s.needs),
                Key::Person(own) => document.people.get(own.as_str()).map(|p| &p.needs),
                _ => None,
            };
            needs.and_then(|n| n.iter().find(|n| n.id == *id)).map(|n| n.any_of.clone()).unwrap_or_default()
        };
        let runs = |is: Is| matches!(is, Is::Host | Is::Machine(_));
        let fits = |i: usize| -> bool {
            let thing = &things[i];
            let (key, is) = (&thing.key, thing.is);
            if thing.folded.is_some() || *key == Key::Nowhere {
                return false;
            }
            let has = |targets: &[Target]| key.target().is_some_and(|t| targets.contains(&t));
            match &picking.purpose {
                Purpose::Needs(owner) => {
                    let own = self.design.at(owner).and_then(|i| self.design.get(i));
                    let known = own.is_some_and(|o| o.needs.iter().any(|n| n.any.contains(&i)));
                    key != owner && !known && key.target().is_some() && !matches!(is, Is::Strip(_))
                }
                Purpose::Or(owner, id) => {
                    key != owner && matches!(key, Key::Service(_) | Key::Device(_)) && !has(&need(owner, id))
                }
                Purpose::UsedBy(own) => {
                    key != own && matches!(key, Key::Service(_) | Key::Person(_)) && {
                        let to = self.design.at(own).unwrap_or(usize::MAX);
                        !thing.needs.iter().any(|n| n.any.contains(&to))
                    }
                }
                Purpose::RunsOn => {
                    let target = self.target_of(key);
                    runs(is)
                        && target.as_ref().is_some_and(|t| {
                            self.picked_services().iter().all(|id| document.can_run_on(id, t))
                        })
                }
                Purpose::PlaceOf(id) => {
                    runs(is) && self.target_of(key).is_some_and(|t| document.can_run_on(id, &t))
                }
                Purpose::Cable(id) => {
                    let joined = |own: &Id| document.links.iter().any(|l| l.touches(id) && l.touches(own));
                    matches!(is, Is::Machine(_) | Is::Line)
                        && key.device().is_some_and(|own| own != id && !joined(own))
                }
                Purpose::MovesTo(id) => {
                    let target = self.target_of(key);
                    runs(is)
                        && target.is_some_and(|t| {
                            document.can_run_on(id, &t)
                                && service(id).is_some_and(|s| !s.runs_on.contains(&t))
                        })
                }
                Purpose::DataOn(id) => {
                    *key != Key::Service(id.clone())
                        && matches!(is, Is::Service | Is::Host | Is::Machine(_))
                        && service(id).is_some_and(|s| !has(&s.data_on))
                }
                Purpose::BackupTo(id) => {
                    *key != Key::Service(id.clone())
                        && matches!(is, Is::Service | Is::Host | Is::Machine(_))
                        && service(id).is_some_and(|s| !has(&s.backup_to))
                }
                Purpose::Keeper(id) => match key {
                    Key::Person(own) => service(id).is_some_and(|s| !s.keepers.contains(own)),
                    _ => false,
                },
                Purpose::At(id) => match key {
                    Key::Device(own) => {
                        document.people.get(id.as_str()).is_some_and(|p| !p.devices.contains(own))
                    }
                    _ => false,
                },
                Purpose::Team(id) => match key {
                    Key::Person(own) => {
                        let team =
                            document.people.get(own.as_str()).is_some_and(|p| p.kind == PersonKind::Team);
                        let known = document.people.get(id.as_str()).is_some_and(|p| p.teams.contains(own));
                        own != id && team && !known
                    }
                    _ => false,
                },
                Purpose::Into(id) | Purpose::Cord(id, _) | Purpose::AnotherCord(id) => {
                    *key != Key::Device(id.clone()) && matches!(is, Is::Power(_) | Is::Strip(_))
                }
                Purpose::Named(_) => key.target().is_some() && !matches!(is, Is::Strip(_) | Is::People(_)),
                Purpose::Outlet(..) | Purpose::Kind(_) => false,
            }
        };
        let rank = |i: &usize| {
            let name = things[*i].name.to_lowercase();
            // What backs up comes first where a backup is asked for.
            let apt = match &picking.purpose {
                Purpose::BackupTo(_) => things[*i].group != "backup",
                Purpose::DataOn(_) => things[*i].group != "storage",
                // What others are joined to already comes first.
                Purpose::Cable(_) => !self.design.node(*i).is_some_and(|n| self.design.net.is_waited_for(n)),
                _ => false,
            };
            let like = match &picking.purpose {
                Purpose::Named(own) => {
                    plan::likeness(&things[*i].name, plan::kind_name(things[*i].slug), own)
                }
                _ => 0,
            };
            (!name.starts_with(&typed), like, apt, name, *i)
        };
        let mut found: Vec<usize> = (0..things.len())
            .filter(|i| {
                let thing = &things[*i];
                typed.is_empty()
                    || thing.name.to_lowercase().contains(&typed)
                    || (!thing.slug.is_empty() && plan::kind_name(thing.slug).to_lowercase().contains(&typed))
                    || thing.address.contains(&typed)
            })
            .filter(|i| fits(*i))
            .collect();
        found.sort_by_cached_key(rank);
        let all = found.len();
        let mut out: Vec<Choice> = found.into_iter().take(SHOWN).map(Choice::Thing).collect();
        if let Purpose::Named(name) = &picking.purpose {
            // "DC1/DC2" can be both or either.
            let parts = plan::parts_of(document, name);
            if !parts.is_empty() && typed.is_empty() {
                let both = Answer::Is(parts.clone(), true);
                let either = Answer::Is(parts, false);
                out.insert(0, Choice::Answer(both, "Both are needed", "", Icon::Check));
                out.insert(1, Choice::Answer(either, "One of them is enough", "", Icon::Check));
            }
            out.push(Choice::Answer(Answer::Service, "A new service", "New", Icon::Plus));
            out.push(Choice::Answer(Answer::Machine, "A new machine", "New", Icon::Plus));
            out.push(Choice::Answer(Answer::Nothing, "Leave it out", "", Icon::Close));
        }
        let people = matches!(picking.purpose, Purpose::Keeper(_) | Purpose::UsedBy(_) | Purpose::Team(_));
        let known = document.people.iter().any(|p| p.name.trim().to_lowercase() == typed);
        if people && !typed.is_empty() && !known {
            out.push(Choice::Somebody(text));
        }
        (out, all)
    }

    fn take(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picking) = self.picking.take() else { return };
        self.focus.focus(window, cx);
        cx.notify();
        let key = match &choice {
            Choice::Thing(i) => self.design.get(*i).map(|t| t.key.clone()),
            _ => None,
        };
        let on = key.as_ref().and_then(|key| self.target_of(key));
        // Somebody new comes with the same step.
        let somebody = match &choice {
            Choice::Somebody(name) => Some(name.clone()),
            _ => None,
        };
        let done = match picking.purpose {
            Purpose::Named(name) => {
                let answer = match choice {
                    Choice::Answer(answer, ..) => answer,
                    _ => match key.and_then(|key| key.target()) {
                        Some(target) => Answer::Is(vec![target], false),
                        None => return,
                    },
                };
                return self.answer_name(&name, answer, cx);
            }
            Purpose::RunsOn => {
                if let Some(key) = key {
                    self.move_picked(&key, None, cx);
                }
                return;
            }
            Purpose::Kind(id) => {
                let Choice::Kind(kind) = choice else { return };
                self.change("What it is", cx, |document| {
                    document.services.update(id.as_str(), |s| {
                        s.kind = Some(kind.slug.to_owned());
                        s.suggested.retain(|f| f != "kind");
                    });
                    Ok(())
                })
            }
            Purpose::Needs(owner) => {
                self.change("Join", cx, |d| plan::join(d, &owner, key.as_ref().unwrap_or(&owner)).map(drop))
            }
            Purpose::Or(owner, need) => {
                self.change("Join", cx, |d| plan::or(d, &owner, &need, key.as_ref().unwrap_or(&owner)))
            }
            Purpose::UsedBy(own) => self.change("Join", cx, |d| {
                let who = match (&somebody, &key) {
                    (Some(name), _) => Key::Person(plan::add_people(d, name, PersonKind::Person)),
                    (_, Some(key)) => key.clone(),
                    _ => return Err("That is not in the design any more."),
                };
                plan::join(d, &who, &own).map(drop)
            }),
            Purpose::PlaceOf(id) => self
                .change("Where it runs", cx, |d| plan::move_to(d, &HashSet::from([id]), on.as_ref(), None)),
            Purpose::Cable(id) => self.change("Join", cx, |d| {
                let to = key.as_ref().ok_or("That is not in the design any more.")?;
                plan::join(d, &Key::Device(id), to).map(drop)
            }),
            Purpose::MovesTo(id) => self.change("Where it moves to", cx, |d| {
                let on = on.ok_or("That is not in the design any more.")?;
                d.services.update(id.as_str(), |s| s.runs_on.push(on));
                Ok(())
            }),
            Purpose::DataOn(id) | Purpose::BackupTo(id) if key.is_none() => {
                let _ = id;
                None
            }
            Purpose::DataOn(id) => self.change("Where its data is", cx, |d| {
                let target = key.and_then(|k| k.target()).ok_or("That is not in the design any more.")?;
                d.services.update(id.as_str(), |s| {
                    s.data_on.push(target);
                    s.suggested.retain(|f| f != "dataOn");
                });
                Ok(())
            }),
            Purpose::BackupTo(id) => self.change("What copies it", cx, |d| {
                let target = key.and_then(|k| k.target()).ok_or("That is not in the design any more.")?;
                d.services.update(id.as_str(), |s| {
                    s.backup_to.push(target);
                    s.suggested.retain(|f| f != "backupTo");
                });
                Ok(())
            }),
            Purpose::Keeper(id) => self.change("Who looks after it", cx, |d| {
                let who = match (&somebody, &key) {
                    (Some(name), _) => plan::add_people(d, name, PersonKind::Person),
                    (_, Some(Key::Person(id))) => id.clone(),
                    _ => return Err("That is not in the design any more."),
                };
                d.services.update(id.as_str(), |s| s.keepers.push(who));
                Ok(())
            }),
            Purpose::Team(id) => self.change("Team", cx, |d| {
                let team = match (&somebody, &key) {
                    (Some(name), _) => plan::add_people(d, name, PersonKind::Team),
                    (_, Some(Key::Person(id))) => id.clone(),
                    _ => return Err("That is not in the design any more."),
                };
                d.people.update(id.as_str(), |p| p.teams.push(team));
                Ok(())
            }),
            Purpose::At(id) => self.change("Where they work", cx, |d| {
                let Some(Key::Device(device)) = key else {
                    return Err("That is not in the design any more.");
                };
                d.people.update(id.as_str(), |p| p.devices.push(device));
                Ok(())
            }),
            Purpose::Into(id) => {
                let into = key.as_ref().and_then(Key::device).cloned();
                // Chosen again, it may be for the outlet.
                let same = into.is_some()
                    && self.document(cx).plugs.iter().any(|p| p.device_id == id && p.into_id == into);
                let done = same
                    .then_some(())
                    .or_else(|| self.change("Plug in", cx, |d| plan::plug(d, &id, into.as_ref())));
                // One with outlets that are written down is asked about one of them, which nobody has to answer.
                if let (Some(()), Some(into)) = (done, into)
                    && plan::outlets(self.document(cx), &into)
                        .iter()
                        .any(|(_, _, has)| has.as_ref().is_none_or(|has| *has == id))
                {
                    audio::play(Sound::Connect, cx);
                    return self.pick(Purpose::Outlet(id, into), window, cx);
                }
                done
            }
            Purpose::Cord(id, cord) => {
                let into = key.as_ref().and_then(Key::device).cloned();
                self.change("Plug in", cx, |d| plan::plug_cord(d, &id, cord, into.as_ref()))
            }
            Purpose::AnotherCord(id) => {
                let into = key.as_ref().and_then(Key::device).cloned();
                self.change("Another cord", cx, |d| plan::add_cord(d, &id, into.as_ref()))
            }
            Purpose::Outlet(id, _) => {
                let Choice::Outlet(outlet, ..) = choice else { return };
                self.change("Plug in", cx, |d| plan::plug_outlet(d, &id, &outlet))
            }
        };
        if done.is_some() {
            audio::play(Sound::Connect, cx);
        }
    }

    /// The list, where it was asked for.
    pub(super) fn picker(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let picking = self.picking.as_ref()?;
        let (choices, all) = self.offered(cx);
        let is_listed = |c: &&Choice| !matches!(c, Choice::Somebody(_) | Choice::Answer(..));
        let listed = choices.iter().filter(is_listed).count();
        let theme = cx.theme();
        let (accent, muted, border) = (theme.accent, theme.muted_foreground, theme.border);
        let at = picking.at.min(choices.len().saturating_sub(1));
        let empty = choices.is_empty();
        let bare = picking.typed.read(cx).value().trim().is_empty();
        let rows: Vec<_> = choices
            .into_iter()
            .enumerate()
            .map(|(i, choice)| {
                let (name, aside, art): (SharedString, SharedString, Div) = match &choice {
                    Choice::Thing(thing) => {
                        let own = &self.design.things[*thing];
                        let on =
                            self.design.above(*thing).last().map(|m| self.design.things[*m].name.clone());
                        (
                            own.name.clone().into(),
                            on.unwrap_or_default().into(),
                            self.picture(*thing, 16., window, cx),
                        )
                    }
                    Choice::Kind(kind) => (
                        kind.name.into(),
                        kind.group.label().into(),
                        super::screen::symbol(kind.slug, kind.group.slug(), 16., cx),
                    ),
                    Choice::Outlet(_, name, has) => (
                        name.clone().into(),
                        has.clone().unwrap_or_else(|| "free".into()).into(),
                        div().child(icon(Icon::Power).size(px(14.))),
                    ),
                    Choice::Answer(_, name, aside, mark) => {
                        ((*name).into(), (*aside).into(), div().child(icon(*mark).size(px(14.))))
                    }
                    Choice::Somebody(name) => (
                        format!("Add “{name}”").into(),
                        "New".into(),
                        div().child(icon(Icon::Plus).size(px(14.))),
                    ),
                };
                div()
                    .id(("plan-pick", i))
                    .debug_selector(move || format!("plan-pick-{i}"))
                    .role(Role::ListBoxOption)
                    .aria_label(format!("{name} {aside}"))
                    .aria_selected(i == at)
                    .px_2()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .when(i == at, |el| el.bg(accent))
                    .hover(move |el| el.bg(accent))
                    .child(div().w(px(18.)).flex_none().flex().justify_center().child(art))
                    .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                    .child(
                        div().flex_none().max_w(px(96.)).truncate().text_xs().text_color(muted).child(aside),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.take(choice.clone(), window, cx)))
            })
            .collect();
        Some(
            div()
                .mx(px(-4.))
                .p_1p5()
                .flex()
                .flex_col()
                .gap_1()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().ring.opacity(0.6))
                .bg(cx.theme().popover)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px_1()
                        .child(div().flex_1().child(eyebrow(picking.purpose.title(), cx)))
                        .child(icon_button("plan-pick-close", Icon::Close, "Close").size(px(20.)).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.picking = None;
                                this.focus.focus(window, cx);
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    Input::new(&picking.typed)
                        .small()
                        .aria_label(picking.purpose.title())
                        .prefix(icon(Icon::Search).small().text_color(muted)),
                )
                .child(
                    div()
                        .id("plan-picks")
                        .role(Role::ListBox)
                        .aria_label(picking.purpose.title())
                        .flex()
                        .flex_col()
                        .when(!empty, |el| el.pt_1().border_t_1().border_color(border))
                        .children(rows)
                        .children(crate::ui::cut_short(listed, all).map(|words| {
                            div()
                                .debug_selector(|| "plan-pick-more".into())
                                .px_2()
                                .py_1()
                                .text_xs()
                                .text_color(muted)
                                .child(words)
                        }))
                        .when(empty, |el| {
                            el.child(div().px_1().py_1().text_xs().text_color(muted).child(
                                match (&picking.purpose, bare) {
                                    (Purpose::Kind(_), true) => "Type two letters of its name.",
                                    (Purpose::Keeper(_) | Purpose::Team(_), true) => {
                                        "Type a name to add somebody."
                                    }
                                    (_, true) => "There is nothing here that fits yet.",
                                    _ => "Nothing here has that name.",
                                },
                            ))
                        }),
                ),
        )
    }
}
