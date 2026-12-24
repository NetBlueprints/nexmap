//! What helps to understand a problem: the version, the system and the graphics card.

use std::{env, fs};

use gpui_kit::{App, Window};
use nexmap_update::Install;

use super::Private;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Names and values, in the order they are shown.
    lines: Vec<(&'static str, String)>,
}

impl Facts {
    /// `install` is left out if it is not known yet.
    pub fn gather(install: Option<&Install>, window: &Window, cx: &App) -> Self {
        let private = Private::here();
        let graphics = window.gpu_specs().map(|gpu| {
            let driver = [gpu.driver_name, gpu.driver_info].join(" ");
            let how = if gpu.is_software_emulated { ", drawn by the processor" } else { "" };
            format!("{} ({}){how}", gpu.device_name, driver.trim())
        });
        let linux = cfg!(target_os = "linux");
        Self::new(
            install.map(Install::label),
            system(cx.compositor_name()),
            linux
                .then(|| fs::read_to_string("/etc/os-release").ok())
                .flatten()
                .and_then(|t| distribution(&t)),
            linux.then(|| env::var("XDG_CURRENT_DESKTOP").ok()).flatten(),
            graphics,
            &private,
        )
    }

    pub(super) fn new(
        install: Option<&str>,
        system: &str,
        distribution: Option<String>,
        desktop: Option<String>,
        graphics: Option<String>,
        private: &Private,
    ) -> Self {
        // These come from elsewhere, so they are kept to one short, clean line.
        let clean = |text: String| {
            let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(160).collect();
            Some(private.out_of(text.trim())).filter(|text| !text.is_empty())
        };
        let lines = [
            ("Version", Some(env!("CARGO_PKG_VERSION").to_owned())),
            // One of the form's own answers.
            ("System", Some(system.to_owned())),
            ("Processor", Some(env::consts::ARCH.to_owned())),
            ("Distribution", distribution.and_then(clean)),
            ("Desktop", desktop.and_then(clean)),
            ("Installed from", install.map(str::to_owned)),
            ("Graphics", graphics.and_then(clean)),
        ];
        Self { lines: lines.into_iter().filter_map(|(name, value)| Some((name, value?))).collect() }
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|(name, value)| format!("{name}: {value}\n")).collect()
    }
}

/// The answer in the form's list that suits this computer.
fn system(session: &str) -> &'static str {
    match session {
        _ if cfg!(target_os = "macos") => "macOS",
        _ if cfg!(windows) => "Windows",
        "X11" => "Linux (X11)",
        _ => "Linux (Wayland)",
    }
}

fn distribution(release: &str) -> Option<String> {
    let name = release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
    Some(name.trim_matches(['"', '\'']).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_leave_out_people_and_what_is_not_known() {
        let private = Private::new(["/home/robin".to_owned()], ["robin".to_owned()]);
        let facts = Facts::new(
            Some("AppImage"),
            "Linux (X11)",
            distribution("NAME=x\nPRETTY_NAME=\"Example OS 4 of Robin\"\n"),
            None,
            Some("Card\nIn: a trap".into()),
            &private,
        );
        let text = facts.text();
        assert!(
            text.contains("Distribution: Example OS 4 of \u{2026}\n")
                && text.contains("System: Linux (X11)\n")
        );
        assert!(text.contains("Graphics: Card In: a trap\n") && !text.contains("Desktop"));
    }

    #[test]
    fn the_form_offers_every_system_we_name() {
        let form = include_str!("../../../../.github/ISSUE_TEMPLATE/bug.yml");
        for name in ["Linux (Wayland)", "Linux (X11)", "macOS", "Windows"] {
            assert!(form.contains(name), "{name}");
        }
    }
}
