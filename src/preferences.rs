//! The Preferences window (menu → Preferences, Ctrl+,): look, touch screen,
//! autosave and keyboard shortcuts. Every change applies and is saved at once.

use crate::settings::{DarkPages, HighlightSnap, PenPointer, Renderer, ScrollSpeed, Theme};
use crate::shortcuts::{self, Shortcut};
use crate::window::State;
use adw::prelude::*;
use glib::translate::IntoGlib;
use gtk4::{gdk, gio, glib};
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
            crate::theme::apply_style(theme);
            change(&state, |s| s.theme = theme);
            // "Dark pages when the app is dark" may change with it.
            let pages = state.settings.borrow().dark_pages;
            for note in state.notes() {
                crate::theme::apply_dark_pages(&note.canvas, pages);
            }
        }
    ));
    look.add(&style);
    look.add(&accent_row(state, settings.accent.as_deref()));
    look.add(&theme_file_row(state, &settings.theme_file));

    const DARK_PAGES: [(DarkPages, &str); 3] = [
        (DarkPages::Off, "Off"),
        (DarkPages::On, "On"),
        (DarkPages::WithDarkStyle, "When the app is dark"),
    ];
    let dark_pages = adw::ComboRow::builder()
        .title("Dark pages")
        .subtitle("Shows notes dark on screen. Saved notes and exports keep their colours")
        .model(&gtk4::StringList::new(&DARK_PAGES.map(|t| t.1)))
        .selected(
            DARK_PAGES
                .iter()
                .position(|t| t.0 == settings.dark_pages)
                .unwrap_or(0) as u32,
        )
        .build();
    dark_pages.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let setting = DARK_PAGES[row.selected() as usize % DARK_PAGES.len()].0;
            for note in state.notes() {
                crate::theme::apply_dark_pages(&note.canvas, setting);
            }
            change(&state, |s| s.dark_pages = setting);
        }
    ));
    look.add(&dark_pages);

    const POINTERS: [(PenPointer, &str); 5] = [
        (PenPointer::Dot, "Small dot"),
        (PenPointer::Crosshair, "Crosshair"),
        (PenPointer::PenDot, "Pen dot"),
        (PenPointer::Hidden, "Hidden"),
        (PenPointer::Arrow, "Arrow"),
    ];
    let pointer = adw::ComboRow::builder()
        .title("Pen pointer")
        .subtitle("What the pen shows over the page while writing. Pen dot: the pen’s colour and size. The mouse keeps its arrow")
        .model(&gtk4::StringList::new(&POINTERS.map(|t| t.1)))
        .selected(
            POINTERS
                .iter()
                .position(|t| t.0 == settings.pen_pointer)
                .unwrap_or(0) as u32,
        )
        .build();
    pointer.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let setting = POINTERS[row.selected() as usize % POINTERS.len()].0;
            for note in state.notes() {
                note.canvas.set_pen_pointer(setting);
            }
            change(&state, |s| s.pen_pointer = setting);
        }
    ));
    look.add(&pointer);
    page.add(&look);

    let pens = adw::PreferencesGroup::builder()
        .title("Highlighter")
        .build();
    const SNAPS: [(HighlightSnap, &str); 2] = [
        (HighlightSnap::Automatic, "Automatic"),
        (HighlightSnap::WithShift, "With Shift"),
    ];
    let snap = adw::ComboRow::builder()
        .title("Snap to PDF text")
        .subtitle("Automatic: Alt draws freely. With Shift: only while it’s held, drawn straight")
        .model(&gtk4::StringList::new(&SNAPS.map(|t| t.1)))
        .selected(
            SNAPS
                .iter()
                .position(|t| t.0 == settings.highlight_snap)
                .unwrap_or(0) as u32,
        )
        .build();
    snap.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let setting = SNAPS[row.selected() as usize % SNAPS.len()].0;
            state.toolbar.set_text_snap(setting.engine());
            change(&state, |s| s.highlight_snap = setting);
        }
    ));
    pens.add(&snap);
    page.add(&pens);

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
        .title("Scrolling and touch")
        .build();
    const SPEEDS: [(ScrollSpeed, &str); 4] = [
        (ScrollSpeed::Slow, "Slow"),
        (ScrollSpeed::Normal, "Normal"),
        (ScrollSpeed::Fast, "Fast"),
        (ScrollSpeed::VeryFast, "Very fast"),
    ];
    let speed = adw::ComboRow::builder()
        .title("Scroll speed")
        .subtitle("How far the mouse wheel and touchpad move the page")
        .model(&gtk4::StringList::new(&SPEEDS.map(|t| t.1)))
        .selected(
            SPEEDS
                .iter()
                .position(|t| t.0 == settings.scroll_speed)
                .unwrap_or(1) as u32,
        )
        .build();
    speed.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let setting = SPEEDS[row.selected() as usize % SPEEDS.len()].0;
            for note in state.notes() {
                note.canvas.set_scroll_speed(setting.factor());
            }
            change(&state, |s| s.scroll_speed = setting);
        }
    ));
    touch.add(&speed);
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
            for note in state.notes() {
                note.canvas.set_touch_draws(row.is_active());
            }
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

    // Graphics
    let graphics = adw::PreferencesGroup::builder()
        .title("Graphics")
        .description("Takes effect when Vesper starts again.")
        .build();
    const RENDERERS: [(Renderer, &str); 4] = [
        (Renderer::Automatic, "Automatic"),
        (Renderer::OpenGl, "OpenGL"),
        (Renderer::Vulkan, "Vulkan"),
        (Renderer::Software, "Software"),
    ];
    let renderer = adw::ComboRow::builder()
        .title("Renderer")
        .subtitle("How the window is drawn. Automatic: OpenGL with NVIDIA’s driver, otherwise GTK’s choice. Software: without the graphics card (slow)")
        .model(&gtk4::StringList::new(&RENDERERS.map(|t| t.1)))
        .selected(
            RENDERERS
                .iter()
                .position(|t| t.0 == settings.renderer)
                .unwrap_or(0) as u32,
        )
        .build();
    renderer.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let setting = RENDERERS[row.selected() as usize % RENDERERS.len()].0;
            change(&state, |s| s.renderer = setting);
        }
    ));
    graphics.add(&renderer);
    page.add(&graphics);

    // Troubleshooting
    let troubleshooting = adw::PreferencesGroup::builder()
        .title("Troubleshooting")
        .build();
    let debug_log = adw::SwitchRow::builder()
        .title("Debug log")
        .subtitle("Writes errors, warnings and details to a file, to find problems. Send it with your report")
        .active(settings.debug_log)
        .build();
    debug_log.connect_active_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            crate::debuglog::set_enabled(row.is_active(), Some(state.window.upcast_ref()));
            change(&state, |s| s.debug_log = row.is_active());
        }
    ));
    troubleshooting.add(&debug_log);
    let log_file = adw::ActionRow::builder()
        .title("Log file")
        .subtitle(crate::debuglog::log_file().display().to_string())
        .subtitle_selectable(true)
        .build();
    let open = gtk4::Button::builder()
        .label("Open Folder")
        .valign(gtk4::Align::Center)
        .build();
    open.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |_| {
            let file = crate::debuglog::log_file();
            // Show the folder even before anything was logged.
            let _ = std::fs::create_dir_all(crate::debuglog::log_folder());
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file);
            gtk4::FileLauncher::new(Some(&gio::File::for_path(&file))).open_containing_folder(
                Some(&state.window),
                gio::Cancellable::NONE,
                |result| {
                    if let Err(e) = result {
                        tracing::warn!("cannot open the log folder: {e}");
                    }
                },
            );
        }
    ));
    log_file.add_suffix(&open);
    troubleshooting.add(&log_file);
    page.add(&troubleshooting);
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

