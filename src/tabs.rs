//! Tabs: every open note has its own tab, with its own canvas (strokes,
//! undo history, place and zoom) and what Vesper knows about its file.
//!
//! ```text
//! AppState ── tab_view ── page ── content: canvas + replay bar
//!          └─ notes: [Note, Note, …]   (one per page, same order not needed)
//! ```
//! The tool bar is shared: it works on the note you're looking at
//! (`Toolbar::show_on`), and all canvases share one set of pen settings.
//!
//! Rules (your choices):
//! - Opening a note gives it a new tab, or switches to its tab if it is
//!   open already. A new note you haven't written in yet is replaced.
//! - The tab bar shows only with 2 or more tabs.
//! - Closing the last tab starts a new empty note.
//! - Vesper reopens the tabs it had when it closed.

use crate::canvas::InkCanvas;
use crate::document;
use crate::versions::FileStamp;
use crate::window::State;
use adw::prelude::*;
use gtk4::{gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// One open note.
pub struct Note {
    pub canvas: InkCanvas,
    /// Ink replay and its bar under the canvas.
    pub replay: Rc<crate::replay::Replay>,
    page: OnceCell<adw::TabPage>,
    /// A save is running (prevents two saves at once).
    pub busy: Cell<bool>,
    /// The note's file as Vesper last read or wrote it, to notice when
    /// another program (e.g. sync) replaced it. See `versions.rs`.
    pub disk_stamp: Cell<Option<FileStamp>>,
    /// That replaced file was already pointed out to you.
    pub warned_stamp: Cell<Option<FileStamp>>,
    /// Watches the note's file for such changes.
    pub file_monitor: RefCell<Option<gio::FileMonitor>>,
    /// For a note imported from Rnote and not saved yet: where Save
    /// suggests putting it (next to the `.rnote`, as `.vspr`).
    pub import_name: RefCell<Option<PathBuf>>,
    /// Holds the canvas ("canvas") and, while you edit the pages, the page
    /// manager ("pages").
    pub stack: gtk4::Stack,
    /// The page manager, while it is shown.
    pub pages: RefCell<Option<Rc<crate::pagemanager::PageManager>>>,
}

pub type NoteRef = Rc<Note>;

impl Note {
    pub fn page(&self) -> Option<&adw::TabPage> {
        self.page.get()
    }

    /// The note's name: its file name, "Untitled" before it is saved.
    pub fn name(&self) -> String {
        self.canvas
            .file()
            .as_deref()
            .or(self.import_name.borrow().as_deref())
            .map(document::display_name)
            .unwrap_or_else(|| "Untitled".into())
    }

    /// A new note nobody has written in: opening a note replaces it
    /// instead of adding a tab next to it.
    pub fn is_blank(&self) -> bool {
        let engine = self.canvas.engine_ref();
        self.canvas.file().is_none()
            && self.import_name.borrow().is_none()
            && !self.canvas.is_modified()
            && !engine.can_undo()
            && engine.extract_document_content().strokes.is_empty()
    }
}

/// Make the tab view and its bar.
pub fn tab_view() -> (adw::TabView, adw::TabBar) {
    let view = adw::TabView::new();
    let bar = adw::TabBar::builder()
        .view(&view)
        .autohide(true) // only with 2 or more tabs
        .build();
    (view, bar)
}

/// The note in `page`.
pub fn note_of(state: &State, page: &adw::TabPage) -> Option<NoteRef> {
    state
        .notes
        .borrow()
        .iter()
        .find(|n| n.page() == Some(page))
        .cloned()
}

/// The tab that has the note at `path`, if it is open.
pub fn find(state: &State, path: &Path) -> Option<NoteRef> {
    state
        .notes
        .borrow()
        .iter()
        .find(|n| n.canvas.file().as_deref() == Some(path))
        .cloned()
}

/// Whether `note` is the one you're looking at.
pub fn is_current(state: &State, note: &Note) -> bool {
    note.page().is_some() && state.tab_view.selected_page().as_ref() == note.page()
}

/// Show `note`'s tab.
pub fn select(state: &State, note: &Note) {
    if let Some(page) = note.page() {
        state.tab_view.set_selected_page(page);
    }
}

/// Add a tab with a new empty note (using the last page settings you
/// chose) and show it.
pub fn add(state: &State) -> NoteRef {
    let canvas = InkCanvas::with_config(&state.toolbar_target.engine_config());
    canvas.new_document(state.settings.borrow().new_document.clone());
    {
        let settings = state.settings.borrow();
        crate::theme::apply_dark_pages(&canvas, settings.dark_pages);
        canvas.set_touch_draws(settings.touch_draws);
        canvas.set_pen_pointer(settings.pen_pointer);
        canvas.set_scroll_speed(settings.scroll_speed.factor());
    }
    let replay = crate::replay::Replay::new(&canvas);
    let note = Rc::new(Note {
        canvas: canvas.clone(),
        replay: replay.clone(),
        page: OnceCell::new(),
        busy: Cell::new(false),
        disk_stamp: Cell::new(None),
        warned_stamp: Cell::new(None),
        file_monitor: RefCell::new(None),
        import_name: RefCell::new(None),
        stack: gtk4::Stack::new(),
        pages: RefCell::new(None),
    });

    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content.append(&crate::canvas::with_scroll_bars(&canvas));
    content.append(&replay.bar);
    note.stack.add_named(&content, Some("canvas"));
    state.toolbar.follow(&canvas);
    crate::imexport::setup_drop_target(state, &canvas);
    follow_engine(state, &note);

    state.notes.borrow_mut().push(note.clone());
    let page = state.tab_view.append(&note.stack);
    let _ = note.page.set(page.clone());
    update_title(state, &note);
    // The first page is chosen by the tab view itself, before the note
    // knew its page; otherwise choosing it calls `on_selected`.
    if state.tab_view.selected_page().as_ref() == Some(&page) {
        on_selected(state);
    } else {
        state.tab_view.set_selected_page(&page);
    }
    note
}

/// The tab to open a note in: the one you're looking at if it is a blank
/// new note, else a new one.
pub fn for_opening(state: &State) -> NoteRef {
    let current = state.note();
    if current.is_blank() {
        current
    } else {
        add(state)
    }
}

/// Keep the header and tab title in step with `note`'s engine.
fn follow_engine(state: &State, note: &NoteRef) {
    let (weak_state, weak_note): (Weak<_>, Weak<Note>) =
        (Rc::downgrade(state), Rc::downgrade(note));
    note.canvas.connect_ui_update(move |_, flags| {
        let (Some(state), Some(note)) = (weak_state.upgrade(), weak_note.upgrade()) else {
            return;
        };
        if flags.store_modified {
            update_title(&state, &note);
            crate::pagemanager::note_changed(&note);
        }
        if !is_current(&state, &note) {
            return;
        }
        if let Some(hide) = flags.hide_undo {
            state.undo.set_enabled(!hide);
        }
        if let Some(hide) = flags.hide_redo {
            state.redo.set_enabled(!hide);
        }
        if flags.zoomed || flags.zoomed_temporarily || flags.refresh_ui {
            show_zoom(&state, &note);
        }
        if flags.refresh_ui {
            state
                .page_settings
                .refresh(&note.canvas.engine_ref().document.config);
        }
    });
}

fn show_zoom(state: &State, note: &Note) {
    let zoom = note.canvas.engine_ref().camera.total_zoom();
    state
        .zoom_button
        .set_label(&format!("{:.0}%", zoom * 100.0));
}

/// A tab was chosen: the tool bar, header and sidebar follow it.
pub fn on_selected(state: &State) {
    let Some(page) = state.tab_view.selected_page() else {
        return;
    };
    let Some(note) = note_of(state, &page) else {
        return;
    };
    state.toolbar.show_on(&note.canvas);
    {
        let engine = note.canvas.engine_ref();
        state.undo.set_enabled(engine.can_undo());
        state.redo.set_enabled(engine.can_redo());
        state.page_settings.refresh(&engine.document.config);
    }
    show_zoom(state, &note);
    update_title(state, &note);
    crate::window::refresh_sidebar(state);
    remember(state);
    note.canvas.grab_focus();
}

/// Show `note`'s name and "•" for unsaved changes on its tab, and in the
/// header if you're looking at it. Called after every stroke, so text is
/// only set when it differs.
pub fn update_title(state: &State, note: &Note) {
    let name = note.name();
    let modified = note.canvas.is_modified();
    let file = note.canvas.file();
    if let Some(page) = note.page() {
        let title = if modified {
            format!("• {name}")
        } else {
            name.clone()
        };
        if page.title() != title {
            page.set_title(&title);
        }
        let tip = file
            .as_deref()
            .map(|f| f.display().to_string())
            .unwrap_or_else(|| "Not saved yet".into());
        // The tab's tooltip is markup: a "&" in a folder name would hide it.
        let tip = glib::markup_escape_text(&tip).to_string();
        if page.tooltip().as_deref() != Some(tip.as_str()) {
            page.set_tooltip(&tip);
        }
    }
    if is_current(state, note) {
        let folder = file
            .as_deref()
            .and_then(Path::parent)
            .map(|f| f.display().to_string())
            .unwrap_or_default();
        crate::window::show_title(state, &name, &folder, modified);
    }
}

/// Remember which notes have tabs (for the next start). Not while the
/// tabs of last time are being opened, nor while the window closes (its
/// tabs go away then).
pub fn remember(state: &State) {
    if !state.tabs_restored.get() || state.close_confirmed.get() {
        return;
    }
    let view = &state.tab_view;
    let (mut files, mut active) = (Vec::new(), 0);
    for i in 0..view.n_pages() {
        let page = view.nth_page(i);
        let Some(file) = note_of(state, &page).and_then(|n| n.canvas.file()) else {
            continue;
        };
        if view.selected_page().as_ref() == Some(&page) {
            active = files.len();
        }
        files.push(file);
    }
    let mut settings = state.settings.borrow_mut();
    if settings.open_tabs != files || settings.active_tab != active {
        settings.open_tabs = files;
        settings.active_tab = active;
        settings.save();
    }
}

/// Closing a tab: its note is saved first (or you're asked, for a note
/// that was never saved). Closing the last tab starts a new empty note.
pub fn handle_closing(state: &State) {
    let weak = Rc::downgrade(state);
    state.tab_view.connect_close_page(move |view, page| {
        let Some(state) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let Some(note) = note_of(&state, page) else {
            return glib::Propagation::Proceed;
        };
        let (view, page) = (view.clone(), page.clone());
        document::spawn(&state, async move |s| {
            select(&s, &note);
            let close = document::ensure_saved(s.clone(), note.clone()).await;
            if close {
                note.replay.stop();
                s.notes.borrow_mut().retain(|n| !Rc::ptr_eq(n, &note));
            }
            view.close_page_finish(&page, close);
            if close {
                if view.n_pages() == 0 {
                    add(&s);
                }
                remember(&s);
            }
        });
        glib::Propagation::Stop
    });
    let weak = Rc::downgrade(state);
    state.tab_view.connect_selected_page_notify(move |_| {
        if let Some(state) = weak.upgrade() {
            on_selected(&state);
        }
    });
    let weak = Rc::downgrade(state);
    state.tab_view.connect_page_reordered(move |_, _, _| {
        if let Some(state) = weak.upgrade() {
            remember(&state);
        }
    });
}

/// Before the window closes: save every note (asking about notes that were
/// never saved, showing each one). `false` if you cancelled.
pub async fn save_all(state: &State) -> bool {
    let notes: Vec<NoteRef> = state.notes.borrow().clone();
    for note in notes {
        if note.canvas.is_modified() && note.canvas.file().is_none() {
            select(state, &note);
        }
        if !document::ensure_saved(state.clone(), note.clone()).await {
            return false;
        }
    }
    // Notes saved just now (e.g. "Save As…") are reopened next time too.
    remember(state);
    true
}

/// At start: reopen the tabs of last time, then open `files` (from the
/// file manager). Without either, the last note you used.
pub async fn restore(state: &State, files: Vec<PathBuf>) {
    let (tabs, active) = {
        let settings = state.settings.borrow();
        let tabs = if settings.open_tabs.is_empty() {
            // Vesper 0.2 and older remembered only the last note.
            settings.recent_files.iter().take(1).cloned().collect()
        } else {
            settings.open_tabs.clone()
        };
        (tabs, settings.active_tab)
    };
    let mut shown = None;
    for (i, path) in tabs.iter().enumerate() {
        if path.is_file() && document::open(state.clone(), path.clone()).await && i == active {
            shown = find(state, path);
        }
    }
    if let Some(note) = &shown {
        select(state, note);
    }
    for file in files {
        document::open(state.clone(), file).await;
    }
    state.tabs_restored.set(true);
    remember(state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{draw_stroke, note_bytes, run_until, strokes_in_file, test_app};
    use crate::tools::Tool;
    use vesper_engine::pens::PenStyle;

    /// A real window, as Vesper starts it.
    struct Win {
        window: adw::ApplicationWindow,
        state: State,
        _app: adw::Application,
    }

    impl Drop for Win {
        fn drop(&mut self) {
            crate::testutil::discard_window(&self.window, &self.state);
        }
    }

    impl Win {
        fn start(files: Vec<PathBuf>) -> Self {
            let app = test_app();
            let (window, state) = crate::window::build_with_state(&app, files);
            assert!(run_until(|| state.tabs_restored.get()));
            Self {
                window,
                state,
                _app: app,
            }
        }

        fn tabs(&self) -> i32 {
            self.state.tab_view.n_pages()
        }

        fn open(&self, path: &Path) {
            let path = path.to_string_lossy().to_variant();
            let _ = WidgetExt::activate_action(&self.window, "win.open-file", Some(&path));
        }

        fn shown_file(&self) -> Option<PathBuf> {
            self.state.canvas().file()
        }
    }

    fn strokes(note: &Note) -> usize {
        note.canvas
            .engine_ref()
            .extract_document_content()
            .strokes
            .len()
    }

    /// Write on `note`, like with the pen.
    fn write(note: &Note) {
        draw_stroke(
            &mut note.canvas.engine_mut(),
            &[(150.0, 600.0), (350.0, 620.0)],
        );
        note.canvas.handle_widget_flags(vesper_engine::WidgetFlags {
            store_modified: true,
            ..Default::default()
        });
    }

    /// Notes A (1 stroke) and B (2 strokes) in a fresh folder, and no tabs
    /// or tool choices (e.g. the Select tool) remembered from other tests.
    fn two_notes() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let mut settings = crate::settings::Settings::load();
        settings.open_tabs.clear();
        settings.recent_files.clear();
        settings.tools.clear();
        settings.save();
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("A.vspr"), dir.path().join("B.vspr"));
        std::fs::write(&a, note_bytes(1)).unwrap();
        std::fs::write(&b, note_bytes(2)).unwrap();
        (dir, a, b)
    }

    #[test]
    fn each_note_opens_in_its_own_tab() {
        gtk4::test_synced(|| {
            let (_dir, a, b) = two_notes();
            let w = Win::start(vec![a.clone()]);
            // The new note Vesper starts with was replaced, not kept.
            assert_eq!(w.tabs(), 1);
            assert_eq!(w.shown_file().as_deref(), Some(a.as_path()));

            w.open(&b);
            assert!(run_until(|| w.tabs() == 2));
            assert_eq!(w.shown_file().as_deref(), Some(b.as_path()));
            assert_eq!(strokes(&w.state.note()), 2);
            // Opening an open note shows its tab.
            w.open(&a);
            assert!(run_until(|| w.shown_file().as_deref() == Some(a.as_path())));
            assert_eq!(w.tabs(), 2);
            assert_eq!(w.window.title().as_deref(), Some("A – Vesper"));

            // Each tab has its own note: writing in A leaves B alone.
            let note_a = w.state.note();
            write(&note_a);
            let note_b = find(&w.state, &b).unwrap();
            assert_eq!((strokes(&note_a), strokes(&note_b)), (2, 2));
            assert!(!note_b.canvas.is_modified());
            assert_eq!(note_a.page().unwrap().title(), "• A");
            assert_eq!(note_b.page().unwrap().title(), "B");

            // New Note: another tab.
            let _ = WidgetExt::activate_action(&w.window, "win.new", None);
            assert_eq!(w.tabs(), 3);
            assert!(w.state.note().is_blank());
        });
    }

    /// The tool bar works on the tab you're looking at.
    #[test]
    fn the_tool_bar_follows_the_tabs() {
        gtk4::test_synced(|| {
            let (_dir, a, b) = two_notes();
            let w = Win::start(vec![a.clone(), b.clone()]);
            let _ = WidgetExt::activate_action(
                &w.window,
                "win.tool",
                Some(&Tool::Select.id().to_variant()),
            );
            // The pen the note's engine really uses (not just the setting).
            let style = |n: &Note| {
                use vesper_engine::pens::PenBehaviour;
                n.canvas.engine_mut().penholder.current_pen_ref().style()
            };
            assert!(matches!(style(&w.state.note()), PenStyle::Selector));
            // A was opened before the Select tool was chosen; showing it
            // gives it the Select tool too.
            let note_a = find(&w.state, &a).unwrap();
            assert!(matches!(style(&note_a), PenStyle::Brush));
            select(&w.state, &note_a);
            assert!(matches!(style(&note_a), PenStyle::Selector));
            // All tabs share the pen settings.
            let note_b = find(&w.state, &b).unwrap();
            let marker = |n: &Note| {
                n.canvas
                    .engine_config()
                    .read()
                    .pens_config
                    .brush_config
                    .marker_options
                    .stroke_width
            };
            note_a
                .canvas
                .engine_config()
                .write()
                .pens_config
                .brush_config
                .marker_options
                .stroke_width = 77.0;
            assert_eq!(marker(&note_b), 77.0);
        });
    }

    #[test]
    fn closing_a_tab_saves_it_and_the_last_tab_leaves_a_new_note() {
        gtk4::test_synced(|| {
            let (_dir, a, b) = two_notes();
            let w = Win::start(vec![a.clone(), b.clone()]);
            let note_a = find(&w.state, &a).unwrap();
            select(&w.state, &note_a);
            write(&note_a);
            let _ = WidgetExt::activate_action(&w.window, "win.close-tab", None);
            assert!(run_until(|| w.tabs() == 1));
            assert_eq!(strokes_in_file(&a), 2, "closing saved your writing");
            assert_eq!(w.shown_file().as_deref(), Some(b.as_path()));

            let _ = WidgetExt::activate_action(&w.window, "win.close-tab", None);
            assert!(run_until(|| w.shown_file().is_none()));
            assert_eq!(w.tabs(), 1);
            assert!(w.state.note().is_blank());
        });
    }

    /// A save keeps working on its own note when you switch tabs while
    /// the file is being written.
    #[test]
    fn switching_tabs_during_a_save_is_safe() {
        gtk4::test_synced(|| {
            let (_dir, a, b) = two_notes();
            let w = Win::start(vec![a.clone(), b.clone()]);
            let (note_a, note_b) = (find(&w.state, &a).unwrap(), find(&w.state, &b).unwrap());
            select(&w.state, &note_a);
            write(&note_a);
            write(&note_b);
            let _ = WidgetExt::activate_action(&w.window, "win.save", None);
            select(&w.state, &note_b);
            assert!(run_until(
                || !note_a.canvas.is_modified() && !note_a.busy.get()
            ));
            assert_eq!(strokes_in_file(&a), 2);
            // B still has its unsaved writing, and its file is as it was.
            assert!(note_b.canvas.is_modified());
            assert_eq!(strokes_in_file(&b), 2);
            assert_eq!(note_b.canvas.file().as_deref(), Some(b.as_path()));
        });
    }

    /// Moving a tab is remembered for next time.
    #[test]
    fn a_moved_tab_keeps_its_place_next_time() {
        gtk4::test_synced(|| {
            let (_dir, a, b) = two_notes();
            let w = Win::start(vec![a.clone(), b.clone()]);
            let note_b = find(&w.state, &b).unwrap();
            w.state.tab_view.reorder_page(note_b.page.get().unwrap(), 0);
            let settings = crate::settings::Settings::load();
            assert_eq!(settings.open_tabs, [b.clone(), a.clone()]);
        });
    }

    #[test]
    fn the_tabs_come_back_after_a_restart() {
        gtk4::test_synced(|| {
            let (_dir, a, b) = two_notes();
            {
                let w = Win::start(vec![a.clone(), b.clone()]);
                w.window.present();
                select(&w.state, &find(&w.state, &a).unwrap());
                // A new note you didn't write in isn't asked about.
                let _ = WidgetExt::activate_action(&w.window, "win.new", None);
                select(&w.state, &find(&w.state, &a).unwrap());
                w.window.close();
                assert!(run_until(|| w.state.close_confirmed.get()));
            }
            let w = Win::start(Vec::new());
            assert_eq!(w.tabs(), 2);
            assert_eq!(w.shown_file().as_deref(), Some(a.as_path()));
            assert!(find(&w.state, &b).is_some());
        });
    }
}
