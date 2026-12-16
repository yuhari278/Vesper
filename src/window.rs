//! The main window.
//!
//! ```text
//! ┌ sidebar ─────┬ header: ☰ ↶ ↷   • Title          ⚙page  ☰menu  100% ┐
//! │ Recent       ├ tool bar: pen / highlighter / eraser / select …     ┤
//! │ Notes folder │ canvas                                              │
//! └──────────────┴─────────────────────────────────────────────────────┘
//! ```
//! Everything the menus, sidebar and timers need is kept in one shared
//! `AppState` (passed around as `State = Rc<AppState>`).

use crate::canvas::InkCanvas;
use crate::document;
use crate::imexport;
use crate::pagesettings::PageSettings;
use crate::settings::Settings;
use crate::sidebar::Sidebar;
use adw::prelude::*;
use gtk4::{gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use vesper_engine::document::DocumentConfig;

pub struct AppState {
    pub window: adw::ApplicationWindow,
    pub canvas: InkCanvas,
    pub toasts: adw::ToastOverlay,
    /// Note name, its folder, and "•" while there are unsaved changes.
    title: gtk4::Label,
    subtitle: gtk4::Label,
    modified_dot: gtk4::Label,
    pub settings: Rc<RefCell<Settings>>,
    pub sidebar: Sidebar,
    pub page_settings: PageSettings,
    /// A save is running (prevents two saves at once).
    pub busy: Cell<bool>,
    /// The user agreed to close (after saving / discarding).
    close_confirmed: Cell<bool>,
    /// Tool buttons and undo/redo, whose tooltips show their shortcuts.
    tools: adw::ToggleGroup,
    undo_button: gtk4::Button,
    redo_button: gtk4::Button,
    /// The autosave timer (restarted when its settings change).
    autosave: RefCell<Option<glib::SourceId>>,
    /// The note's file as Vesper last read or wrote it, to notice when
    /// another program (e.g. sync) replaced it. See `versions.rs`.
    pub disk_stamp: Cell<Option<crate::versions::FileStamp>>,
    /// That replaced file was already pointed out to you.
    pub warned_stamp: Cell<Option<crate::versions::FileStamp>>,
    /// Watches the note's file for such changes.
    pub file_monitor: RefCell<Option<gio::FileMonitor>>,
    /// For a note imported from Rnote and not saved yet: where Save
    /// suggests putting it (next to the `.rnote`, as `.vspr`).
    pub import_name: RefCell<Option<PathBuf>>,
    /// Ink replay and its bar at the bottom.
    pub replay: Rc<crate::replay::Replay>,
}

pub type State = Rc<AppState>;

/// Build the main window. It shows `file` if given (opened from the file
/// manager), else the last note.
pub fn build(app: &adw::Application, file: Option<std::path::PathBuf>) -> adw::ApplicationWindow {
    let settings = Rc::new(RefCell::new(Settings::load()));
    let canvas = InkCanvas::new();
    // Tool bar choices go into the settings file shortly after they change
    // (one write for a burst of changes, e.g. holding a size arrow), and
    // when the window closes.
    let choices = {
        let stored = settings.borrow().tools.clone();
        let settings = settings.clone();
        let save_pending = Rc::new(Cell::new(false));
        crate::tools::Choices::new(stored, move |map| {
            if let Ok(mut s) = settings.try_borrow_mut() {
                s.tools = map.clone();
            }
            if !save_pending.replace(true) {
                let (settings, save_pending) = (settings.clone(), save_pending.clone());
                glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                    save_pending.set(false);
                    settings.borrow().save();
                });
            }
        })
    };
    let toolbar = crate::tools::build(&canvas, &choices);
    let sidebar = Sidebar::new();
    let page_settings = PageSettings::new(
        Rc::new(glib::clone!(
            #[weak]
            canvas,
            #[strong]
            settings,
            move |change| apply_page_settings(&canvas, &settings, change)
        )),
        Rc::new(glib::clone!(
            #[weak]
            canvas,
            move |add| {
                let mut flags = if add {
                    canvas.engine_mut().doc_add_page_fixed_size()
                } else {
                    canvas.engine_mut().doc_remove_page_fixed_size()
                };
                flags.store_modified = true;
                canvas.handle_widget_flags(flags);
            }
        )),
    );

    // --- Header bar -------------------------------------------------------
    let sidebar_button = gtk4::ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text("Show notes (F9)")
        .active(true)
        .build();
    let undo_button = icon_button("edit-undo-symbolic", "Undo (Ctrl+Z)", "win.undo");
    let redo_button = icon_button("edit-redo-symbolic", "Redo (Ctrl+Shift+Z)", "win.redo");
    // Shows the zoom level; clicking it resets to 100 %.
    let zoom_button = gtk4::Button::builder()
        .label("100%")
        .tooltip_text("Reset zoom (Ctrl+0)")
        .action_name("win.zoom-reset")
        .css_classes(["flat", "numeric"])
        .build();

    let menu = gio::Menu::new();
    let file_section = gio::Menu::new();
    file_section.append(Some("New Note"), Some("win.new"));
    file_section.append(Some("Open…"), Some("win.open"));
    file_section.append(Some("Save"), Some("win.save"));
    file_section.append(Some("Save As…"), Some("win.save-as"));
    file_section.append(Some("Earlier Versions…"), Some("win.versions"));
    file_section.append(Some("Import Rnote Note…"), Some("win.import-rnote"));
    menu.append_section(None, &file_section);
    let view_section = gio::Menu::new();
    view_section.append(Some("Ink Replay"), Some("win.replay"));
    menu.append_section(None, &view_section);
    let insert_section = gio::Menu::new();
    insert_section.append(Some("Import PDF or Picture…"), Some("win.import"));
    insert_section.append(Some("Paste"), Some("win.paste"));
    menu.append_section(None, &insert_section);
    let export_section = gio::Menu::new();
    export_section.append(Some("Export as PDF…"), Some("win.export-pdf"));
    export_section.append(Some("Export Pages as Pictures…"), Some("win.export-pages"));
    export_section.append(
        Some("Export Selection as Picture…"),
        Some("win.export-selection"),
    );
    menu.append_section(None, &export_section);
    let app_section = gio::Menu::new();
    app_section.append(Some("Preferences"), Some("win.preferences"));
    menu.append_section(None, &app_section);
    let menu_button = gtk4::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Menu")
        .menu_model(&menu)
        .build();

    // Title: note name with the unsaved-changes dot, folder underneath.
    // The dot is only made visible or invisible (opacity), so nothing changes
    // size or moves when it appears. An equally wide empty label on the right
    // keeps the name centered.
    let modified_dot = gtk4::Label::builder()
        .label("•")
        .tooltip_text("Unsaved changes")
        .css_classes(["heading"])
        .opacity(0.0)
        .build();
    let balance = gtk4::Label::new(None);
    let dot_width = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
    dot_width.add_widget(&modified_dot);
    dot_width.add_widget(&balance);
    let title = gtk4::Label::builder()
        .label("Untitled")
        .css_classes(["heading"])
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .build();
    let name_row = gtk4::Box::builder()
        .spacing(4)
        .halign(gtk4::Align::Center)
        .build();
    name_row.append(&modified_dot);
    name_row.append(&title);
    name_row.append(&balance);
    let subtitle = gtk4::Label::builder()
        .css_classes(["subtitle"])
        .ellipsize(gtk4::pango::EllipsizeMode::Start)
        .visible(false)
        .build();
    let title_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .valign(gtk4::Align::Center)
        .build();
    title_box.append(&name_row);
    title_box.append(&subtitle);
    let header = adw::HeaderBar::builder().title_widget(&title_box).build();
    header.pack_start(&sidebar_button);
    header.pack_start(&undo_button);
    header.pack_start(&redo_button);
    header.pack_end(&menu_button);
    header.pack_end(&page_settings.button);
    header.pack_end(&zoom_button);

    // --- Layout -----------------------------------------------------------
    let main = adw::ToolbarView::new();
    main.add_top_bar(&header);
    main.add_top_bar(&toolbar.widget);
    main.set_content(Some(&canvas));
    let replay = crate::replay::Replay::new(&canvas);
    main.add_bottom_bar(&replay.bar);

    let split = adw::OverlaySplitView::builder()
        .sidebar(&sidebar.widget)
        .content(&main)
        .build();
    sidebar_button
        .bind_property("active", &split, "show-sidebar")
        .bidirectional()
        .sync_create()
        .build();

    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&split));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Vesper")
        .default_width(1200)
        .default_height(800)
        .content(&toasts)
        .build();

    let state: State = Rc::new(AppState {
        window: window.clone(),
        canvas: canvas.clone(),
        toasts,
        title,
        subtitle,
        modified_dot,
        settings,
        sidebar,
        page_settings,
        busy: Cell::new(false),
        close_confirmed: Cell::new(false),
        tools: toolbar.tools.clone(),
        undo_button: undo_button.clone(),
        redo_button: redo_button.clone(),
        autosave: RefCell::new(None),
        disk_stamp: Cell::new(None),
        warned_stamp: Cell::new(None),
        file_monitor: RefCell::new(None),
        import_name: RefCell::new(None),
        replay,
    });

    // --- Actions (menu items, buttons and keyboard shortcuts) -------------
    // App shortcuts reach the window before a focused text field (like the
    // font search), so Ctrl+Z/C/X/V there are passed on to the field.
    let undo = add_action(&state, "undo", |s| {
        if !to_text_field(s, "text.undo") {
            s.canvas.undo()
        }
    });
    let redo = add_action(&state, "redo", |s| {
        if !to_text_field(s, "text.redo") {
            s.canvas.redo()
        }
    });
    add_action(&state, "zoom-in", |s| s.canvas.zoom_by(1.25, None));
    add_action(&state, "zoom-out", |s| s.canvas.zoom_by(1.0 / 1.25, None));
    add_action(&state, "zoom-reset", |s| {
        let current = s.canvas.engine_ref().camera.total_zoom();
        s.canvas.zoom_by(1.0 / current, None);
    });
    add_action(&state, "new", |s| document::spawn(s, document::new_note));
    add_action(&state, "open", |s| {
        document::spawn(s, document::open_dialog)
    });
    add_action(&state, "save", |s| {
        document::spawn(s, async |s| {
            document::save(s).await;
        })
    });
    add_action(&state, "save-as", |s| {
        document::spawn(s, async |s| {
            document::save_as(s).await;
        })
    });
    add_action(&state, "import", |s| {
        document::spawn(s, imexport::import_dialog)
    });
    add_action(&state, "copy", |s| {
        if !to_text_field(s, "clipboard.copy") {
            document::spawn(s, async |s| imexport::copy(s, false).await)
        }
    });
    add_action(&state, "cut", |s| {
        if !to_text_field(s, "clipboard.cut") {
            document::spawn(s, async |s| imexport::copy(s, true).await)
        }
    });
    add_action(&state, "paste", |s| {
        if !to_text_field(s, "clipboard.paste") {
            document::spawn(s, imexport::paste)
        }
    });
    add_action(&state, "export-pdf", |s| {
        document::spawn(s, imexport::export_pdf)
    });
    add_action(&state, "export-pages", |s| {
        document::spawn(s, imexport::export_pages)
    });
    add_action(&state, "export-selection", |s| {
        document::spawn(s, imexport::export_selection)
    });
    add_action(&state, "toggle-sidebar", move |_| {
        sidebar_button.set_active(!sidebar_button.is_active())
    });
    add_action(&state, "text-bold", |s| {
        crate::tools::toggle_text_attribute(&s.canvas, crate::tools::BOLD)
    });
    add_action(&state, "text-italic", |s| {
        crate::tools::toggle_text_attribute(&s.canvas, crate::tools::ITALIC)
    });
    add_action(&state, "preferences", crate::preferences::show);
    add_action(&state, "versions", document::show_versions);
    add_action(&state, "replay", |s| {
        if s.replay.is_active() {
            s.replay.stop();
        } else if !s.replay.start() {
            s.toasts.add_toast(adw::Toast::new(
                "Nothing to replay yet: this note has no writing",
            ));
        }
    });
    add_action(&state, "import-rnote", |s| {
        document::spawn(s, document::import_rnote_dialog)
    });
    undo.set_enabled(false); // nothing to undo yet
    redo.set_enabled(false);

    // "win.tool::pen" etc. (Ctrl+1..4) select a tool in the tool bar.
    let tool = gio::SimpleAction::new("tool", Some(glib::VariantTy::STRING));
    let tools = toolbar.tools.clone();
    tool.connect_activate(move |_, param| {
        if let Some(name) = param.and_then(|p| p.get::<String>()) {
            tools.set_active_name(Some(&name));
        }
    });
    window.add_action(&tool);

    // Developer tool (debug builds): "win.debug-import" imports a file by
    // path, used by VESPER_SCREENSHOT_IMPORT (see main.rs).
    #[cfg(debug_assertions)]
    {
        let action = gio::SimpleAction::new("debug-import", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(&state);
        action.connect_activate(move |_, param| {
            if let (Some(state), Some(path)) =
                (weak.upgrade(), param.and_then(|p| p.get::<String>()))
            {
                document::spawn(&state, async move |s| {
                    imexport::import_file(&s, path.into(), None).await;
                });
            }
        });
        window.add_action(&action);
    }

    // --- Sidebar ----------------------------------------------------------
    let weak = Rc::downgrade(&state);
    state.sidebar.connect_open(move |path| {
        if let Some(s) = weak.upgrade() {
            document::spawn(&s, async move |s| {
                document::open(s, path).await;
            });
        }
    });
    let weak = Rc::downgrade(&state);
    state.sidebar.choose_folder.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            document::spawn(&s, document::choose_notes_folder);
        }
    });
    watch_notes_folder(&state);
    imexport::setup_drop_target(&state);

    // --- React to engine changes ------------------------------------------
    let weak = Rc::downgrade(&state);
    canvas.connect_ui_update(move |canvas, flags| {
        let Some(state) = weak.upgrade() else { return };
        if let Some(hide) = flags.hide_undo {
            undo.set_enabled(!hide);
        }
        if let Some(hide) = flags.hide_redo {
            redo.set_enabled(!hide);
        }
        if flags.zoomed || flags.zoomed_temporarily || flags.refresh_ui {
            let zoom = canvas.engine_ref().camera.total_zoom();
            zoom_button.set_label(&format!("{:.0}%", zoom * 100.0));
        }
        if flags.refresh_ui {
            state
                .page_settings
                .refresh(&canvas.engine_ref().document.config);
        }
        if flags.store_modified {
            update_title(&state);
        }
    });

    start_autosave(&state);
    apply_shortcuts(&state);
    {
        let settings = state.settings.borrow();
        crate::theme::apply_all(&settings, &state.canvas);
        state.canvas.set_touch_draws(settings.touch_draws);
    }
    // "Dark pages when the app is dark" follows the system's light/dark.
    adw::StyleManager::default().connect_dark_notify(glib::clone!(
        #[weak]
        state,
        move |_| {
            let setting = state.settings.borrow().dark_pages;
            crate::theme::apply_dark_pages(&state.canvas, setting);
        }
    ));

    // Ask before closing if a never-saved note would be lost. This closure
    // also keeps `state` alive for as long as the window exists.
    window.connect_close_request(glib::clone!(
        #[strong]
        state,
        move |window| {
            if state.close_confirmed.get() {
                state.settings.borrow().save(); // tool choices not saved yet
                return glib::Propagation::Proceed;
            }
            let window = window.clone();
            document::spawn(&state, async move |s| {
                if document::ensure_saved(s.clone()).await {
                    s.close_confirmed.set(true);
                    window.close();
                }
            });
            glib::Propagation::Stop
        }
    ));

    // Open the given file, or reopen the last note like OneNote; otherwise
    // start a new one.
    let last = file.or_else(|| state.settings.borrow().recent_files.first().cloned());
    document::spawn(&state, async move |s| {
        let opened = match last.filter(|p| p.is_file()) {
            Some(path) => document::open(s.clone(), path).await,
            None => false,
        };
        if !opened {
            document::new_note(s).await;
        }
    });
    refresh_sidebar(&state);

    window
}

