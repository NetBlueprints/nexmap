//! Another name for a device or a rack, typed where it stands on the plan.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState, SelectAll},
    },
    *,
};
use nexmap_ground::placing;
use nexmap_model::{Id, SpotKind};

use super::view::Floors;
use crate::{motion, ui::Held};

/// Something on the plan that is getting another name.
pub(super) struct Calling {
    spot: Id,
    input: Entity<InputState>,
    shown: Held,
    _heard: Subscription,
}

const WIDE: f32 = 200.;

impl Floors {
    /// Opens a field under what is chosen, with its name in it.
    pub fn rename_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let one = if let [one] = self.picked.as_slice() { self.spot(one) } else { None };
        let Some((spot, what)) = one.map(|s| (s.id.clone(), s.what.clone())) else {
            return self.refuse("Choose one thing to give it another name.", cx);
        };
        let name = match what.kind {
            SpotKind::Rack => self.doc.racks.get(what.id.as_str()).map(|r| r.name.clone()),
            _ => self.doc.devices.get(what.id.as_str()).map(|d| d.name.clone()),
        };
        let Some(name) = name else { return };
        let input = cx.new(|cx| {
            InputState::new(window, cx).default_value(name).placeholder(placing::name(&self.doc, &what))
        });
        let heard = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                this.focus.focus(window, cx);
                this.take_name(cx);
            }
            InputEvent::Blur => this.take_name(cx),
            _ => {}
        });
        let shown = Held::in_field(&input, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
        motion::next_frame(window, |window, cx| window.dispatch_action(Box::new(SelectAll), cx));
        self.calling = Some(Calling { spot, input, shown, _heard: heard });
        self.follow = true;
        cx.notify();
    }

    fn take_name(&mut self, cx: &mut Context<Self>) {
        let Some(Calling { spot, input, shown, .. }) = self.calling.take() else { return };
        cx.notify();
        let Some(what) = self.spot(&spot).map(|s| s.what.clone()) else { return };
        let Some(name) = shown.typed(&input, cx).map(|name| name.trim().to_owned()) else { return };
        if name.is_empty() {
            return;
        }
        let id = what.id.as_str();
        if what.kind == SpotKind::Rack {
            if self.doc.racks.get(id).is_some_and(|r| r.name != name) {
                self.change("Rename rack", cx, |doc| {
                    doc.racks.update(id, |r| r.name = name);
                    Ok(())
                });
            }
        } else if self.doc.devices.get(id).is_some_and(|d| d.name != name) {
            self.change("Rename device", cx, |doc| {
                doc.devices.update(id, |d| d.name = name);
                Ok(())
            });
        }
    }

    pub(super) fn calling_field(&self, cx: &App) -> Option<Div> {
        let calling = self.calling.as_ref()?;
        let spot = self.spot(&calling.spot)?;
        let (x, y) = self.eye.over(spot.at());
        let under = self.footprint(self.open_plan()?, &spot.what).map_or(0., |(_, deep)| deep / 2.);
        let (w, h) = self.size;
        let left = (x as f32 - WIDE / 2.).clamp(8., (w - WIDE - 8.).max(8.));
        let top = (y as f32 + (under * self.eye.scale) as f32 + 14.).clamp(56., (h - 40.).max(56.));
        let theme = cx.theme();
        Some(
            div()
                .debug_selector(|| "spot-name".into())
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(WIDE))
                .occlude()
                .rounded(px(4.))
                .bg(theme.background)
                .shadow_md()
                .child(Input::new(&calling.input).small().aria_label("Name")),
        )
    }
}