/// Accent colour: the system's, one of GNOME's, or any colour you pick.
fn accent_row(state: &State, current: Option<&str>) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title("Accent colour")
        .subtitle("Buttons, selections and switches")
        .build();
    let swatches = gtk4::Box::builder()
        .spacing(8)
        .valign(gtk4::Align::Center)
        .build();
    let swatch = |class: &str, tip: &str| {
        gtk4::ToggleButton::builder()
            .css_classes(["accent-swatch", class])
            .tooltip_text(tip)
            .valign(gtk4::Align::Center)
            .build()
    };
    let system = swatch("system", "Like the system");
    swatches.append(&system);
    let mut buttons = vec![(system.clone(), None)];
    for (name, color) in crate::theme::ACCENTS {
        let button = swatch(&name.to_lowercase(), name);
        button.set_group(Some(&system));
        swatches.append(&button);
        buttons.push((button, Some(color)));
    }
    // Any other colour.
    let dialog = gtk4::ColorDialog::builder()
        .title("Accent Colour")
        .with_alpha(false)
        .build();
    let custom = gtk4::ColorDialogButton::builder()
        .dialog(&dialog)
        .tooltip_text("Another colour")
        .valign(gtk4::Align::Center)
        .build();
    if let Some(rgba) = current.and_then(|c| gdk::RGBA::parse(c).ok()) {
        custom.set_rgba(&rgba);
    }
    swatches.append(&custom);
    row.add_suffix(&swatches);

    // Show the current choice (before listening, so this changes nothing).
    match buttons
        .iter()
        .find(|(_, color)| current.map(str::to_lowercase) == color.map(str::to_lowercase))
    {
        Some((button, _)) => button.set_active(true),
        None => system.set_active(false), // a custom colour: no swatch
    }

    let choose = Rc::new(glib::clone!(
        #[weak]
        state,
        move |accent: Option<String>| {
            crate::theme::apply_accent(accent.as_deref());
            change(&state, |s| s.accent = accent);
        }
    ));
    for (button, color) in buttons {
        let choose = choose.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                choose(color.map(str::to_string));
            }
        });
    }
    let all: Vec<gtk4::ToggleButton> = {
        let mut v = Vec::new();
        let mut child = swatches.first_child();
        while let Some(widget) = child {
            if let Ok(button) = widget.clone().downcast::<gtk4::ToggleButton>() {
                v.push(button);
            }
            child = widget.next_sibling();
        }
        v
    };
    custom.connect_rgba_notify(move |custom| {
        let rgba = custom.rgba();
        let hex = format!(
            "#{:02x}{:02x}{:02x}",
            (rgba.red() * 255.0).round() as u8,
            (rgba.green() * 255.0).round() as u8,
            (rgba.blue() * 255.0).round() as u8
        );
        for button in &all {
            button.set_active(false);
        }
        choose(Some(hex));
    });
    row
}

