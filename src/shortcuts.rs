//! Keyboard shortcuts: the defaults, your own (stored in the settings file
//! where they differ), and applying them to the app.
//!
//! Keys are written the GTK way: "<Ctrl>z", "<Ctrl><Shift>s", "F9".

use crate::settings::Settings;
use gtk4::prelude::*;

/// One action that can have a shortcut.
pub struct Shortcut {
    /// The GTK action, like "win.undo" or "win.tool::pen".
    pub action: &'static str,
    /// What it does, as shown in Preferences.
    pub title: &'static str,
    /// Its group in Preferences.
    pub group: &'static str,
    /// The keys it has unless you change them.
    pub default: &'static [&'static str],
}

const fn shortcut(
    group: &'static str,
    action: &'static str,
    title: &'static str,
    default: &'static [&'static str],
) -> Shortcut {
    Shortcut {
        action,
        title,
        group,
        default,
    }
}

pub const GROUPS: [&str; 4] = ["Tools", "Edit", "Notes", "View"];

pub const ALL: &[Shortcut] = &[
    shortcut("Tools", "win.tool::pen", "Pen", &["<Ctrl>1"]),
    shortcut(
        "Tools",
        "win.tool::highlighter",
        "Highlighter",
        &["<Ctrl>2"],
    ),
    shortcut("Tools", "win.tool::eraser", "Eraser", &["<Ctrl>3"]),
    shortcut("Tools", "win.tool::select", "Select", &["<Ctrl>4"]),
    shortcut("Tools", "win.tool::shapes", "Shapes", &["<Ctrl>5"]),
    shortcut("Tools", "win.tool::text", "Text", &["<Ctrl>6"]),
    shortcut(
        "Tools",
        "win.tool::verticalspace",
        "Vertical space",
        &["<Ctrl>7"],
    ),
    shortcut("Tools", "win.tool::laser", "Laser pointer", &["<Ctrl>8"]),
    shortcut("Edit", "win.undo", "Undo", &["<Ctrl>z"]),
    shortcut("Edit", "win.redo", "Redo", &["<Ctrl><Shift>z", "<Ctrl>y"]),
    shortcut("Edit", "win.copy", "Copy", &["<Ctrl>c"]),
    shortcut("Edit", "win.cut", "Cut", &["<Ctrl>x"]),
    shortcut("Edit", "win.paste", "Paste", &["<Ctrl>v"]),
    shortcut("Edit", "win.text-bold", "Bold text", &["<Ctrl>b"]),
    shortcut("Edit", "win.text-italic", "Italic text", &[]),
    shortcut("Notes", "win.new", "New note", &["<Ctrl>n"]),
    shortcut("Notes", "win.open", "Open", &["<Ctrl>o"]),
    shortcut("Notes", "win.save", "Save", &["<Ctrl>s"]),
    shortcut("Notes", "win.save-as", "Save as", &["<Ctrl><Shift>s"]),
    shortcut("Notes", "win.close-tab", "Close tab", &["<Ctrl>w"]),
    shortcut("Notes", "win.import", "Import PDF or picture", &["<Ctrl>i"]),
    shortcut("Notes", "win.export-pdf", "Export as PDF", &["<Ctrl>e"]),
    shortcut(
        "View",
        "win.zoom-in",
        "Zoom in",
        &["<Ctrl>plus", "<Ctrl>equal"],
    ),
    shortcut("View", "win.zoom-out", "Zoom out", &["<Ctrl>minus"]),
    shortcut("View", "win.zoom-reset", "Zoom to 100 %", &["<Ctrl>0"]),
    shortcut("View", "win.toggle-sidebar", "Show or hide notes", &["F9"]),
    shortcut("View", "win.replay", "Ink replay", &["<Ctrl><Shift>r"]),
    shortcut("View", "win.preferences", "Preferences", &["<Ctrl>comma"]),
];

/// The keys of `action`: yours, or else the default.
pub fn keys(settings: &Settings, shortcut: &Shortcut) -> Vec<String> {
    settings
        .shortcuts
        .get(shortcut.action)
        .cloned()
        .unwrap_or_else(|| shortcut.default.iter().map(|k| k.to_string()).collect())
}

