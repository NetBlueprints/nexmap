//! The second direction: read from left to right, from people to what they hang on. Every
//! step to the right is something that the one before cannot do without.

use nexmap_services::Group;

use super::{
    design::{Design, Is},
    section::{HOST, Part, ROW, Sheet, Spot, WIDE},
};

const GAP: f32 = 78.;
/// How wide each column is: only services have a port beside their name.
const WIDTHS: [f32; 5] = [118., WIDE, WIDE, 138., 122.];

/// Lays a design out in columns: people, what they use, what that needs, machines, ground.
pub fn lay(design: &Design, page: (f32, f32)) -> Sheet {
    let used_by_people =
        |i: usize| design.users(i).iter().any(|u| matches!(design.things[*u].is, Is::People(_)));
    let used = |i: usize| design.things.iter().any(|t| t.feeds.contains(&i));
    let has_part = |i: usize| !design.children(i).is_empty() || !design.users(i).is_empty();
    let all = design.is_bare();
    let mut columns: [Vec<usize>; 5] = Default::default();
    for (i, thing) in design.things.iter().enumerate() {
        let column = match thing.is {
            Is::People(_) => 0,
            Is::Service if used_by_people(i) => 1,
            Is::Service => 2,
            // What carries nothing and is needed by nobody has no part in this.
            Is::Machine(_) if all || has_part(i) => 3,
            Is::Power(_) | Is::Line if used(i) => 4,
            _ => continue,
        };
        columns[column].push(i);
    }
    let names = ["Who", "What they use", "What that needs", "Where it runs", "Power"];
    let mut best: Option<(f32, Sheet)> = None;
    for cap in [380., 480., 600., 760., 960., 1300., 1900., 2800.] {
        let mut sheet = Sheet::default();
        let (mut x, mut deepest) = (0., 0f32);
        for (n, own) in columns.iter().enumerate() {
            // A heading over nothing says nothing.
            if own.is_empty() {
                continue;
            }
            let wide = WIDTHS[n];
            let mut own = own.clone();
            if matches!(n, 1 | 2) {
                own.sort_by_key(|i| (group_at(design, *i), *i));
            }
            let (from, mut y, mut group) = (x, 34., "");
            for thing in own {
                let next = design.things[thing].group;
                let heads = matches!(n, 1 | 2) && next != group;
                let tall = match n {
                    0 => 46.,
                    3 => 40.,
                    4 => 34.,
                    _ => ROW,
                };
                let lead = if heads { HOST + if y > 34. { 6. } else { 0. } } else { 0. };
                if y + lead + tall > cap {
                    (x, y) = (x + wide + 14., 34.);
                }
                if heads {
                    y += if y > 34. { 6. } else { 0. };
                    group = next;
                    let at = [x, y, wide, HOST];
                    sheet.spots.push(Spot { thing, part: Part::Head, at });
                    y += HOST;
                }
                let part = match n {
                    0 => Part::People,
                    3 => Part::Foot,
                    4 => Part::Beam,
                    _ => Part::Row(0),
                };
                sheet.spots.push(Spot { thing, part, at: [x, y, wide, tall] });
                y += tall + if matches!(n, 0 | 3 | 4) { 6. } else { 0. };
                deepest = deepest.max(y);
            }
            sheet.titles.push((names[n].into(), [from, 6.], x + wide - from));
            x += wide + GAP;
        }
        sheet.size = ((x - GAP).max(WIDE), deepest.max(ROW));
        let scale = (page.0 / sheet.size.0).min(page.1 / sheet.size.1);
        if best.as_ref().is_none_or(|b| scale > b.0) {
            best = Some((scale, sheet));
        }
    }
    let mut sheet = best.map(|b| b.1).unwrap_or_default();
    for (i, thing) in design.things.iter().enumerate() {
        if thing.is == Is::Host {
            continue;
        }
        let machine = design.machine(i);
        if thing.is == Is::Service && machine != i {
            sheet.joins.push((i, machine));
        }
        for need in thing.needs.iter().flat_map(|n| &n.any).chain(&thing.feeds) {
            // What runs others is where its machine is.
            let to = if design.things[*need].is == Is::Host { design.machine(*need) } else { *need };
            sheet.joins.push((i, to));
        }
    }
    sheet
}

/// The heading over the first of a group.
pub fn head(design: &Design, thing: usize) -> &'static str {
    Group::find(design.things[thing].group).unwrap_or(Group::Other).label()
}

/// Where the group of a thing is among all.
fn group_at(design: &Design, thing: usize) -> usize {
    Group::ALL.iter().position(|g| g.slug() == design.things[thing].group).unwrap_or(usize::MAX)
}
