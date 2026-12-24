//! A small plan of the rack with the camera going round it. Each stop on the
//! ring is a view to go to.

use std::f32::consts::{FRAC_PI_2, PI};

use gpui_kit::{component::ActiveTheme as _, *};
use nexmap_rack::solid::Outlook;

use super::super::{bits::key, view::RackDesigner};
use crate::theme::Signal;

const SIZE: f32 = 86.;
const RING: f32 = 33.;
const STOP: f32 = 18.;

/// The turn of each stop, the tilt to go with it, and what it is called.
fn stops() -> [(&'static str, f32, f32); 8] {
    let (yaw, pitch) = Outlook::Corner.angles();
    let square = |o: Outlook| o.angles();
    let (front, rear, left, right) =
        (square(Outlook::Front), square(Outlook::Rear), square(Outlook::Left), square(Outlook::Right));
    [
        ("Front", front.0, front.1),
        ("Front right corner", yaw, pitch),
        ("Right side", right.0, right.1),
        ("Rear right corner", PI - yaw, pitch),
        ("Rear", rear.0, rear.1),
        ("Rear left corner", yaw - PI, pitch),
        ("Left side", left.0, left.1),
        ("Front left corner", -yaw, pitch),
    ]
}

/// Where a bearing is on the ring. The front of the rack is at the bottom.
fn on_ring(yaw: f32, radius: f32) -> (f32, f32) {
    let angle = FRAC_PI_2 - yaw;
    (SIZE / 2. + angle.cos() * radius, SIZE / 2. + angle.sin() * radius)
}

fn apart(a: f32, b: f32) -> f32 {
    ((a - b + PI).rem_euclid(2. * PI) - PI).abs()
}

impl RackDesigner {
    pub(super) fn render_compass(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (yaw, _) = {
            let eye = self.space.eye.borrow();
            (eye.to.yaw, eye.to.pitch)
        };
        let theme = cx.theme();
        let (line, ink, muted, ground) =
            (theme.border, theme.foreground, theme.muted_foreground, theme.muted);
        let spark = Signal::of(cx).spark;
        let eye = self.space.eye.clone();
        let shown = stops();
        div()
            .id("room-compass")
            .role(Role::Group)
            .aria_label("Where to look from")
            .relative()
            .size(px(SIZE))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let at = |(x, y): (f32, f32)| bounds.origin + point(px(x), px(y));
                        let ring = Bounds::centered_at(bounds.center(), size(px(RING * 2.), px(RING * 2.)));
                        window.paint_quad(outline(ring, line, BorderStyle::Solid).corner_radii(px(RING)));
                        // The rack from above, with a heavy front edge.
                        let plan = Bounds::centered_at(bounds.center(), size(px(18.), px(25.)));
                        window.paint_quad(
                            fill(plan, ground)
                                .border_widths(px(1.))
                                .border_color(muted)
                                .corner_radii(px(1.5)),
                        );
                        let front = Bounds {
                            origin: point(plan.left(), plan.bottom() - px(3.)),
                            size: size(plan.size.width, px(3.)),
                        };
                        window.paint_quad(fill(front, ink));
                        // The camera, and what it takes in.
                        let yaw = eye.borrow().now.yaw;
                        let (cx, cy) = on_ring(yaw, RING);
                        let mut view = PathBuilder::fill();
                        view.move_to(at((cx, cy)));
                        for side in [-0.36f32, 0.36] {
                            let (sin, cos) = (yaw + side).sin_cos();
                            view.line_to(at((cx - sin * 27., cy - cos * 27.)));
                        }
                        view.close();
                        if let Ok(view) = view.build() {
                            window.paint_path(view, spark.opacity(0.16));
                        }
                        let dot = Bounds::centered_at(at((cx, cy)), size(px(9.), px(9.)));
                        window.paint_quad(fill(dot, spark).corner_radii(px(4.5)));
                    },
                )
                .absolute()
                .inset_0(),
            )
            .children(shown.into_iter().map(|(name, turn, tilt)| {
                let on = apart(turn, yaw) < 0.06;
                let (x, y) = on_ring(turn, RING);
                let small = turn.sin().abs() > 0.1 && turn.cos().abs() > 0.1;
                let side = if small { 3. } else { 5. };
                div()
                    .id(key("room-stop", name))
                    .role(Role::Button)
                    .aria_label(name)
                    .aria_selected(on)
                    .tab_index(0)
                    .absolute()
                    .left(px(x - STOP / 2.))
                    .top(px(y - STOP / 2.))
                    .size(px(STOP))
                    .rounded_full()
                    .border_1()
                    .border_color(gpui_kit::transparent_black())
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|el| el.bg(ground))
                    .focus_visible(|el| el.border_color(spark))
                    .tooltip(move |window, cx| component::tooltip::Tooltip::new(name).build(window, cx))
                    .child(if on {
                        div()
                    } else {
                        div().size(px(side)).rounded_full().bg(muted.opacity(0.8))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to_stop(turn, tilt, cx)))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{FRAC_PI_2, PI, SIZE, apart, on_ring};

    #[test]
    fn the_front_is_at_the_foot_of_the_plan() {
        let (x, y) = on_ring(0., 30.);
        assert!((x - SIZE / 2.).abs() < 1e-3 && y > SIZE / 2.);
        let (x, _) = on_ring(FRAC_PI_2, 30.);
        assert!(x > SIZE / 2.);
        assert!(apart(PI, -PI) < 1e-3 && apart(3., -3.) < 0.4);
    }
}
