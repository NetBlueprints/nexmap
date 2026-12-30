//! What a plan shows of its picture, without the rest. A page that was cropped is still whole in
//! the design, so that all of it can come back. Whoever gets a copy gets only the part that is
//! shown, and it can be thrown away here for good.
//!
//! The cutting itself is not done here, as it reads pictures: `nexmap_picture::cut` does.

use std::collections::HashMap;

use nexmap_model::{Document, FloorPlan, Id, Picture, Point};

use crate::{Refusal, plans};

/// A picture of which not all is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Partly {
    pub plan: Id,
    pub picture: Picture,
    /// The corners of the sheet, counted in widths of the picture.
    pub corners: [[f64; 2]; 4],
}

/// What was cut out of one, as it lies on the sheet, and where that is: left, top, width and height,
/// counted so that the sheet is from zero to one.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub picture: Picture,
    pub place: [f64; 4],
}

fn partly(doc: &Document, plan: &FloorPlan) -> Option<Partly> {
    let lies = plan.picture.as_ref()?;
    let picture = doc.picture_or_drawing(&lies.picture_id)?;
    let (width, height) = (f64::from(picture.width), f64::from(picture.height));
    let sheet = [(0., 0.), (plan.width, 0.), (plan.width, plan.height), (0., plan.height)];
    let corners = sheet.map(|(x, y)| lies.from_plan(Point { x, y })).map(|p| [p.x / width, p.y / width]);
    plan.hides_some((width, height)).then(|| Partly { plan: plan.id.clone(), picture, corners })
}

/// The picture of a plan, when not all of it is shown.
pub fn of(doc: &Document, plan: &Id) -> Option<Partly> {
    partly(doc, doc.floor_plans.get(plan.as_str())?)
}

/// Puts what was cut out in the place of the picture it came from. All looks as before. `None`
/// when nothing of it was on the sheet, and then there is no picture any more.
pub fn keep_only(doc: &mut Document, whole: &Partly, cut: Option<&Cut>) -> Result<(), Refusal> {
    let plan = doc.floor_plans.get(whole.plan.as_str()).ok_or(Refusal::NoPlan)?;
    // It may have been moved, or be another one, since somebody began to cut it.
    if partly(doc, plan).as_ref() != Some(whole) {
        return Err(Refusal::NoPicture);
    }
    let Some(cut) = cut else { return plans::remove_picture(doc, &whole.plan) };
    let mut without = doc.clone();
    without.floor_plans.update(whole.plan.as_str(), |p| p.picture = None);
    without.room_for([&cut.picture])?;
    let [x, y, wide, _] = cut.place;
    doc.add_picture(&cut.picture);
    doc.floor_plans.update(whole.plan.as_str(), |p| {
        let Some(lies) = &mut p.picture else { return };
        (lies.x, lies.y) = (x * p.width, y * p.height);
        lies.scale = wide * p.width / f64::from(cut.picture.width);
        lies.turn = None;
        lies.picture_id = cut.picture.id.clone();
    });
    Ok(())
}

/// A copy of the design in which every plan has only what it shows. One that `cut` can do nothing
/// with loses its picture: better none than all of it.
pub fn only_shown(doc: &Document, mut cut: impl FnMut(&Partly) -> Option<Cut>) -> Document {
    let mut out = doc.clone();
    let mut done: HashMap<(Id, String), Option<Cut>> = HashMap::new();
    let plans: Vec<Id> = doc.floor_plans.iter().map(|p| p.id.clone()).collect();
    for plan in plans {
        let Some(whole) = of(doc, &plan) else { continue };
        let key = (whole.picture.id.clone(), format!("{:?}", whole.corners));
        let cut = done.entry(key).or_insert_with(|| cut(&whole));
        if keep_only(&mut out, &whole, cut.as_ref()).is_err() {
            let _ = plans::remove_picture(&mut out, &plan);
        }
    }
    out
}