/// If a text field has the keyboard focus, run its own `action` (like
/// "clipboard.paste") and return `true`.
fn to_text_field(state: &State, action: &str) -> bool {
    match GtkWindowExt::focus(&state.window) {
        Some(focus) if focus.is::<gtk4::Text>() => {
            let _ = focus.activate_action(action, None);
            true
        }
        _ => false,
    }
}

/// Create a window action `win.<name>` that runs `f`.
fn add_action(state: &State, name: &str, f: impl Fn(&State) + 'static) -> gio::SimpleAction {
    let action = gio::SimpleAction::new(name, None);
    let weak: Weak<AppState> = Rc::downgrade(state);
    action.connect_activate(move |_, _| {
        if let Some(state) = weak.upgrade() {
            f(&state);
        }
    });
    state.window.add_action(&action);
    action
}

fn icon_button(icon: &str, tooltip: &str, action: &str) -> gtk4::Button {
    gtk4::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .action_name(action)
        .build()
}

/// Show the note's name and folder, and the "•" while there are unsaved
/// changes. Called after every stroke, so text is only set when it differs.
pub fn update_title(state: &State) {
    let modified = if state.canvas.is_modified() { 1.0 } else { 0.0 };
    state.modified_dot.set_opacity(modified);

    let file = state.canvas.file();
    let name = file
        .as_deref()
        .or(state.import_name.borrow().as_deref())
        .map(document::display_name)
        .unwrap_or_else(|| "Untitled".into());
    let folder = file
        .as_deref()
        .and_then(Path::parent)
        .map(|f| f.display().to_string())
        .unwrap_or_default();
    if state.title.label() != name {
        state.title.set_label(&name);
        state.window.set_title(Some(&format!("{name} – Vesper")));
    }
    if state.subtitle.label() != folder {
        state.subtitle.set_visible(!folder.is_empty());
        state.subtitle.set_label(&folder);
    }
}

