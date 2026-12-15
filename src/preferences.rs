//! The Preferences window (menu → Preferences, Ctrl+,): look, touch screen,
//! autosave and keyboard shortcuts. Every change applies and is saved at once.

use crate::settings::Theme;
use crate::shortcuts::{self, Shortcut};
use crate::window::State;
use adw::prelude::*;
use glib::translate::IntoGlib;
use gtk4::{gdk, glib};
use std::rc::Rc;

pub fn show(state: &State) {
    let dialog = adw::PreferencesDialog::new();
    dialog.add(&general_page(state));
    dialog.add(&shortcuts_page(state, &dialog));
    // Developer tool (debug builds): VESPER_SCREENSHOT_PAGE=Shortcuts.
    #[cfg(debug_assertions)]
    if let Ok(page) = std::env::var("VESPER_SCREENSHOT_PAGE") {
        dialog.set_visible_page_name(&page);
    }
    dialog.present(Some(&state.window));
}

/// Apply the light/dark choice to the whole app.
pub fn apply_theme(theme: Theme) {
    adw::StyleManager::default().set_color_scheme(match theme {
        Theme::System => adw::ColorScheme::Default,
        Theme::Light => adw::ColorScheme::ForceLight,
        Theme::Dark => adw::ColorScheme::ForceDark,
    });
}

/// Change the settings with `f`, then save them.
fn change(state: &State, f: impl FnOnce(&mut crate::settings::Settings)) {
    f(&mut state.settings.borrow_mut());
    state.settings.borrow().save();
}

fn general_page(state: &State) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("General")
        .icon_name("preferences-system-symbolic")
        .build();
    let settings = state.settings.borrow();

    // Look
    let look = adw::PreferencesGroup::builder().title("Look").build();
    const THEMES: [(Theme, &str); 3] = [
        (Theme::System, "Like the system"),
        (Theme::Light, "Light"),
        (Theme::Dark, "Dark"),
    ];
    let style = adw::ComboRow::builder()
        .title("Style")
        .model(&gtk4::StringList::new(&THEMES.map(|t| t.1)))
        .selected(
            THEMES
                .iter()
                .position(|t| t.0 == settings.theme)
                .unwrap_or(0) as u32,
        )
        .build();
    style.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let theme = THEMES[row.selected() as usize % THEMES.len()].0;
            apply_theme(theme);
            change(&state, |s| s.theme = theme);
        }
    ));
    look.add(&style);
    page.add(&look);

    // Text from Rnote
    let text = adw::PreferencesGroup::builder()
        .title("Text in Rnote notes")
        .description(
            "Rnote's text boxes ask for just “serif”, which each computer \
             draws with a font of its own, so handwriting next to the text can \
             shift. Pick the font your notes were written with. \
             Takes effect when Vesper starts again.",
        )
        .build();
    let choices = crate::fonts::RNOTE_SERIF_CHOICES;
    let serif = adw::ComboRow::builder()
        .title("“serif” means")
        .model(&gtk4::StringList::new(&choices.map(|c| c.0)))
        .selected(
            choices
                .iter()
                .position(|c| c.1 == settings.rnote_serif)
                .unwrap_or(0) as u32,
        )
        .build();
    serif.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let family = choices[row.selected() as usize % choices.len()].1;
            change(&state, |s| s.rnote_serif = family.to_string());
        }
    ));
    text.add(&serif);
    page.add(&text);

    // Touch screen
    let touch = adw::PreferencesGroup::builder()
        .title("Touch screen")
        .build();
    let draw = adw::SwitchRow::builder()
        .title("Draw with your finger")
        .subtitle(
            "Off: one finger scrolls, two fingers zoom. \
             The pen always draws.",
        )
        .active(settings.touch_draws)
        .build();
    draw.connect_active_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            state.canvas.set_touch_draws(row.is_active());
            change(&state, |s| s.touch_draws = row.is_active());
        }
    ));
    touch.add(&draw);
    page.add(&touch);

    // Saving
    let saving = adw::PreferencesGroup::builder()
        .title("Saving")
        .description("New notes are saved automatically once you saved them the first time.")
        .build();
    let autosave = adw::SwitchRow::builder()
        .title("Save automatically")
        .active(settings.autosave)
        .build();
    let every = adw::SpinRow::builder()
        .title("How often (seconds)")
        .adjustment(&gtk4::Adjustment::new(
            settings.autosave_secs.into(),
            5.0,
            600.0,
            5.0,
            30.0,
            0.0,
        ))
        .build();
    autosave
        .bind_property("active", &every, "sensitive")
        .sync_create()
        .build();
    autosave.connect_active_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            change(&state, |s| s.autosave = row.is_active());
            crate::window::start_autosave(&state);
        }
    ));
    every.connect_value_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            change(&state, |s| s.autosave_secs = row.value() as u32);
            crate::window::start_autosave(&state);
        }
    ));
    saving.add(&autosave);
    saving.add(&every);
    page.add(&saving);
    page
}

