//! Opening, saving and creating notes (`.vspr` files, see `notefile`), and
//! importing notes from Rnote (`.rnote`).
//!
//! Most functions here are `async`: file dialogs, reading/writing files and
//! (de)compressing notes take time, and `await` lets the window stay
//! responsive meanwhile. They are started with `glib::spawn_future_local`.
//!
//! Saving rule (like OneNote): a note that already has a file is saved
//! automatically (on a timer, and before opening another note or quitting).
//! Only a never-saved note asks "Save changes?".
//!
//! Safety (see `versions.rs`): a save never overwrites a file that another
//! program (e.g. sync from your laptop) replaced since Vesper read it; your
//! version is saved as a copy next to it instead. Before a save replaces a
//! file, its old content is kept as an earlier version.

use crate::notefile;
use crate::versions::{self, FileStamp};
use crate::window::State;
use adw::prelude::*;
use gtk4::{gio, glib};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use vesper_engine::document::DocumentConfig;

/// Run an async document action without blocking the window.
pub fn spawn(state: &State, action: impl AsyncFnOnce(State) + 'static) {
    let state = state.clone();
    glib::spawn_future_local(async move { action(state).await });
}

fn note_filter() -> gio::ListStore {
    let filter = gtk4::FileFilter::new();
    filter.set_name(Some("Vesper notes (.vspr)"));
    filter.add_suffix(notefile::EXTENSION);
    let filters = gio::ListStore::new::<gtk4::FileFilter>();
    filters.append(&filter);
    filters
}

/// Show a short message at the bottom of the window.
pub fn toast(state: &State, message: &str) {
    state.toasts.add_toast(adw::Toast::new(message));
}

/// Make sure the current note's changes are safe before it is replaced or
/// the window closes. Returns `false` if the user cancelled.
pub async fn ensure_saved(state: State) -> bool {
    if !state.canvas.is_modified() {
        return true;
    }
    // A note with a file is simply saved. Only if that fails (e.g. the
    // folder is gone) do we ask, so the window can still be closed.
    let body = if state.canvas.file().is_some() {
        if save(state.clone()).await {
            return true;
        }
        "This note could not be saved to its file. Save it somewhere else?"
    } else {
        "This note has never been saved. If you don't save it, your writing will be lost."
    };

    let dialog = adw::AlertDialog::new(Some("Save this note?"), Some(body));
    dialog.add_responses(&[
        ("cancel", "Cancel"),
        ("discard", "Don't Save"),
        ("save", "Save As…"),
    ]);
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");

    match dialog.choose_future(Some(&state.window)).await.as_str() {
        "save" => save_as(state).await,
        "discard" => true,
        _ => false,
    }
}

/// Save to the note's file, or ask for a file name if it has none.
pub async fn save(state: State) -> bool {
    match state.canvas.file() {
        Some(file) => save_to(&state, &file).await,
        None => save_as(state).await,
    }
}

/// Ask for a file name, then save there.
pub async fn save_as(state: State) -> bool {
    let dialog = gtk4::FileDialog::builder()
        .title("Save Note")
        .filters(&note_filter())
        .build();
    // The note's own name, or for an imported note the Rnote note's name.
    let current = state
        .canvas
        .file()
        .or_else(|| state.import_name.borrow().clone());
    if let Some(folder) = default_folder(&state) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let name = current
        .as_deref()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("Untitled.{}", notefile::EXTENSION));
    dialog.set_initial_name(Some(&name));

    let Ok(file) = dialog.save_future(Some(&state.window)).await else {
        return false; // dialog cancelled
    };
    let Some(mut path) = file.path() else {
        toast(&state, "Can only save to local folders");
        return false;
    };
    if path
        .extension()
        .is_none_or(|ext| ext != notefile::EXTENSION)
    {
        path.set_extension(notefile::EXTENSION);
    }
    save_to(&state, &path).await
}

/// Wait until no save is running.
async fn wait_for_save(state: &State) {
    while state.busy.get() {
        glib::timeout_future(Duration::from_millis(20)).await;
    }
}