pub fn refresh_sidebar(state: &State) {
    state
        .sidebar
        .refresh(&state.settings.borrow(), state.canvas.file().as_deref());
}

/// Keep the sidebar's folder list up to date when files change on disk.
pub fn watch_notes_folder(state: &State) {
    let Some(folder) = state.settings.borrow().notes_folder.clone() else {
        return;
    };
    let weak = Rc::downgrade(state);
    state.sidebar.watch(&folder, move || {
        if let Some(state) = weak.upgrade() {
            refresh_sidebar(&state);
        }
    });
}

/// Change the note's page settings, and remember them for new notes.
fn apply_page_settings(
    canvas: &InkCanvas,
    settings: &RefCell<Settings>,
    change: &dyn Fn(&mut DocumentConfig),
) {
    let (config, mut flags) = {
        let mut engine = canvas.engine_mut();
        let mut config = engine.document.config.clone();
        change(&mut config);
        // The layout must be switched with `set_doc_layout`, which also
        // resizes the document; everything else can be set directly.
        let layout = config.layout;
        config.layout = engine.document.config.layout;
        engine.document.config = config;
        let flags = engine.set_doc_layout(layout)
            | engine.doc_resize_to_fit_content()
            | engine.background_rendering_regenerate();
        (engine.document.config.clone(), flags)
    };
    flags.store_modified = true;
    flags.refresh_ui = true;
    settings.borrow_mut().new_document = config;
    settings.borrow().save();
    canvas.handle_widget_flags(flags);
}

