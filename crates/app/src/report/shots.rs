use gpui_kit::{AnyView, App, AppContext as _, Window};
use nexmap_model::Document;
use nexmap_plan::templates;

use super::{Facts, Form, Private, Report};
use crate::{frames::Shot, shell::Shell};

const NOTE: &str = "Version: 1.2.0
It said: index out of bounds: the len is 3 but the index is 3
In: crates/engine/src/rules.rs, line 212";

pub fn shots() -> Vec<Shot> {
    let open = |crash: bool| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            cx.set_reduce_motion(true);
            let document = templates::build("small-office").unwrap_or_else(|| Document::new(""));
            let shell = cx.new(|cx| Shell::over(document, window, cx));
            let facts = Facts::new(
                Some("AppImage"),
                "Linux (Wayland)",
                Some("Example Linux 42".into()),
                Some("Example desktop".into()),
                Some("Example graphics card (example driver 25.1)".into()),
                &Private::default(),
            );
            let report = cx.new(|cx| {
                let mut report = Report::new(&facts, crash.then_some(NOTE), window, cx);
                if !crash {
                    let form = Form {
                        happened: "The names of my zones are hard to read in the blueprint look.".into(),
                        steps: "1. Draw a zone\n2. Press B".into(),
                        ..report.form(cx)
                    };
                    report.write(form, window, cx);
                }
                report
            });
            shell.update(cx, |shell, cx| shell.put_over(report, window, cx));
            shell.into()
        }
    };
    let mut shots = Vec::new();
    shots.extend(Shot::both("report", 1440., 900., open(false)));
    shots.extend(Shot::both("report-crash", 1440., 900., open(true)));
    shots.extend(Shot::both("report-small", 880., 600., open(false)));
    shots
}