/// Write the note to `path`. Returns `true` on success.
pub async fn save_to(state: &State, path: &Path) -> bool {
    // One save at a time: wait for a running one (e.g. autosave) to finish.
    wait_for_save(state).await;
    state.busy.set(true);
    // Was the note's file replaced since Vesper read or wrote it? Then
    // don't overwrite that version: save yours as a copy next to it.
    let changed_elsewhere =
        state.canvas.file().as_deref() == Some(path) && changed_on_disk(state, path);
    let target = if changed_elsewhere {
        versions::conflict_copy(path, &now_text())
    } else {
        // Keep the version that is about to be replaced.
        if let Err(e) = versions::keep(&versions::root(), path, false) {
            tracing::warn!(
                "keeping an earlier version of {} failed: {e}",
                path.display()
            );
        }
        path.to_path_buf()
    };
    let result = write_note(state, &target).await;
    state.busy.set(false);

    match result {
        Ok(()) => {
            state.disk_stamp.set(FileStamp::of(&target));
            let new_file = state.canvas.file().as_deref() != Some(target.as_path());
            state.canvas.set_file(Some(&target));
            state.import_name.replace(None);
            if new_file {
                watch_file(state);
            }
            if new_file
                || state
                    .settings
                    .borrow()
                    .recent_files
                    .first()
                    .map(PathBuf::as_path)
                    != Some(target.as_path())
            {
                remember_recent(state, &target);
            } else {
                crate::window::update_title(state); // just hide the "•"
            }
            if changed_elsewhere {
                saved_as_copy(state, path, &target);
            }
            true
        }
        Err(e) => {
            state.canvas.set_modified(true); // the changes are still unsaved
            crate::window::update_title(state);
            tracing::warn!("saving {} failed: {e:#}", path.display());
            toast(state, &format!("Saving failed: {e}"));
            false
        }
    }
}

async fn write_note(state: &State, path: &Path) -> anyhow::Result<()> {
    // The note is copied right here (quick: the strokes are shared, not
    // duplicated), then turned into a file on a background thread. So
    // "unsaved changes" is cleared now: anything you write while the file
    // is being written sets it again.
    let snapshot = state.canvas.engine_ref().take_snapshot();
    state.canvas.set_modified(false);
    let bytes = notefile::encode(snapshot).await?;
    write_file(path, bytes).await
}

/// Write `bytes` to `path`. `replace_contents` writes to a temporary file
/// and renames it, so an old file stays intact if anything goes wrong.
pub async fn write_file(path: &Path, bytes: Vec<u8>) -> anyhow::Result<()> {
    gio::File::for_path(path)
        .replace_contents_future(
            bytes,
            None,
            false,
            gio::FileCreateFlags::REPLACE_DESTINATION,
        )
        .await
        .map_err(|(_, e)| e)?;
    Ok(())
}

/// Folder that file dialogs start in: the note's folder, else the notes folder.
pub fn default_folder(state: &State) -> Option<PathBuf> {
    state
        .canvas
        .file()
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .or_else(|| {
            let imported = state.import_name.borrow();
            imported
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
        })
        .or_else(|| state.settings.borrow().notes_folder.clone())
}

