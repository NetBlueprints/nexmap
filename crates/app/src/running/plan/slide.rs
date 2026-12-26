//! The plan by itself, for showing it to other people: nothing round it, and nothing in it
//! that can be changed.

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use gpui_kit::*;
use nexmap_model::Document;
use nexmap_running::plan::{self, Arranged, Design, Sheet};

use super::{
    own::Pictures,
    paint::{self, Eye, Kept, Scene},
};
use crate::editor::sprites::Sprites;

pub struct PlanSlide {
    design: Design,
    sheet: Sheet,
    direction: Arranged,
    eye: Eye,
    fits: bool,
    size: (f32, f32),
    kept: Rc<RefCell<Kept>>,
    sprites: Rc<RefCell<Sprites>>,
    pictures: Rc<RefCell<Pictures>>,
}

impl PlanSlide {
    pub fn new(document: &Document, direction: Arranged) -> Self {
        let design = Design::new(document);
        Self {
            sheet: plan::lay(&design, direction, plan::PAGE),
            design,
            direction,
            eye: Eye { scale: 1., at: (0., 0.) },
            fits: true,
            size: (0., 0.),
            kept: Rc::default(),
            sprites: Rc::default(),
            pictures: Rc::default(),
        }
    }

    /// All of it, as large as it goes.
    fn fitted(&self) -> Eye {
        const GAP: f32 = 40.;
        let ((w, h), (wide, high)) = (self.size, self.sheet.size);
        let scale = ((w - GAP * 2.) / wide.max(1.)).min((h - GAP * 2.) / high.max(1.)).clamp(0.05, 1.8);
        Eye { scale, at: ((w - wide * scale) / 2., (h - high * scale) / 2.) }
    }

    /// Goes closer, or moves, as the wheel does on the diagram.
    pub fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let by = event.delta.pixel_delta(px(20.));
        if event.modifiers.secondary(cx) || event.modifiers.control {
            let at: (f32, f32) = (event.position.x.into(), event.position.y.into());
            let on = self.eye.back(at);
            let scale = (self.eye.scale * (f32::from(by.y) * 0.004).exp()).clamp(0.05, 4.);
            self.eye = Eye { scale, at: (at.0 - on.0 * scale, at.1 - on.1 * scale) };
        } else {
            self.eye.at.0 += f32::from(by.x);
            self.eye.at.1 += f32::from(by.y);
        }
        self.fits = false;
        cx.notify();
    }

    pub fn fit(&mut self) {
        self.fits = true;
    }
}

impl Render for PlanSlide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let before = this.clone();
        canvas(
            move |bounds, _, cx| {
                before.update(cx, |this, _| {
                    this.size = (bounds.size.width.into(), bounds.size.height.into());
                    if this.fits {
                        this.eye = this.fitted();
                    }
                });
            },
            move |bounds, (), window, cx| {
                this.update(cx, |this, cx| {
                    let scene = Scene {
                        design: &this.design,
                        sheet: &this.sheet,
                        direction: this.direction,
                        eye: this.eye,
                        chosen: None,
                        also: &[],
                        hover: None,
                        ties: None,
                        ask: None,
                        found: &HashSet::new(),
                        drop: None,
                        joining: None,
                    };
                    paint::paint(&scene, &this.kept, (&this.sprites, &this.pictures), bounds, window, cx);
                });
            },
        )
        .size_full()
    }
}
