//! Shortcuts as they are now: the usual ones, with the person's own in their place.

use std::{collections::BTreeMap, rc::Rc};

use gpui_kit::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, KeyBindingMetaIndex, Keystroke, Modifiers,
};

use crate::palette::commands::{Command, Scope};

/// Marks a shortcut the person chose.
const OWN: KeyBindingMetaIndex = KeyBindingMetaIndex(77);

/// The usual shortcuts that are out of use, to put back when a choice is taken away.
#[derive(Default)]
struct SetAside(Vec<KeyBinding>);

impl Global for SetAside {}

/// Puts the person's choices in place of the usual shortcuts. Everything bound since
/// the last time is kept.
pub fn apply(own: &BTreeMap<String, String>, cx: &mut App) {
    let set_aside = std::mem::take(&mut cx.default_global::<SetAside>().0);
    if own.is_empty() && set_aside.is_empty() && !has_own(cx) {
        return;
    }
    let bound: Vec<KeyBinding> = cx.key_bindings().borrow().bindings().cloned().collect();
    let usual = bound.into_iter().filter(|b| b.meta() != Some(OWN)).chain(set_aside);
    // Shortcuts of the components we build on are not ours to change.
    let changed = |b: &KeyBinding| own.contains_key(b.action().name());
    let (aside, kept): (Vec<_>, Vec<_>) = usual.partition(changed);
    let chosen: Vec<KeyBinding> = own
        .iter()
        .filter_map(|(name, keys)| Some((Command::named(name)?, read(keys, cx)?)))
        .filter_map(|(command, keys)| bind(command, &keys, cx))
        .collect();
    cx.clear_key_bindings();
    cx.bind_keys(kept.into_iter().chain(chosen));
    cx.set_global(SetAside(aside));
    crate::menus::refresh(cx);
}

fn has_own(cx: &App) -> bool {
    cx.key_bindings().borrow().bindings().any(|b| b.meta() == Some(OWN))
}

/// Reads keys as they are stored, such as "ctrl-shift-k".
pub fn read(keys: &str, cx: &App) -> Option<Keystroke> {
    Keystroke::parse_with_os(keys, cx.platform_info().os).ok()
}

/// Keys as they are stored.
pub fn write(keys: &Keystroke, cx: &App) -> String {
    keys.unparse(cx.platform_info().os)
}

fn bind(command: &Command, keys: &Keystroke, cx: &App) -> Option<KeyBinding> {
    let mut within = KeyBindingContextPredicate::parse(command.context()).ok()?;
    if types_a_letter(keys) {
        // It must never take a letter from someone who is typing.
        let typing = KeyBindingContextPredicate::Identifier("Input".into());
        within = KeyBindingContextPredicate::And(
            Box::new(within),
            Box::new(KeyBindingContextPredicate::Not(Box::new(typing))),
        );
    }
    let bound =
        KeyBinding::load(&write(keys, cx), (command.action)(), Some(Rc::new(within)), false, None, cx);
    bound.ok().map(|b| b.with_meta(OWN))
}

/// Whether keys could be part of ordinary typing.
fn types_a_letter(keys: &Keystroke) -> bool {
    let Modifiers { control, alt, platform, .. } = keys.modifiers;
    !(control || alt || platform || keys.key.starts_with('f') && keys.key.len() > 1)
}

/// The shortcuts of an action, the one to show first.
pub fn keys_for(action: &dyn Action, cx: &App) -> Vec<Keystroke> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut found: Vec<Keystroke> = Vec::new();
    for binding in keymap.bindings_for_action(action) {
        // Shortcuts here are one stroke; a sequence would be shown by its first.
        let Some(stroke) = binding.keystrokes().first() else { continue };
        let keys = Keystroke { modifiers: *stroke.modifiers(), key: stroke.key().into(), key_char: None };
        if !found.contains(&keys) {
            found.push(keys);
        }
    }
    found
}

/// The other command that already uses these keys where `command` would, if any.
pub fn clash(command: &Command, keys: &Keystroke, cx: &App) -> Option<&'static Command> {
    Command::all().find(|other| {
        other.name() != command.name()
            && meet(command.scope, other.scope)
            && keys_for(&*(other.action)(), cx).contains(keys)
    })
}

/// Whether two scopes can be in play at once. Formatted text has its keys to itself
/// while it is written in, so Ctrl+I there is italic and import elsewhere.
fn meet(a: Scope, b: Scope) -> bool {
    if a == Scope::Writing || b == Scope::Writing {
        return a == b;
    }
    a == b || a == Scope::Everywhere || b == Scope::Everywhere
}

/// Keys that make no shortcut: a modifier alone, or one the system needs.
pub fn is_usable(keys: &Keystroke) -> bool {
    const HELD: [&str; 7] = ["shift", "control", "ctrl", "alt", "platform", "function", "capslock"];
    !keys.key.is_empty()
        && !HELD.contains(&keys.key.as_str())
        && !(keys.modifiers == Modifiers::default()
            && ["escape", "enter", "tab"].contains(&keys.key.as_str()))
}