/// Show the "Open" dialog.
pub async fn open_dialog(state: State) {
    let dialog = gtk4::FileDialog::builder()
        .title("Open Note")
        .filters(&note_filter())
        .build();
    if let Some(folder) = state.settings.borrow().notes_folder.clone() {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    if let Ok(file) = dialog.open_future(Some(&state.window)).await {
        match file.path() {
            Some(path) => {
                open(state, path).await;
            }
            None => toast(&state, "Can only open notes from local folders"),
        }
    }
}

/// Open the note at `path` (after making sure the current one is saved).
/// Returns `true` if the note is open afterwards. An Rnote note is
/// imported instead (it opens as a new, unsaved Vesper note).
pub async fn open(state: State, path: PathBuf) -> bool {
    if notefile::is_rnote(&path) {
        return import_rnote(state, path).await;
    }
    if state.canvas.file().as_deref() == Some(path.as_path()) {
        return true; // already open
    }
    if !ensure_saved(state.clone()).await {
        return false;
    }
    // The stamp is taken before reading: if the file changes meanwhile,
    // the next check notices.
    let stamp = FileStamp::of(&path);
    match read_note(&path).await {
        Ok(snapshot) => {
            state.canvas.load_snapshot(snapshot, Some(&path), false);
            state.import_name.replace(None);
            state.disk_stamp.set(stamp);
            watch_file(&state);
            remember_recent(&state, &path);
            warn_missing_fonts(&state);
            true
        }
        Err(e) => {
            tracing::warn!("opening {} failed: {e:#}", path.display());
            toast(
                &state,
                &format!("Could not open “{}”: {e}", display_name(&path)),
            );
            false
        }
    }
}

/// Whether the file at `path` is not what Vesper last read or wrote there.
/// A missing file is no conflict: saving simply writes it again.
fn changed_on_disk(state: &State, path: &Path) -> bool {
    match (state.disk_stamp.get(), FileStamp::of(path)) {
        (Some(known), Some(now)) => known != now,
        _ => false,
    }
}

/// Like "2026-12-16 14-30", for file names.
fn now_text() -> String {
    glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%d %H-%M"))
        .map(String::from)
        .unwrap_or_default()
}

/// Tell that your writing went into `copy` because `original` was changed
/// elsewhere, with a button to look at that other version.
fn saved_as_copy(state: &State, original: &Path, copy: &Path) {
    let toast = adw::Toast::builder()
        .title(format!(
            "“{}” was changed on another computer, so your writing was saved as “{}”",
            display_name(original),
            display_name(copy)
        ))
        .button_label("Open Other Version")
        .timeout(0)
        .build();
    let weak = Rc::downgrade(state);
    let original = original.to_path_buf();
    toast.connect_button_clicked(move |_| {
        if let Some(state) = weak.upgrade() {
            let original = original.clone();
            spawn(&state, async move |s| {
                open(s, original).await;
            });
        }
    });
    state.toasts.add_toast(toast);
}

/// Watch the open note's file, to notice when another program (e.g. sync)
/// replaces it.
fn watch_file(state: &State) {
    state.file_monitor.replace(None);
    let Some(path) = state.canvas.file() else {
        return;
    };
    let monitor = match gio::File::for_path(&path)
        .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
    {
        Ok(monitor) => monitor,
        Err(e) => {
            tracing::warn!("cannot watch {}: {e}", path.display());
            return;
        }
    };
    let weak = Rc::downgrade(state);
    let pending = Rc::new(Cell::new(false));
    monitor.connect_changed(move |_, _, _, _| {
        // Programs write in several steps: look once things settled.
        if pending.replace(true) {
            return;
        }
        let (weak, pending, path) = (weak.clone(), pending.clone(), path.clone());
        glib::timeout_add_local_once(Duration::from_millis(700), move || {
            pending.set(false);
            if let Some(state) = weak.upgrade() {
                spawn(&state, async move |s| file_changed(s, path).await);
            }
        });
    });
    state.file_monitor.replace(Some(monitor));
}

/// The open note's file changed on disk. If it wasn't Vesper: reload it
/// when you haven't changed anything since; otherwise say that your
/// changes will go into a copy (see `save_to`).
async fn file_changed(state: State, path: PathBuf) {
    if state.canvas.file().as_deref() != Some(path.as_path())
        || state.busy.get()
        || !changed_on_disk(&state, &path)
    {
        return;
    }
    let Some(stamp) = FileStamp::of(&path) else {
        return;
    };
    if state.canvas.is_modified() {
        if state.warned_stamp.replace(Some(stamp)) != Some(stamp) {
            toast(
                &state,
                &format!(
                    "“{}” was changed on another computer. Your changes will be saved as a copy next to it.",
                    display_name(&path)
                ),
            );
        }
        return;
    }
    // What you see is the version that was just replaced: keep it first.
    if let Some(old) = state.disk_stamp.get() {
        let snapshot = state.canvas.engine_ref().take_snapshot();
        if let Ok(bytes) = notefile::encode(snapshot).await
            && let Err(e) = versions::keep_bytes(&versions::root(), &path, old.modified(), &bytes)
        {
            tracing::warn!(
                "keeping the replaced version of {} failed: {e}",
                path.display()
            );
        }
    }
    let Ok(snapshot) = read_note(&path).await else {
        return; // not completely written yet: the next change event retries
    };
    if state.canvas.is_modified() || state.canvas.file().as_deref() != Some(path.as_path()) {
        return; // you wrote or switched notes meanwhile
    }
    state.canvas.load_snapshot(snapshot, Some(&path), true);
    state.disk_stamp.set(Some(stamp));
    crate::window::update_title(&state);
    toast(
        &state,
        &format!(
            "“{}” was updated with changes from another computer",
            display_name(&path)
        ),
    );
}

/// "Earlier Versions…": the kept versions of the open note, each with a
/// Restore button.
pub fn show_versions(state: &State) {
    let Some(note) = state.canvas.file() else {
        return toast(
            state,
            "Save the note first. From then on, Vesper keeps earlier versions of it.",
        );
    };
    let dialog = adw::Dialog::builder()
        .title("Earlier Versions")
        .content_width(460)
        .content_height(520)
        .build();
    let group = adw::PreferencesGroup::builder()
        .title(display_name(&note))
        .description(format!(
            "Vesper keeps a version about every {} minutes while you work (the last {}). \
             Restoring keeps the current version here too.",
            versions::INTERVAL.as_secs() / 60,
            versions::KEEP
        ))
        .build();
    let list = versions::list(&versions::root(), &note);
    if list.is_empty() {
        group.add(
            &adw::ActionRow::builder()
                .title("No earlier versions yet")
                .build(),
        );
    }
    for version in list {
        let when = when_text(version.saved);
        let size = std::fs::metadata(&version.file).map_or(0, |m| m.len());
        let row = adw::ActionRow::builder()
            .title(&when)
            .subtitle(glib::format_size(size))
            .build();
        let button = gtk4::Button::builder()
            .label("Restore")
            .valign(gtk4::Align::Center)
            .build();
        let weak = Rc::downgrade(state);
        let (note, dialog_ref) = (note.clone(), dialog.downgrade());
        button.connect_clicked(move |_| {
            if let Some(dialog) = dialog_ref.upgrade() {
                dialog.close();
            }
            if let Some(state) = weak.upgrade() {
                let (note, file, when) = (note.clone(), version.file.clone(), when.clone());
                spawn(&state, async move |s| restore(s, note, file, when).await);
            }
        });
        row.add_suffix(&button);
        group.add(&row);
    }
    let page = adw::PreferencesPage::new();
    page.add(&group);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    dialog.set_child(Some(&view));
    dialog.present(Some(&state.window));
}

/// Like "Today, 14:30", "Yesterday, 09:05" or "3 December 2026, 18:20".
fn when_text(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (Ok(then), Ok(now)) = (
        glib::DateTime::from_unix_local(secs),
        glib::DateTime::now_local(),
    ) else {
        return String::new();
    };
    let day = |d: &glib::DateTime| (d.year(), d.day_of_year());
    let yesterday = now.add_days(-1).ok();
    let format = if day(&then) == day(&now) {
        "Today, %H:%M"
    } else if yesterday.as_ref().map(day) == Some(day(&then)) {
        "Yesterday, %H:%M"
    } else {
        "%-e %B %Y, %H:%M"
    };
    then.format(format).map(String::from).unwrap_or_default()
}

/// Make the open note `note` look like the kept `version` again. The
/// version it replaces is kept first, so this can be undone the same way.
async fn restore(state: State, note: PathBuf, version: PathBuf, when: String) {
    let is_open = |s: &State| s.canvas.file().as_deref() == Some(note.as_path());
    if !is_open(&state) {
        return;
    }
    // Your latest writing goes into the file (and so into the versions).
    if state.canvas.is_modified() && (!save_to(&state, &note).await || !is_open(&state)) {
        return;
    }
    // A save may still be writing the file (e.g. autosave): keep what it
    // writes, not what was there before.
    wait_for_save(&state).await;
    if let Err(e) = versions::keep(&versions::root(), &note, true) {
        return toast(&state, &format!("Restoring failed: {e}"));
    }
    match read_note(&version).await {
        Ok(snapshot) if is_open(&state) => {
            state.canvas.load_snapshot(snapshot, Some(&note), true);
            state.canvas.set_modified(true);
            if save_to(&state, &note).await {
                toast(
                    &state,
                    &format!(
                        "Restored the version from {when}. The one before is in Earlier Versions."
                    ),
                );
            }
        }
        Ok(_) => {}
        Err(e) => toast(&state, &format!("Restoring failed: {e}")),
    }
}

/// Text in a font this computer lacks is drawn with another font, so it
/// can wrap differently and no longer line up with handwriting next to it.
fn warn_missing_fonts(state: &State) {
    let missing = crate::fonts::missing(crate::fonts::used_in(&state.canvas.engine_ref()));
    if !missing.is_empty() {
        toast(
            state,
            &format!(
                "This note's text uses fonts missing here ({}), so it may look different",
                missing.join(", ")
            ),
        );
    }
}

async fn read_note(path: &Path) -> anyhow::Result<vesper_engine::engine::EngineSnapshot> {
    let (bytes, _etag) = gio::File::for_path(path).load_contents_future().await?;
    notefile::decode(bytes.to_vec()).await
}

/// "Import Rnote Note…": pick an `.rnote` file and import it.
pub async fn import_rnote_dialog(state: State) {
    let filter = gtk4::FileFilter::new();
    filter.set_name(Some("Rnote notes (.rnote)"));
    filter.add_suffix("rnote");
    let filters = gio::ListStore::new::<gtk4::FileFilter>();
    filters.append(&filter);
    let dialog = gtk4::FileDialog::builder()
        .title("Import Rnote Note")
        .filters(&filters)
        .build();
    if let Some(folder) = default_folder(&state) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    if let Ok(file) = dialog.open_future(Some(&state.window)).await {
        match file.path() {
            Some(path) => {
                import_rnote(state, path).await;
            }
            None => toast(&state, "Can only import notes from local folders"),
        }
    }
}

/// Open an Rnote note as a new Vesper note that isn't saved yet. The
/// `.rnote` file itself is never changed. Saving suggests the same name
/// with `.vspr`, in the same folder.
pub async fn import_rnote(state: State, path: PathBuf) -> bool {
    if !ensure_saved(state.clone()).await {
        return false;
    }
    let result = async {
        let (bytes, _etag) = gio::File::for_path(&path).load_contents_future().await?;
        notefile::import_rnote(bytes.to_vec()).await
    }
    .await;
    let snapshot = match result {
        Ok(snapshot) => snapshot,
        Err(e) => {
            tracing::warn!("importing {} failed: {e:#}", path.display());
            toast(
                &state,
                &format!("Could not import “{}”: {e}", display_name(&path)),
            );
            return false;
        }
    };
    state.canvas.load_snapshot(snapshot, None, false);
    state.canvas.set_modified(true); // not saved as a Vesper note yet
    state.disk_stamp.set(None);
    state.file_monitor.replace(None);
    state
        .import_name
        .replace(Some(path.with_extension(notefile::EXTENSION)));
    crate::window::update_title(&state);
    crate::window::refresh_sidebar(&state);
    warn_missing_fonts(&state);

    let toast = adw::Toast::builder()
        .title(format!(
            "Imported “{}” from Rnote. Save it to keep it as a Vesper note.",
            display_name(&path)
        ))
        .button_label("Save…")
        .timeout(10)
        .build();
    let weak = Rc::downgrade(&state);
    toast.connect_button_clicked(move |_| {
        if let Some(state) = weak.upgrade() {
            spawn(&state, async move |s| {
                save(s).await;
            });
        }
    });
    state.toasts.add_toast(toast);
    true
}

/// Start a new empty note, using the last page settings you chose.
pub async fn new_note(state: State) {
    if !ensure_saved(state.clone()).await {
        return;
    }
    let config: DocumentConfig = state.settings.borrow().new_document.clone();
    state.canvas.new_document(config);
    state.import_name.replace(None);
    state.disk_stamp.set(None);
    state.file_monitor.replace(None);
    crate::window::update_title(&state);
    crate::window::refresh_sidebar(&state);
}

/// Let the user pick the notes folder shown in the sidebar.
pub async fn choose_notes_folder(state: State) {
    let dialog = gtk4::FileDialog::builder()
        .title("Choose Notes Folder")
        .build();
    if let Ok(folder) = dialog.select_folder_future(Some(&state.window)).await
        && let Some(path) = folder.path()
    {
        state.settings.borrow_mut().notes_folder = Some(path);
        state.settings.borrow().save();
        crate::window::refresh_sidebar(&state);
        crate::window::watch_notes_folder(&state);
    }
}

/// Add `path` to the recent files and update title + sidebar.
fn remember_recent(state: &State, path: &Path) {
    state.settings.borrow_mut().add_recent(path);
    state.settings.borrow().save();
    crate::window::update_title(state);
    crate::window::refresh_sidebar(state);
}

/// File name without its extension (`.vspr`), for showing to the user.
pub fn display_name(path: &Path) -> String {
    path.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".into())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};
    use vesper_compose::penevent::PenEvent;
    use vesper_compose::penpath::Element;
    use vesper_engine::Engine;

    /// Draw a stroke, save the note to `.vspr` bytes, load them into a new
    /// engine: the stroke must still be there.
    #[test]
    fn save_and_load_keeps_strokes() {
        let mut engine = Engine::default();
        let start = Instant::now();
        for i in 0..20 {
            let element = Element::new(na::vector![10.0 + i as f64 * 5.0, 50.0], 0.5);
            let event = PenEvent::Down {
                element,
                modifier_keys: Default::default(),
            };
            let _ = engine.handle_pen_event(event, None, start + Duration::from_millis(i * 10));
        }
        let up = PenEvent::Up {
            element: Element::new(na::vector![110.0, 50.0], 0.5),
            modifier_keys: Default::default(),
        };
        let _ = engine.handle_pen_event(up, None, start + Duration::from_millis(300));
        let strokes_before = engine.take_snapshot().stroke_components.len();
        assert_eq!(strokes_before, 1, "drawing should create one stroke");

        let ctx = gtk4::glib::MainContext::new();
        let bytes = ctx
            .block_on(crate::notefile::encode(engine.take_snapshot()))
            .unwrap();
        let snapshot = ctx.block_on(crate::notefile::decode(bytes)).unwrap();

        let mut loaded = Engine::default();
        let _ = loaded.load_snapshot(snapshot);
        assert_eq!(
            loaded.take_snapshot().stroke_components.len(),
            strokes_before
        );
    }
}

/// The note protection, end to end: a real window, real files, a "sync"
/// that replaces the note while it is open, and the Restore button.
#[cfg(test)]
mod protection_tests {
    use crate::canvas::InkCanvas;
    use crate::testutil::{draw_stroke, note_bytes, rnote_bytes, run_until};
    use crate::versions;
    use adw::prelude::*;
    use std::path::{Path, PathBuf};

    struct Open {
        window: adw::ApplicationWindow,
        canvas: InkCanvas,
        _app: adw::Application,
    }

    impl Open {
        fn strokes(&self) -> usize {
            self.canvas
                .engine_ref()
                .extract_document_content()
                .strokes
                .len()
        }

        /// Write on the note, like with the pen.
        fn write(&self) {
            draw_stroke(
                &mut self.canvas.engine_mut(),
                &[(150.0, 600.0), (350.0, 620.0)],
            );
            self.canvas.set_modified(true);
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            self.window.destroy();
        }
    }

    /// A note with `strokes` strokes in a fresh folder, opened in a window.
    fn open_note(strokes: usize) -> (tempfile::TempDir, PathBuf, Open) {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("Tutorial.vspr");
        std::fs::write(&note, note_bytes(strokes)).unwrap();
        let open = open_window(&note);
        assert!(run_until(
            || open.canvas.file().as_deref() == Some(note.as_path())
        ));
        assert_eq!(open.strokes(), strokes);
        (dir, note, open)
    }

    /// A window that was started with `file` (like `vesper file`).
    fn open_window(file: &Path) -> Open {
        let _ = adw::init();
        let app = adw::Application::builder()
            .application_id(format!("io.github.yuhari278.Vesper.Test{}", next_id()))
            .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(gtk4::gio::Cancellable::NONE).unwrap();
        let window = crate::window::build(&app, Some(file.to_path_buf()));
        let canvas = find::<InkCanvas>(window.upcast_ref()).unwrap();
        Open {
            window,
            canvas,
            _app: app,
        }
    }

    /// Another computer's version arrives (like Syncthing: new file, then
    /// renamed over the old one).
    fn sync_replaces(note: &Path, strokes: usize) -> Vec<u8> {
        let bytes = note_bytes(strokes);
        let tmp = note.with_extension("syncthing.tmp");
        std::fs::write(&tmp, &bytes).unwrap();
        std::fs::rename(&tmp, note).unwrap();
        bytes
    }

    /// Every test app needs its own name on the session bus.
    fn next_id() -> usize {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    fn find<T: IsA<gtk4::Widget>>(widget: &gtk4::Widget) -> Option<T> {
        if let Some(found) = widget.downcast_ref::<T>() {
            return Some(found.clone());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            if let Some(found) = find::<T>(&c) {
                return Some(found);
            }
            child = c.next_sibling();
        }
        None
    }

    fn find_button(widget: &gtk4::Widget, label: &str) -> Option<gtk4::Button> {
        if let Some(button) = widget.downcast_ref::<gtk4::Button>()
            && button.label().as_deref() == Some(label)
        {
            return Some(button.clone());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            if let Some(found) = find_button(&c, label) {
                return Some(found);
            }
            child = c.next_sibling();
        }
        None
    }

    #[test]
    fn an_unchanged_note_is_reloaded_when_another_computer_changes_it() {
        gtk4::test_synced(|| {
            let (_dir, note, open) = open_note(1);
            sync_replaces(&note, 3);
            assert!(run_until(|| open.strokes() == 3), "not reloaded");
            assert!(!open.canvas.is_modified());
            // What was on screen before is kept as an earlier version.
            let kept = versions::list(&versions::root(), &note);
            assert_eq!(kept.len(), 1);
        });
    }

    #[test]
    fn your_writing_never_overwrites_another_computers_version() {
        gtk4::test_synced(|| {
            let (dir, note, open) = open_note(1);
            open.write();
            let theirs = sync_replaces(&note, 3);
            // Give the file watcher time to look (it must not reload).
            run_until(|| open.strokes() == 3);
            assert_eq!(open.strokes(), 2, "your writing must not be replaced");

            let _ = WidgetExt::activate_action(&open.window, "win.save", None);
            assert!(run_until(
                || open.canvas.file().as_deref() != Some(note.as_path())
            ));
            // Their version is untouched; yours is a copy next to it.
            assert_eq!(std::fs::read(&note).unwrap(), theirs);
            let copy = open.canvas.file().unwrap();
            assert_eq!(copy.parent(), Some(dir.path()));
            assert!(
                copy.to_string_lossy().contains("Tutorial (my changes "),
                "{copy:?}"
            );
            assert!(!open.canvas.is_modified());
        });
    }

    #[test]
    fn saving_keeps_the_earlier_version_and_restore_brings_it_back() {
        gtk4::test_synced(|| {
            let (_dir, note, open) = open_note(1);
            open.write();
            let _ = WidgetExt::activate_action(&open.window, "win.save", None);
            assert!(run_until(|| !open.canvas.is_modified()));
            let kept = versions::list(&versions::root(), &note);
            assert_eq!(kept.len(), 1, "the 1-stroke version is kept");

            // Earlier Versions… → Restore.
            let _ = WidgetExt::activate_action(&open.window, "win.versions", None);
            let restore = find_button(open.window.upcast_ref(), "Restore").expect("dialog");
            restore.emit_clicked();
            assert!(run_until(
                || open.strokes() == 1 && !open.canvas.is_modified()
            ));
            assert_eq!(open.canvas.file().as_deref(), Some(note.as_path()));
            // The 2-stroke version it replaced is kept too.
            assert_eq!(versions::list(&versions::root(), &note).len(), 2);
        });
    }

    #[test]
    fn an_rnote_note_opens_as_a_new_unsaved_note() {
        gtk4::test_synced(|| {
            let dir = tempfile::tempdir().unwrap();
            let rnote = dir.path().join("Chem.rnote");
            let bytes = rnote_bytes(2);
            std::fs::write(&rnote, &bytes).unwrap();
            let open = open_window(&rnote);
            assert!(run_until(|| open.strokes() == 2), "not imported");
            // A new note: no file yet, unsaved, named after the Rnote note.
            assert_eq!(open.canvas.file(), None);
            assert!(open.canvas.is_modified());
            assert_eq!(open.window.title().as_deref(), Some("Chem – Vesper"));
            // The Rnote note itself is left as it was.
            assert_eq!(std::fs::read(&rnote).unwrap(), bytes);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        });
    }
}
