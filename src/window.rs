//! The main window.
//!
//! ```text
//! ┌ sidebar ─────┬ header: ☰ ↶ ↷   • Title          ⚙page  ☰menu  100% ┐
//! │ Recent       ├ tool bar: pen / highlighter / eraser / select …     ┤
//! │ Notes folder ├ tabs (with 2 or more notes open)                    ┤
//! │              │ canvas of the chosen tab                            │
//! └──────────────┴─────────────────────────────────────────────────────┘
//! ```
//! Everything the menus, sidebar and timers need is kept in one shared
//! `AppState` (passed around as `State = Rc<AppState>`). Each open note
//! has its own tab and canvas (`tabs.rs`).

use crate::canvas::InkCanvas;
use crate::document;
use crate::imexport;
use crate::pagesettings::PageSettings;
use crate::settings::Settings;
use crate::sidebar::Sidebar;
use crate::tabs::{self, NoteRef};
use adw::prelude::*;
use gtk4::{gio, glib};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use vesper_engine::document::DocumentConfig;

pub struct AppState {
    pub window: adw::ApplicationWindow,
    pub toasts: adw::ToastOverlay,
    /// The open notes, one per tab (see `tabs.rs`).
    pub tab_view: adw::TabView,
    pub notes: RefCell<Vec<NoteRef>>,
    /// The note's name, its folder, and "•" while there are unsaved changes.
    title: gtk4::Label,
    subtitle: gtk4::Label,
    modified_dot: gtk4::Label,
    pub settings: Rc<RefCell<Settings>>,
    pub sidebar: Sidebar,
    pub page_settings: PageSettings,
    /// The user agreed to close (after saving / discarding).
    pub close_confirmed: Cell<bool>,
    /// The tabs of last time are open again; from now on, which tabs are
    /// open is remembered (see `tabs::remember`).
    pub tabs_restored: Cell<bool>,
    /// The tool bar, and what it works on.
    pub toolbar: crate::tools::Toolbar,
    pub toolbar_target: crate::tools::Target,
    /// Undo/redo (enabled when the shown note can) and their buttons,
    /// whose tooltips show their shortcuts.
    pub undo: gio::SimpleAction,
    pub redo: gio::SimpleAction,
    undo_button: gtk4::Button,
    redo_button: gtk4::Button,
    /// Shows the zoom level; clicking it resets to 100 %.
    pub zoom_button: gtk4::Button,
    /// The autosave timer (restarted when its settings change).
    autosave: RefCell<Option<glib::SourceId>>,
}

impl AppState {
    /// The note you're looking at. There is always one: closing the last
    /// tab starts a new note.
    pub fn note(&self) -> NoteRef {
        let notes = self.notes.borrow();
        self.tab_view
            .selected_page()
            .and_then(|page| notes.iter().find(|n| n.page() == Some(&page)))
            .or(notes.first())
            .cloned()
            .expect("there is always a tab")
    }

    /// The canvas of the note you're looking at.
    pub fn canvas(&self) -> InkCanvas {
        self.note().canvas.clone()
    }

    /// All open notes.
    pub fn notes(&self) -> Vec<NoteRef> {
        self.notes.borrow().clone()
    }
}

pub type State = Rc<AppState>;

/// Build the main window. It reopens the tabs of last time, plus `files`
/// (opened from the file manager).
pub fn build(app: &adw::Application, files: Vec<PathBuf>) -> adw::ApplicationWindow {
    build_with_state(app, files).0
}