#[allow(deprecated)] // ShortcutLabel: still the simplest way to show keys
fn shortcuts_page(state: &State, dialog: &adw::PreferencesDialog) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("Shortcuts")
        .name("Shortcuts")
        .icon_name("input-keyboard-symbolic")
        .build();

    // Every row's key label, so all can be updated when a key moves.
    let labels: Rc<Vec<(&'static Shortcut, gtk4::ShortcutLabel)>> = Rc::new(
        shortcuts::ALL
            .iter()
            .map(|s| (s, gtk4::ShortcutLabel::new("")))
            .collect(),
    );
    let refresh = Rc::new(glib::clone!(
        #[weak]
        state,
        #[strong]
        labels,
        move || {
            let settings = state.settings.borrow();
            for (shortcut, label) in labels.iter() {
                let keys = shortcuts::keys(&settings, shortcut);
                label.set_accelerator(&keys.join(" "));
                label.set_disabled_text("None");
            }
            drop(settings);
            crate::window::apply_shortcuts(&state);
        }
    ));
    refresh();

    for group_name in shortcuts::GROUPS {
        let group = adw::PreferencesGroup::builder().title(group_name).build();
        if group_name == shortcuts::GROUPS[0] {
            group.set_description(Some("Click a shortcut to change it."));
            let reset = gtk4::Button::builder()
                .label("Reset All Shortcuts")
                .css_classes(["flat"])
                .valign(gtk4::Align::Center)
                .build();
            reset.connect_clicked(glib::clone!(
                #[weak]
                state,
                #[strong]
                refresh,
                move |_| {
                    change(&state, |s| s.shortcuts.clear());
                    refresh();
                }
            ));
            group.set_header_suffix(Some(&reset));
        }
        for (shortcut, label) in labels.iter().filter(|(s, _)| s.group == group_name) {
            let shortcut: &'static Shortcut = shortcut;
            let row = adw::ActionRow::builder()
                .title(shortcut.title)
                .activatable(true)
                .build();
            label.set_valign(gtk4::Align::Center);
            row.add_suffix(label);
            row.connect_activated(glib::clone!(
                #[weak]
                state,
                #[weak]
                dialog,
                #[strong]
                refresh,
                move |_| ask_for_keys(&state, &dialog, shortcut, refresh.clone())
            ));
            group.add(&row);
        }
        page.add(&group);
    }
    page
}

