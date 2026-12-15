//! The sidebar: recently used notes and the notes in your notes folder.
//! Click a note to open it.

use crate::settings::Settings;
use adw::prelude::*;
use gtk4::{gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub struct Sidebar {
    pub widget: adw::ToolbarView,
    pub choose_folder: gtk4::Button,
    recent: NoteList,
    folder: NoteList,
    folder_title: gtk4::Label,
    /// Watches the notes folder so the list updates when files change.
    /// Must be kept alive, otherwise watching stops.
    monitor: RefCell<Option<gio::FileMonitor>>,
}

/// A list of notes and the file behind each row.
struct NoteList {
    list: gtk4::ListBox,
    paths: Rc<RefCell<Vec<PathBuf>>>,
}

impl NoteList {
    fn new() -> Self {
        let list = gtk4::ListBox::builder()
            .css_classes(["navigation-sidebar"])
            .selection_mode(gtk4::SelectionMode::None)
            .build();
        Self {
            list,
            paths: Rc::default(),
        }
    }

    fn set(
        &self,
        paths: Vec<PathBuf>,
        current: Option<&Path>,
        show_folder: bool,
        empty_text: &str,
    ) {
        self.list.remove_all();
        for path in &paths {
            let row = adw::ActionRow::builder()
                .title(crate::document::display_name(path))
                .use_markup(false) // file names may contain "&" or "<"
                .activatable(true)
                .build();
            let mut subtitle = Vec::new();
            if show_folder && let Some(folder) = path.parent().and_then(Path::file_name) {
                subtitle.push(folder.to_string_lossy().into_owned());
            }
            if crate::notefile::is_rnote(path) {
                subtitle.push("Rnote note: opens as a copy".into());
            }
            if !subtitle.is_empty() {
                row.set_subtitle(&subtitle.join(" · "));
            }
            if current == Some(path.as_path()) {
                row.add_suffix(&gtk4::Image::from_icon_name("document-edit-symbolic"));
            }
            self.list.append(&row);
        }
        if paths.is_empty() {
            let label = gtk4::Label::builder()
                .label(empty_text)
                .wrap(true)
                .css_classes(["dim-label"])
                .margin_top(6)
                .margin_bottom(6)
                .build();
            let row = gtk4::ListBoxRow::builder()
                .child(&label)
                .activatable(false)
                .build();
            self.list.append(&row);
        }
        *self.paths.borrow_mut() = paths;
    }

    fn connect_open(&self, on_open: Rc<dyn Fn(PathBuf)>) {
        let paths = self.paths.clone();
        self.list.connect_row_activated(move |_, row| {
            let path = paths.borrow().get(row.index() as usize).cloned();
            if let Some(path) = path {
                on_open(path);
            }
        });
    }
}

impl Sidebar {
    pub fn new() -> Self {
        let recent = NoteList::new();
        let folder = NoteList::new();
        let folder_title = section_title("Notes Folder");

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        content.append(&section_title("Recent"));
        content.append(&recent.list);
        content.append(&folder_title);
        content.append(&folder.list);

        let choose_folder = gtk4::Button::builder()
            .icon_name("folder-open-symbolic")
            .tooltip_text("Choose notes folder")
            .build();
        let header = adw::HeaderBar::builder()
            .show_end_title_buttons(false)
            .title_widget(&adw::WindowTitle::new("Notes", ""))
            .build();
        header.pack_end(&choose_folder);

        let widget = adw::ToolbarView::new();
        widget.add_top_bar(&header);
        widget.set_content(Some(
            &gtk4::ScrolledWindow::builder()
                .hscrollbar_policy(gtk4::PolicyType::Never)
                .child(&content)
                .build(),
        ));

        Self {
            widget,
            choose_folder,
            recent,
            folder,
            folder_title,
            monitor: RefCell::default(),
        }
    }

    /// Call `on_open(path)` when a note is clicked.
    pub fn connect_open(&self, on_open: impl Fn(PathBuf) + 'static) {
        let on_open: Rc<dyn Fn(PathBuf)> = Rc::new(on_open);
        self.recent.connect_open(on_open.clone());
        self.folder.connect_open(on_open);
    }

    /// Rebuild both lists from the settings and the notes folder.
    pub fn refresh(&self, settings: &Settings, current: Option<&Path>) {
        let recent: Vec<PathBuf> = settings
            .recent_files
            .iter()
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        self.recent.set(recent, current, true, "No recent notes");

        match &settings.notes_folder {
            Some(dir) => {
                let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
                self.folder_title
                    .set_label(name.as_deref().unwrap_or("Notes Folder"));
                self.folder
                    .set(notes_in(dir), current, false, "No notes here yet");
            }
            None => {
                self.folder_title.set_label("Notes Folder");
                self.folder.set(
                    Vec::new(),
                    current,
                    false,
                    "Choose a folder with the folder button above",
                );
            }
        }
    }

    /// Watch `dir` and call `on_change` when files in it change.
    pub fn watch(&self, dir: &Path, on_change: impl Fn() + 'static) {
        let monitor = gio::File::for_path(dir)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
        match monitor {
            Ok(monitor) => {
                // One save causes several events (temporary file created,
                // renamed, ...). Wait until they settle, then update once.
                let on_change = Rc::new(on_change);
                let pending = Rc::new(Cell::new(false));
                monitor.connect_changed(move |_, _, _, _| {
                    if pending.replace(true) {
                        return;
                    }
                    let (on_change, pending) = (on_change.clone(), pending.clone());
                    glib::timeout_add_local_once(Duration::from_millis(300), move || {
                        pending.set(false);
                        on_change();
                    });
                });
                self.monitor.replace(Some(monitor));
            }
            Err(e) => tracing::warn!("cannot watch notes folder: {e}"),
        }
    }
}

fn section_title(text: &str) -> gtk4::Label {
    gtk4::Label::builder()
        .label(text)
        .xalign(0.0)
        .css_classes(["heading"])
        .margin_start(12)
        .margin_top(12)
        .margin_bottom(4)
        .build()
}

/// The notes directly inside `dir`, sorted by name: Vesper notes, and
/// Rnote notes (to import) unless there is a Vesper note of the same name.
fn notes_in(dir: &Path) -> Vec<PathBuf> {
    let is_vspr = |p: &Path| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(crate::notefile::EXTENSION))
    };
    let files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.is_file())
        .collect();
    let mut notes: Vec<PathBuf> = files
        .iter()
        .filter(|p| {
            is_vspr(p)
                || (crate::notefile::is_rnote(p)
                    && !files.contains(&p.with_extension(crate::notefile::EXTENSION)))
        })
        .cloned()
        .collect();
    notes.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_notes_sorted() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            "b.vspr",
            "A.vspr",
            "c.txt",
            ".goutputstream-X",
            "Old.rnote",
            // Imported already: only the Vesper note is shown.
            "b.rnote",
        ];
        for name in files {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        std::fs::create_dir(dir.path().join("folder.vspr")).unwrap();
        let names: Vec<_> = notes_in(dir.path())
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["A.vspr", "b.vspr", "Old.rnote"]);
    }
}
