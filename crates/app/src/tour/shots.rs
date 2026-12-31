use gpui_kit::{AnyView, App, AppContext as _, Window, component::ThemeMode};

use super::{DIAGRAM, FLOORS, MOTION, MOVES, PORTS, RACKS, SERVICES, TASKS, Tour};
use crate::{
    frames::Shot,
    settings::{self, TextSize},
    shell::Shell,
};

/// A tour at one of its steps, counted from 0, and whether what the step asks for is done.
fn at(
    tour: &'static Tour,
    step: usize,
    done: bool,
    text: TextSize,
) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone + 'static {
    move |window, cx| {
        cx.set_reduce_motion(true);
        let dark = cx.global::<gpui_kit::component::Theme>().is_dark();
        settings::change(cx, |s| {
            s.text = text;
            s.look = if dark { crate::intro::Look::Dark } else { crate::intro::Look::Light };
        });
        let shell = cx.new(|cx| Shell::over(nexmap_model::Document::new(""), window, cx));
        let later = shell.clone();
        window.defer(cx, move |window, cx| {
            later.update(cx, |shell, cx| shell.take_tour(Some(tour), window, cx));
            for next in 1..=step {
                let (later, turn) = (later.clone(), next == step);
                window.defer(cx, move |window, cx| {
                    let Some(card) = later.read(cx).tour().cloned() else { return };
                    card.update(cx, |card, cx| card.go(1, cx));
                    let act = card.read(cx).step().and_then(|s| s.try_it.as_ref()).map(|t| t.act);
                    if let Some(act) = act.filter(|_| done && turn) {
                        crate::motion::next_frame(window, move |window, cx| {
                            later.update(cx, |shell, cx| act(shell, window, cx));
                        });
                    }
                });
            }
        });
        shell.into()
    }
}

pub fn shots() -> Vec<Shot> {
    let (full, small) = ((1280., 820.), (880., 600.));
    let mut shots = Vec::new();
    for (name, tour) in [
        ("diagram", &DIAGRAM),
        ("racks", &RACKS),
        ("services", &SERVICES),
        ("news", &PORTS),
        ("tasks", &TASKS),
        ("motion", &MOTION),
        ("floors", &FLOORS),
        ("moves", &MOVES),
    ] {
        for step in 0..tour.steps.len() {
            let name = format!("tour-{name}-{}", step + 1);
            shots.extend(Shot::both(&name, full.0, full.1, at(tour, step, false, TextSize::Normal)));
            let name = format!("{name}-small");
            shots.push(Shot {
                name,
                mode: ThemeMode::Light,
                width: small.0,
                height: small.1,
                build: Box::new(at(tour, step, false, TextSize::Larger)),
            });
        }
    }
    shots.extend(Shot::both("tour-diagram-done", full.0, full.1, at(&DIAGRAM, 4, true, TextSize::Normal)));
    shots
}