/// "Press the new shortcut" for `shortcut`, then store and apply it.
fn ask_for_keys(
    state: &State,
    preferences: &adw::PreferencesDialog,
    shortcut: &'static Shortcut,
    refresh: Rc<dyn Fn()>,
) {
    let ask = adw::AlertDialog::builder()
        .heading(format!("New shortcut for “{}”", shortcut.title))
        .body(
            "Press the keys, for example Ctrl+B.\n\
             Backspace: no shortcut · Escape: cancel",
        )
        .build();
    ask.add_response("cancel", "Cancel");
    ask.add_response("default", "Use Default");

    let keys = gtk4::EventControllerKey::new();
    // Before the dialog's own buttons see the keys.
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        state,
        #[weak]
        ask,
        #[weak]
        preferences,
        #[strong]
        refresh,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, mods| {
            let mods = mods & gtk4::accelerator_get_default_mod_mask();
            let new = match key {
                _ if is_modifier(key) => return glib::Propagation::Stop,
                gdk::Key::Escape if mods.is_empty() => {
                    ask.close();
                    return glib::Propagation::Stop;
                }
                gdk::Key::BackSpace if mods.is_empty() => vec![],
                _ if usable(key, mods) => {
                    vec![gtk4::accelerator_name(key.to_lower(), mods).to_string()]
                }
                // A plain letter would stop you typing it in text boxes.
                _ => {
                    ask.set_body(
                        "Use Ctrl, Alt or Super with a key, or a key like F5.\n\
                         Backspace: no shortcut · Escape: cancel",
                    );
                    return glib::Propagation::Stop;
                }
            };
            let taken_from = {
                let mut settings = state.settings.borrow_mut();
                let taken = shortcuts::change(&mut settings, shortcut, new);
                settings.save();
                taken
            };
            refresh();
            if !taken_from.is_empty() {
                preferences.add_toast(adw::Toast::new(&format!(
                    "Removed from: {}",
                    taken_from.join(", ")
                )));
            }
            ask.close();
            glib::Propagation::Stop
        }
    ));
    ask.add_controller(keys);

    ask.connect_response(
        Some("default"),
        glib::clone!(
            #[weak]
            state,
            move |_, _| {
                let defaults = shortcut.default.iter().map(|k| k.to_string()).collect();
                let mut settings = state.settings.borrow_mut();
                shortcuts::change(&mut settings, shortcut, defaults);
                settings.save();
                drop(settings);
                refresh();
            }
        ),
    );
    // App shortcuts would otherwise run before this dialog sees the keys
    // (pressing Ctrl+S here would save the note). Off while it is open.
    if let Some(app) = state.window.application() {
        for s in shortcuts::ALL {
            app.set_accels_for_action(s.action, &[]);
        }
    }
    ask.connect_closed(glib::clone!(
        #[weak]
        state,
        move |_| crate::window::apply_shortcuts(&state)
    ));
    ask.present(Some(preferences));
}

fn is_modifier(key: gdk::Key) -> bool {
    use gdk::Key;
    matches!(
        key,
        Key::Shift_L
            | Key::Shift_R
            | Key::Control_L
            | Key::Control_R
            | Key::Alt_L
            | Key::Alt_R
            | Key::Meta_L
            | Key::Meta_R
            | Key::Super_L
            | Key::Super_R
            | Key::Hyper_L
            | Key::Hyper_R
            | Key::ISO_Level3_Shift
            | Key::ISO_Level5_Shift
            | Key::Caps_Lock
            | Key::Num_Lock
    )
}

/// A shortcut must not be a key you type text with.
fn usable(key: gdk::Key, mods: gdk::ModifierType) -> bool {
    let with_command_key = mods.intersects(
        gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK,
    );
    let function_key =
        (gdk::Key::F1.into_glib()..=gdk::Key::F12.into_glib()).contains(&key.into_glib());
    with_command_key || function_key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_letters_are_no_shortcuts() {
        let none = gdk::ModifierType::empty();
        assert!(!usable(gdk::Key::b, none));
        assert!(!usable(gdk::Key::b, gdk::ModifierType::SHIFT_MASK));
        assert!(usable(gdk::Key::b, gdk::ModifierType::CONTROL_MASK));
        assert!(usable(gdk::Key::F5, none));
        assert!(is_modifier(gdk::Key::Control_L));
    }
}
