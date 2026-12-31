//! Only what a floor shows of its page. The page stays whole in the project, so that more of it can
//! be shown again, and goes to nobody else: what is given away is cut here first. Whoever wants to
//! can throw the rest away for good.

use gpui_kit::*;
use nexmap_ground::{
    part::{self, Cut, Partly},
    picture, plans,
};
use nexmap_model::Document;
use nexmap_picture::{Part, PictureError};

use super::view::Floors;
use crate::{
    audio::{self, Sound},
    running::plan::confirm,
};

fn cut(whole: &Partly) -> Result<Option<Cut>, PictureError> {
    let sound = picture::is_sound(&whole.picture);
    let bytes = nexmap_picture::embedded(&whole.picture.href).filter(|_| sound);
    let Some((cut, place)) =
        nexmap_picture::cut(&bytes.ok_or(PictureError::Damaged)?, Part { corners: whole.corners })?
    else {
        return Ok(None);
    };
    let picture = picture::keep(&cut.href, cut.width, cut.height).ok_or(PictureError::Damaged)?;
    Ok(Some(Cut { picture, place: [place.x, place.y, place.width, place.height] }))
}

/// A design for somebody else: under each floor is only what it shows. It may take a while.
pub fn only_shown(doc: &Document) -> Document {
    part::only_shown(doc, |whole| cut(whole).ok().flatten())
}

impl Floors {
    /// Asks before the rest of a page is thrown away.
    pub(super) fn ask_to_cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(whole) = self.plan.as_ref().and_then(|id| part::of(&self.doc, id)) else { return };
        let shares = |p: &&nexmap_model::FloorPlan| {
            p.id != whole.plan && p.picture.as_ref().is_some_and(|lies| lies.picture_id == whole.picture.id)
        };
        let words = match self.doc.floor_plans.iter().find(shares) {
            Some(other) => format!(
                "This floor keeps only the part that is shown. {} shows a part of the same page, so the whole page stays in the project for that.",
                plans::told_apart(&self.doc, other)
            ),
            None => "Only the part that is shown stays in the project. What lies outside it goes with the next save. What is covered or hidden inside it stays: to be rid of that, take the page in as a JPEG or a screenshot. Undo brings it back as long as the project is open, and versions saved before still have it.".to_owned(),
        };
        let go = |this: &mut Self, cx: &mut Context<Self>| this.keep_only_the_part(cx);
        confirm("Throw the rest of the page away?".into(), words, "Throw it away", go, window, cx);
    }

    /// Does it. The page is cut aside, and what one sees stays the same.
    pub fn keep_only_the_part(&mut self, cx: &mut Context<Self>) {
        let Some(whole) = self.plan.as_ref().and_then(|id| part::of(&self.doc, id)) else { return };
        let own = whole.clone();
        let work = cx.background_spawn(async move { cut(&own) });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |this, cx| {
                let cut = match done {
                    Ok(cut) => cut,
                    Err(why) => return this.refuse(format!("The page is as it was. {why}"), cx),
                };
                let was = this.doc.floor_plans.get(whole.plan.as_str()).and_then(|p| p.picture.clone());
                let label = "Throw the rest of the page away";
                if this.change(label, cx, |doc| part::keep_only(doc, &whole, cut.as_ref())).is_none() {
                    return;
                }
                if let Some(was) = was {
                    this.stands_in(&was, cx);
                }
                audio::play(Sound::Delete, cx);
                this.say_done("Only the part that is shown is in the project now.", cx);
            });
        })
        .detach();
    }
}