/// Give the app its keyboard shortcuts, and show them in the tooltips.
pub fn apply_shortcuts(state: &State) {
    let Some(app) = state.window.application() else {
        return;
    };
    crate::shortcuts::apply(&app, &state.settings.borrow());
    for tool in crate::tools::Tool::ALL {
        if let Some(toggle) = state.tools.toggle_by_name(tool.id()) {
            let action = format!("win.tool::{}", tool.id());
            toggle.set_tooltip(&crate::shortcuts::with_label(&app, tool.name(), &action));
        }
    }
    let tip = |text, action| crate::shortcuts::with_label(&app, text, action);
    state
        .undo_button
        .set_tooltip_text(Some(&tip("Undo", "win.undo")));
    state
        .redo_button
        .set_tooltip_text(Some(&tip("Redo", "win.redo")));
}

/// (Re)start saving notes that have a file every few seconds while they
/// have changes, as set in Preferences.
pub fn start_autosave(state: &State) {
    if let Some(old) = state.autosave.take() {
        old.remove();
    }
    let (on, secs) = {
        let settings = state.settings.borrow();
        (settings.autosave, settings.autosave_secs.max(5))
    };
    if !on {
        return;
    }
    let weak = Rc::downgrade(state);
    let id = glib::timeout_add_seconds_local(secs, move || {
        let Some(state) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if state.canvas.is_modified()
            && !state.busy.get()
            && let Some(file) = state.canvas.file()
        {
            document::spawn(&state, async move |s| {
                document::save_to(&s, &file).await;
            });
        }
        glib::ControlFlow::Continue
    });
    state.autosave.replace(Some(id));
}
