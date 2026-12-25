//! Projects from the web app: saying why they stay out, and asking about a file that
//! does not say where it is from.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
    },
    *,
};
use nexmap_library::{Error, LeftOut, Library, ScanReport};
use serde_json::{Value, json};

use crate::shell::Shell;

/// The files in the library folder a person has been told of, so that it is said once.
const TOLD: &str = "toldOfWebFiles";

fn name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Asks whether a file that looks like a web project is a desktop one after all. `then`
/// runs if the person says so.
pub fn ask(
    path: &Path,
    then: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let (shell, then, name) = (cx.weak_entity(), Rc::new(then), name(path));
    window.open_dialog(cx, move |dialog, _, cx| {
        let (shell, then) = (shell.clone(), then.clone());
        dialog
            .title("This looks like a web project")
            .w(px(480.))
            .child(
                div()
                    .pt_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "{name} was most likely made with the NexMap web app. Projects from the web app and from NexMap for the desktop do not work with each other. If it is from there, open it in the web app."
                    ))
                    .child(
                        "If you saved it with an early version of NexMap for the desktop, it is a desktop project and opens here.",
                    ),
            )
            .footer(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(Button::new("origin-ours").outline().label("It is a desktop project").on_click(
                        move |_, window, cx| {
                            window.close_dialog(cx);
                            let _ = shell.update(cx, |shell, cx| then(shell, window, cx));
                        },
                    ))
                    .child(
                        Button::new("origin-cancel")
                            .primary()
                            .label("Do not open it")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    });
}

/// What to say about files a scan has left out. `None` if there are none.
pub fn left_out(files: &[LeftOut]) -> Option<(&'static str, String)> {
    let first = files.first()?;
    let (title, about) = match files.len() {
        1 => ("A web project was left out", format!("{} is not in your library.", name(&first.path))),
        n => (
            "Web projects were left out",
            format!("{n} files are not in your library, {} first.", name(&first.path)),
        ),
    };
    let why = "Projects from the NexMap web app and from NexMap for the desktop do not work with each other.";
    let way = if files.iter().any(|f| f.unclear) {
        " If one of them is a desktop project after all, use Open a file and say so."
    } else {
        ""
    };
    Some((title, format!("{about} {why}{way}")))
}

/// Says where a file is kept as it was before NexMap brought it up to date or repaired it.
pub fn kept(original: &Path) -> String {
    format!("The file as it was before is kept beside it, as {}.", name(original))
}

/// The files a scan has left out that the person has not been told of yet.
pub fn not_told(library: &mut Library, report: &ScanReport) -> Result<Vec<LeftOut>, Error> {
    let text = |path: &PathBuf| path.to_string_lossy().into_owned();
    let told: BTreeSet<String> = match library.setting(TOLD)? {
        Some(Value::Array(paths)) => paths.iter().filter_map(|p| Some(p.as_str()?.to_owned())).collect(),
        _ => BTreeSet::new(),
    };
    let now: BTreeSet<String> = report.left_out.iter().map(|f| text(&f.path)).collect();
    if now != told {
        library.set_setting(TOLD, &json!(now))?;
    }
    Ok(report.left_out.iter().filter(|f| !told.contains(&text(&f.path))).cloned().collect())
}

#[cfg(test)]
mod tests {
    // Not all of it: the kit has a `test` of its own.
    use super::{LeftOut, PathBuf, left_out};

    #[test]
    fn a_way_on_is_named_only_where_there_is_one() {
        let file = |name: &str, unclear| LeftOut { path: PathBuf::from("files").join(name), unclear };
        assert_eq!(left_out(&[]), None);
        let (_, words) = left_out(&[file("a.nexmap", false)]).expect("words");
        assert!(words.starts_with("a.nexmap") && words.contains("web app") && !words.contains("Open a file"));
        let (_, words) = left_out(&[file("a.nexmap", false), file("b.nexmap", true)]).expect("words");
        assert!(words.starts_with("2 files") && words.contains("Open a file"));
    }
}