/// `build`, also giving the window's state (for tests).
pub fn build_with_state(
    app: &adw::Application,
    files: Vec<PathBuf>,
) -> (adw::ApplicationWindow, State) {
    let settings = Rc::new(RefCell::new(Settings::load()));
    let target = crate::tools::Target::new(Default::default());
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
    let toolbar = crate::tools::build(&target, &choices);
    toolbar.set_text_snap(settings.borrow().highlight_snap.engine());
    let sidebar = Sidebar::new();
    // The page settings change the note you're looking at.
    let page_settings = PageSettings::new(Rc::new(glib::clone!(
        #[strong]
        target,
        #[strong]
        settings,
        move |change| {
            if let Some(canvas) = target.canvas() {
                apply_page_settings(&canvas, &settings, change)
            }
        }
    )));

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
    let (tab_view, tab_bar) = tabs::tab_view();
    let main = adw::ToolbarView::new();
    main.add_top_bar(&header);
    main.add_top_bar(&toolbar.widget);
    main.add_top_bar(&tab_bar);
    main.set_content(Some(&tab_view));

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
        toasts,
        tab_view,
        notes: RefCell::new(Vec::new()),
        title,
        subtitle,
        modified_dot,
        settings,
        sidebar,
        page_settings,
        close_confirmed: Cell::new(false),
        tabs_restored: Cell::new(false),
        toolbar,
        toolbar_target: target,
        undo: gio::SimpleAction::new("undo", None),
        redo: gio::SimpleAction::new("redo", None),
        undo_button: undo_button.clone(),
        redo_button: redo_button.clone(),
        zoom_button,
        autosave: RefCell::new(None),
    });
    tabs::handle_closing(&state);
    // The first tab: a new note, replaced by the note opened at start.
    tabs::add(&state);

    // --- Actions (menu items, buttons and keyboard shortcuts) -------------
    // App shortcuts reach the window before a focused text field (like the
    // font search), so Ctrl+Z/C/X/V there are passed on to the field.
    connect_action(&state, &state.undo, |s| {
        if !to_text_field(s, "text.undo") {
            s.canvas().undo()
        }
    });
    connect_action(&state, &state.redo, |s| {
        if !to_text_field(s, "text.redo") {
            s.canvas().redo()
        }
    });
    add_action(&state, "zoom-in", |s| s.canvas().zoom_by(1.25, None));
    add_action(&state, "zoom-out", |s| s.canvas().zoom_by(1.0 / 1.25, None));
    add_action(&state, "zoom-reset", |s| {
        let canvas = s.canvas();
        let current = canvas.engine_ref().camera.total_zoom();
        canvas.zoom_by(1.0 / current, None);
    });
    add_action(&state, "new", |s| {
        tabs::add(s);
    });
    add_action(&state, "close-tab", |s| {
        if let Some(page) = s.tab_view.selected_page() {
            s.tab_view.close_page(&page);
        }
    });
    add_action(&state, "open", |s| {
        document::spawn(s, document::open_dialog)
    });
    // The note is picked when you press Save, not when the save starts.
    add_action(&state, "save", |s| {
        let note = s.note();
        document::spawn(s, async move |s| {
            document::save(s, note).await;
        })
    });
    add_action(&state, "save-as", |s| {
        let note = s.note();
        document::spawn(s, async move |s| {
            document::save_as(s, note).await;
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
        crate::tools::toggle_text_attribute(&s.canvas(), crate::tools::BOLD)
    });
    add_action(&state, "text-italic", |s| {
        crate::tools::toggle_text_attribute(&s.canvas(), crate::tools::ITALIC)
    });
    add_action(&state, "preferences", crate::preferences::show);
    add_action(&state, "versions", document::show_versions);
    add_action(&state, "replay", |s| {
        let replay = s.note().replay.clone();
        if replay.is_active() {
            replay.stop();
        } else if !replay.start() {
            s.toasts.add_toast(adw::Toast::new(
                "Nothing to replay yet: this note has no writing",
            ));
        }
    });
    add_action(&state, "edit-pages", |s| {
        let note = s.note();
        if note.pages.borrow().is_some() {
            crate::pagemanager::close(&note, None);
        } else {
            crate::pagemanager::open(s, &note);
        }
    });
    // A blank page after the one in the middle of the view.
    add_action(&state, "add-page", |s| {
        let canvas = s.canvas();
        if !canvas.engine_ref().has_pages() {
            return;
        }
        let after = canvas.engine_ref().current_page() + 1;
        canvas.edit(|engine| engine.insert_pages(after, 1, Vec::new()));
        s.toasts
            .add_toast(adw::Toast::new(&format!("Added page {}", after + 1)));
    });
    add_action(&state, "import-rnote", |s| {
        document::spawn(s, document::import_rnote_dialog)
    });
    // Open a note by its path (the file manager, when Vesper is running).
    let open_file = gio::SimpleAction::new("open-file", Some(glib::VariantTy::STRING));
    let weak = Rc::downgrade(&state);
    open_file.connect_activate(move |_, param| {
        if let (Some(state), Some(path)) = (weak.upgrade(), param.and_then(|p| p.get::<String>())) {
            document::spawn(&state, async move |s| {
                document::open(s, path.into()).await;
            });
        }
    });
    window.add_action(&open_file);

    // "win.tool::pen" etc. (Ctrl+1..8) select a tool in the tool bar;
    // "win.tool::laser" etc. a tool behind "More tools".
    let tool = gio::SimpleAction::new("tool", Some(glib::VariantTy::STRING));
    let (tools, extras) = (state.toolbar.tools.clone(), state.toolbar.extras.clone());
    tool.connect_activate(move |_, param| {
        let Some(name) = param.and_then(|p| p.get::<String>()) else {
            return;
        };
        if crate::tools::Extra::from_id(&name).is_some() {
            extras.set_active_name(Some(&name));
            tools.set_active_name(Some(crate::tools::Tool::More.id()));
        } else {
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
                    let canvas = s.canvas();
                    imexport::import_file(&s, &canvas, path.into(), None).await;
                });
            }
        });
        window.add_action(&action);

        // "win.debug-scroll" scrolls down by pixels (VESPER_SCREENSHOT_SCROLL).
        let action = gio::SimpleAction::new("debug-scroll", Some(glib::VariantTy::DOUBLE));
        let weak = Rc::downgrade(&state);
        action.connect_activate(move |_, param| {
            if let (Some(state), Some(dy)) = (weak.upgrade(), param.and_then(|p| p.get::<f64>())) {
                state.canvas().pan_by(na::vector![0.0, dy]);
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

    start_autosave(&state);
    apply_shortcuts(&state);
    crate::theme::apply_all(&state.settings.borrow());
    // "Dark pages when the app is dark" follows the system's light/dark.
    adw::StyleManager::default().connect_dark_notify(glib::clone!(
        #[weak]
        state,
        move |_| {
            let setting = state.settings.borrow().dark_pages;
            for note in state.notes() {
                crate::theme::apply_dark_pages(&note.canvas, setting);
            }
        }
    ));

    // Save every note first, and ask about notes that were never saved.
    // This closure also keeps `state` alive for as long as the window exists.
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
                if tabs::save_all(&s).await {
                    s.close_confirmed.set(true);
                    window.close();
                }
            });
            glib::Propagation::Stop
        }
    ));

    // Reopen the notes of last time, and the given files.
    document::spawn(&state, async move |s| tabs::restore(&s, files).await);
    refresh_sidebar(&state);

    (window, state)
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
    connect_action(state, &action, f);
    action
}

