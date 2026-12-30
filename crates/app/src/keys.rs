//! Keyboard shortcuts, and the actions that work everywhere in the app.

use std::rc::Rc;

use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate, actions};

actions!(
    app,
    [
        Save,
        GoHome,
        NewProject,
        NewDiagram,
        NewRackDesign,
        NewServices,
        NewFloors,
        StartExample,
        OpenFile,
        OpenDiagram,
        OpenRacks,
        OpenServices,
        OpenFloors,
        ShowOnFloor,
        GoBack,
        AddRackGear,
        OpenPalette,
        OpenSettings,
        SaveSettings,
        ReadSettings,
        Present,
        ShowOutline,
        ShowHistory,
        CompareFile,
        EditLogo,
        TakeTour,
        TourNews,
        ReadGuide,
        ShowShortcuts,
        ShowGlossary,
        ShowAbout,
        ShowNews,
        CheckForUpdates,
        ReportProblem,
        ToggleSound,
        ToggleMotion,
        ToggleTheme,
        ToggleFullScreen,
        Minimise,
        Zoom,
        HideApp,
        HideOthers,
        ShowAll,
        CloseWindow,
        Quit,
    ]
);

/// Binds shortcuts within one context. `secondary-` means Command on a Mac and
/// Control elsewhere. A shortcut that cannot be read is reported and skipped.
pub fn bind<const N: usize>(cx: &mut App, context: &str, keys: [(&str, Box<dyn Action>); N]) {
    let within = match KeyBindingContextPredicate::parse(context) {
        Ok(within) => Rc::new(within),
        Err(error) => {
            eprintln!("nexmap: could not read the shortcut context {context}: {error}");
            return;
        }
    };
    let bindings: Vec<KeyBinding> = keys
        .into_iter()
        .filter_map(|(keys, action)| {
            KeyBinding::load(keys, action, Some(within.clone()), false, None, cx)
                .inspect_err(|error| eprintln!("nexmap: could not read the shortcut {keys}: {error}"))
                .ok()
        })
        .collect();
    cx.bind_keys(bindings);
}