/// Theme file: none, one that comes with Vesper, or your own; and a button
/// that opens your themes folder.
fn theme_file_row(state: &State, current: &str) -> adw::ComboRow {
    let themes = crate::theme::available();
    let mut titles = vec!["None".to_string()];
    titles.extend(themes.iter().map(|t| t.title.clone()));
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let row = adw::ComboRow::builder()
        .title("Theme file")
        .subtitle("Colours for the whole app. Your own themes: the folder button")
        .model(&gtk4::StringList::new(&titles))
        .selected(
            themes
                .iter()
                .position(|t| t.name == current)
                .map_or(0, |i| i + 1) as u32,
        )
        .build();
    let names: Vec<String> = themes.into_iter().map(|t| t.name).collect();
    row.connect_selected_notify(glib::clone!(
        #[weak]
        state,
        move |row| {
            let name = match row.selected() as usize {
                0 => String::new(),
                i => names.get(i - 1).cloned().unwrap_or_default(),
            };
            crate::theme::apply_theme_file(&name);
            change(&state, |s| s.theme_file = name);
        }
    ));

    let folder = gtk4::Button::builder()
        .icon_name("folder-open-symbolic")
        .tooltip_text(
            "Open your themes folder (with an example to start from). \
             New themes show up here the next time you open Preferences",
        )
        .valign(gtk4::Align::Center)
        .css_classes(["flat"])
        .build();
    folder.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |_| match crate::theme::prepare_themes_folder() {
            Ok(dir) => gtk4::FileLauncher::new(Some(&gtk4::gio::File::for_path(dir))).launch(
                Some(&state.window),
                gtk4::gio::Cancellable::NONE,
                |_| {},
            ),
            Err(e) => state.toasts.add_toast(adw::Toast::new(&format!(
                "Can't make the themes folder: {e}"
            ))),
        }
    ));
    row.add_suffix(&folder);
    row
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