/// Make `action` run `f`, as a window action.
fn connect_action(state: &State, action: &gio::SimpleAction, f: impl Fn(&State) + 'static) {
    let weak: Weak<AppState> = Rc::downgrade(state);
    action.connect_activate(move |_, _| {
        if let Some(state) = weak.upgrade() {
            f(&state);
        }
    });
    state.window.add_action(action);
}

fn icon_button(icon: &str, tooltip: &str, action: &str) -> gtk4::Button {
    gtk4::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .action_name(action)
        .build()
}

/// Show the shown note's name and folder in the header, and the "•" while
/// it has unsaved changes (see `tabs::update_title`).
pub fn show_title(state: &State, name: &str, folder: &str, modified: bool) {
    state
        .modified_dot
        .set_opacity(if modified { 1.0 } else { 0.0 });
    if state.title.label() != name {
        state.title.set_label(name);
        state.window.set_title(Some(&format!("{name} – Vesper")));
    }
    if state.subtitle.label() != folder {
        state.subtitle.set_visible(!folder.is_empty());
        state.subtitle.set_label(folder);
    }
}

pub fn refresh_sidebar(state: &State) {
    state
        .sidebar
        .refresh(&state.settings.borrow(), state.canvas().file().as_deref());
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
        if let Some(toggle) = state.toolbar.tools.toggle_by_name(tool.id()) {
            let action = format!("win.tool::{}", tool.id());
            toggle.set_tooltip(&crate::shortcuts::with_label(&app, tool.name(), &action));
        }
    }
    for extra in crate::tools::Extra::ALL {
        if let Some(toggle) = state.toolbar.extras.toggle_by_name(extra.id()) {
            let action = format!("win.tool::{}", extra.id());
            toggle.set_tooltip(&crate::shortcuts::with_label(&app, extra.name(), &action));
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
/// have changes, as set in Preferences (every tab, not only the shown one).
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
        for note in state.notes() {
            if note.canvas.is_modified()
                && !note.busy.get()
                && let Some(file) = note.canvas.file()
            {
                document::spawn(&state, async move |s| {
                    document::save_to(&s, &note, &file).await;
                });
            }
        }
        glib::ControlFlow::Continue
    });
    state.autosave.replace(Some(id));
}