/// Give `shortcut` the keys `new` (empty: no shortcut). A key that another
/// action had is taken away from it. Returns the titles of those actions.
pub fn change(settings: &mut Settings, shortcut: &Shortcut, new: Vec<String>) -> Vec<&'static str> {
    let mut taken_from = Vec::new();
    for other in ALL.iter().filter(|o| o.action != shortcut.action) {
        let mut keys = keys(settings, other);
        let before = keys.len();
        keys.retain(|k| !new.iter().any(|n| same_keys(n, k)));
        if keys.len() != before {
            set(settings, other, keys);
            taken_from.push(other.title);
        }
    }
    set(settings, shortcut, new);
    taken_from
}

/// Store `keys` for `shortcut`, only if they differ from its default.
fn set(settings: &mut Settings, shortcut: &Shortcut, keys: Vec<String>) {
    if keys
        .iter()
        .map(String::as_str)
        .eq(shortcut.default.iter().copied())
    {
        settings.shortcuts.remove(shortcut.action);
    } else {
        settings.shortcuts.insert(shortcut.action.to_string(), keys);
    }
}

/// "<Control>z" and "<Ctrl>Z" are the same keys.
fn same_keys(a: &str, b: &str) -> bool {
    match (gtk4::accelerator_parse(a), gtk4::accelerator_parse(b)) {
        (Some((key_a, mods_a)), Some((key_b, mods_b))) => {
            key_a.to_lower() == key_b.to_lower() && mods_a == mods_b
        }
        _ => a == b,
    }
}

/// Give the app's actions their keys.
pub fn apply(app: &impl IsA<gtk4::Application>, settings: &Settings) {
    for shortcut in ALL {
        let keys = keys(settings, shortcut);
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        app.set_accels_for_action(shortcut.action, &keys);
    }
}

/// How the first key of `action` is shown, like "Ctrl+Z" (if it has one).
pub fn label(app: &impl IsA<gtk4::Application>, action: &str) -> Option<String> {
    let first = app.accels_for_action(action).into_iter().next()?;
    let (key, mods) = gtk4::accelerator_parse(&first)?;
    Some(gtk4::accelerator_get_label(key, mods).to_string())
}

/// `text` with the shortcut of `action` added, like "Undo (Ctrl+Z)".
pub fn with_label(app: &impl IsA<gtk4::Application>, text: &str, action: &str) -> String {
    match label(app, action) {
        Some(keys) => format!("{text} ({keys})"),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(action: &str) -> &'static Shortcut {
        ALL.iter().find(|s| s.action == action).unwrap()
    }

    #[test]
    fn every_shortcut_is_in_a_group_and_defaults_are_unique() {
        gtk4::test_synced(|| {
            let mut seen: Vec<String> = Vec::new();
            for s in ALL {
                assert!(GROUPS.contains(&s.group), "{}", s.action);
                for &key in s.default {
                    assert!(gtk4::accelerator_parse(key).is_some(), "{key}");
                    assert!(!seen.iter().any(|k| same_keys(k, key)), "{key} twice");
                    seen.push(key.to_string());
                }
            }
            // Every tool has one ("More tools" through its tools).
            for tool in crate::tools::Tool::ALL {
                if tool != crate::tools::Tool::More {
                    find(&format!("win.tool::{}", tool.id()));
                }
            }
            for extra in crate::tools::Extra::ALL {
                find(&format!("win.tool::{}", extra.id()));
            }
        });
    }

    #[test]
    fn changing_a_shortcut_takes_its_keys_from_others() {
        gtk4::test_synced(|| {
            let mut settings = Settings::default();
            // Ctrl+I was Import; now it's italic.
            let taken = change(
                &mut settings,
                find("win.text-italic"),
                vec!["<Control>i".into()],
            );
            assert_eq!(taken, ["Import PDF or picture"]);
            assert!(keys(&settings, find("win.import")).is_empty());
            assert_eq!(keys(&settings, find("win.text-italic")), ["<Control>i"]);

            // Back to the defaults: nothing is stored any more.
            change(&mut settings, find("win.text-italic"), vec![]);
            change(&mut settings, find("win.import"), vec!["<Ctrl>i".into()]);
            assert!(settings.shortcuts.is_empty(), "{:?}", settings.shortcuts);
        });
    }
}
