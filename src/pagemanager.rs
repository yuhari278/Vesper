//! "Edit Pages": the note's canvas is swapped for small pictures of its
//! pages, so you can move pages (drag them, or Move Earlier / Later), copy
//! and delete them, and insert blank pages, pages from a PDF, or a picture
//! as a page. What is written on a page moves with it.
//!
//! Every change goes straight into the note as one undo step (the engine's
//! `engine::pages`), so Ctrl+Z works here too. "Done" (or Escape) shows the
//! canvas again; double-clicking a page shows the canvas at that page.

use crate::canvas::InkCanvas;
use crate::document::toast;
use crate::imexport;
use crate::pdfpages;
use crate::tabs::NoteRef;
use crate::window::{AppState, State};
use adw::prelude::*;
use anyhow::Context;
use gtk4::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};
use vesper_engine::document::Layout;
use vesper_engine::engine::pages::{self as pdf, PageSource};
use vesper_engine::store::chrono_comp::StrokeLayer;

/// How wide a page's picture is (in screen pixels before HiDPI scaling).
const THUMB_WIDTH: f64 = 160.0;

pub struct PageManager {
    pub widget: gtk4::Box,
    flow: gtk4::FlowBox,
    scroller: gtk4::ScrolledWindow,
    canvas: InkCanvas,
    note: Weak<crate::tabs::Note>,
    state: Weak<AppState>,
    /// Buttons that need a selected page.
    need_selection: Vec<gtk4::Widget>,
    /// Pages to select after the next refresh (the ones just moved,
    /// copied or inserted).
    select_next: RefCell<Option<Vec<usize>>>,
    /// Counts refreshes, so pictures of an older one are not shown.
    generation: Cell<u64>,
}

/// Show `note`'s pages for editing. A note without pages (an infinite
/// canvas) can be switched to pages first.
pub fn open(state: &State, note: &NoteRef) {
    if note.pages.borrow().is_some() {
        return;
    }
    if !note.canvas.engine_ref().has_pages() {
        let t = adw::Toast::builder()
            .title("Infinite canvas notes have no pages to edit")
            .button_label("Switch to Pages")
            .build();
        let (weak_state, weak_note) = (Rc::downgrade(state), Rc::downgrade(note));
        t.connect_button_clicked(move |_| {
            if let (Some(state), Some(note)) = (weak_state.upgrade(), weak_note.upgrade()) {
                note.canvas.edit(|engine| {
                    let mut flags = engine.set_doc_layout(Layout::FixedSize);
                    flags.refresh_ui = true;
                    flags.store_modified = true;
                    flags
                });
                open(&state, &note);
            }
        });
        state.toasts.add_toast(t);
        return;
    }
    let manager = PageManager::new(state, note);
    note.stack.add_named(&manager.widget, Some("pages"));
    note.stack.set_visible_child(&manager.widget);
    let current = note.canvas.engine_ref().current_page();
    manager.select_next.replace(Some(vec![current]));
    manager.refresh();
    manager.flow.grab_focus();
    note.pages.replace(Some(manager));
}

/// Show the canvas again, at page `page` if given.
pub fn close(note: &NoteRef, page: Option<usize>) {
    let Some(manager) = note.pages.take() else {
        return;
    };
    note.stack.set_visible_child_name("canvas");
    note.stack.remove(&manager.widget);
    if let Some(page) = page {
        let canvas = &note.canvas;
        let engine = canvas.engine_ref();
        let zoom = engine.camera.total_zoom();
        let mut offset = engine.camera.offset();
        offset.y = engine.page_top(page).y * zoom;
        drop(engine);
        canvas.edit(|engine| engine.camera_set_offset_expand(offset));
    }
    note.canvas.grab_focus();
}

/// The note changed (e.g. undo): show its pages again.
pub fn note_changed(note: &NoteRef) {
    let manager = note.pages.borrow().clone();
    if let Some(manager) = manager {
        if manager.canvas.engine_ref().has_pages() {
            manager.refresh();
        } else {
            close(note, None);
        }
    }
}

impl PageManager {
    fn new(state: &State, note: &NoteRef) -> Rc<Self> {
        let flow = gtk4::FlowBox::builder()
            .selection_mode(gtk4::SelectionMode::Multiple)
            .activate_on_single_click(false)
            .homogeneous(true)
            .valign(gtk4::Align::Start)
            .column_spacing(12)
            .row_spacing(12)
            .margin_start(18)
            .margin_end(18)
            .margin_top(18)
            .margin_bottom(18)
            .max_children_per_line(30)
            .build();
        let scroller = gtk4::ScrolledWindow::builder()
            .child(&flow)
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .build();

        let done = gtk4::Button::builder()
            .label("Done")
            .css_classes(["suggested-action"])
            .tooltip_text("Back to writing (Escape)")
            .build();
        let hint = gtk4::Label::builder()
            .label("Drag pages to move them")
            .css_classes(["dim-label"])
            .hexpand(true)
            .build();
        let insert_menu = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let insert = gtk4::MenuButton::builder()
            .label("Insert")
            .tooltip_text("Insert after the selected page")
            .popover(&gtk4::Popover::builder().child(&insert_menu).build())
            .build();
        let copy = icon_button("edit-copy-symbolic", "Copy the selected pages");
        let earlier = icon_button("go-previous-symbolic", "Move earlier");
        let later = icon_button("go-next-symbolic", "Move later");
        let delete = icon_button("user-trash-symbolic", "Delete the selected pages (Delete)");

        let bar = gtk4::Box::builder()
            .spacing(6)
            .margin_start(6)
            .margin_end(6)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        bar.append(&done);
        bar.append(&hint);
        for w in [
            insert.upcast_ref::<gtk4::Widget>(),
            copy.upcast_ref(),
            earlier.upcast_ref(),
            later.upcast_ref(),
            delete.upcast_ref(),
        ] {
            bar.append(w);
        }
        let widget = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        widget.append(&bar);
        widget.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        widget.append(&scroller);

        let this = Rc::new(Self {
            widget,
            flow,
            scroller,
            canvas: note.canvas.clone(),
            note: Rc::downgrade(note),
            state: Rc::downgrade(state),
            need_selection: vec![
                copy.clone().upcast(),
                earlier.clone().upcast(),
                later.clone().upcast(),
                delete.clone().upcast(),
            ],
            select_next: RefCell::new(None),
            generation: Cell::new(0),
        });

        let weak = Rc::downgrade(&this);
        let on = move |f: fn(&Rc<PageManager>)| {
            let weak = weak.clone();
            move |_: &gtk4::Button| {
                if let Some(this) = weak.upgrade() {
                    f(&this)
                }
            }
        };
        done.connect_clicked(on(|this| this.done(None)));
        copy.connect_clicked(on(|this| this.copy_selected()));
        earlier.connect_clicked(on(|this| this.move_selected(-1)));
        later.connect_clicked(on(|this| this.move_selected(1)));
        delete.connect_clicked(on(|this| this.delete_selected()));
        for (label, f) in [
            (
                "Blank Page",
                (|this: &Rc<PageManager>| this.insert_blank()) as fn(&Rc<PageManager>),
            ),
            ("Pages from PDF…", |this| this.insert_from_file(true)),
            ("Picture as a Page…", |this| this.insert_from_file(false)),
        ] {
            let item = gtk4::Button::builder()
                .label(label)
                .css_classes(["flat"])
                .build();
            item.child()
                .and_downcast::<gtk4::Label>()
                .inspect(|l| l.set_xalign(0.0));
            let popover = insert.popover();
            let weak = Rc::downgrade(&this);
            item.connect_clicked(move |_| {
                if let Some(p) = &popover {
                    p.popdown();
                }
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            });
            insert_menu.append(&item);
        }

        let weak = Rc::downgrade(&this);
        this.flow.connect_selected_children_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.update_buttons();
            }
        });
        // Double-click (or Enter): back to writing, at that page.
        let weak = Rc::downgrade(&this);
        this.flow.connect_child_activated(move |_, child| {
            if let Some(this) = weak.upgrade() {
                this.done(Some(child.index() as usize));
            }
        });
        let keys = gtk4::EventControllerKey::new();
        let weak = Rc::downgrade(&this);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::Delete | gdk::Key::KP_Delete => this.delete_selected(),
                gdk::Key::Escape => this.done(None),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        this.widget.add_controller(keys);
        this
    }

    fn done(&self, page: Option<usize>) {
        if let Some(note) = self.note.upgrade() {
            close(&note, page);
        }
    }

    /// The selected pages, in order.
    fn selected(&self) -> Vec<usize> {
        let mut pages = self
            .flow
            .selected_children()
            .iter()
            .map(|c| c.index() as usize)
            .collect::<Vec<_>>();
        pages.sort_unstable();
        pages
    }

    fn update_buttons(&self) {
        let any = !self.flow.selected_children().is_empty();
        for w in &self.need_selection {
            w.set_sensitive(any);
        }
    }

    /// Draw the pages again (in the background) and show them.
    fn refresh(self: &Rc<Self>) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let select = self.select_next.take().unwrap_or_else(|| self.selected());
        let scale = self.widget.scale_factor().max(1) as f64;
        let receiver = self
            .canvas
            .engine_ref()
            .page_thumbnails(THUMB_WIDTH * scale);
        let format = self.canvas.engine_ref().document.config.format;
        let thumb_height = THUMB_WIDTH * format.height() / format.width();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let Ok(images) = receiver.await else {
                return;
            };
            let Some(this) = weak.upgrade() else {
                return;
            };
            if this.generation.get() != generation {
                return; // a newer refresh is on its way
            }
            let scroll = this.scroller.vadjustment().value();
            while let Some(child) = this.flow.first_child() {
                this.flow.remove(&child);
            }
            for (i, image) in images.into_iter().enumerate() {
                let texture = image.and_then(|image| image.to_memtexture().ok());
                let tile = this.tile(i, texture.as_ref(), thumb_height);
                this.flow.append(&tile);
                if select.contains(&i)
                    && let Some(child) = this.flow.child_at_index(i as i32)
                {
                    this.flow.select_child(&child);
                }
            }
            this.update_buttons();
            // Keep the scroll position (the new tiles are only laid out later).
            let adjustment = this.scroller.vadjustment();
            glib::idle_add_local_once(move || adjustment.set_value(scroll));
        });
    }

    /// The picture and number of page `i`, which you can drag onto another
    /// page to move it (and the other selected pages) there.
    fn tile(
        self: &Rc<Self>,
        i: usize,
        texture: Option<&gdk::MemoryTexture>,
        height: f64,
    ) -> gtk4::Widget {
        let picture = gtk4::Picture::builder()
            .content_fit(gtk4::ContentFit::Contain)
            .width_request(THUMB_WIDTH as i32)
            .height_request(height.round() as i32)
            .build();
        if let Some(texture) = texture {
            picture.set_paintable(Some(texture));
        }
        let frame = gtk4::Frame::builder().child(&picture).build();
        let label = gtk4::Label::new(Some(&(i + 1).to_string()));
        let tile = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(4)
            .margin_start(4)
            .margin_end(4)
            .margin_top(4)
            .margin_bottom(4)
            .build();
        tile.append(&frame);
        tile.append(&label);

        let drag = gtk4::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        drag.connect_prepare(move |_, _, _| {
            Some(gdk::ContentProvider::for_value(&(i as u32).to_value()))
        });
        let icon = picture.clone();
        drag.connect_drag_begin(move |source, _| {
            source.set_icon(Some(&gtk4::WidgetPaintable::new(Some(&icon))), 0, 0);
        });
        tile.add_controller(drag);

        let drop = gtk4::DropTarget::new(u32::static_type(), gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        let target = tile.clone();
        drop.connect_drop(move |_, value, x, _| {
            let (Some(this), Ok(dragged)) = (weak.upgrade(), value.get::<u32>()) else {
                return false;
            };
            // Onto the left half: before this page; right half: after it.
            let before = if x < target.width() as f64 / 2.0 {
                i
            } else {
                i + 1
            };
            let selected = this.selected();
            let moving = if selected.contains(&(dragged as usize)) {
                selected
            } else {
                vec![dragged as usize]
            };
            this.apply(order::moved(this.page_count(), &moving, before));
            true
        });
        tile.add_controller(drop);
        tile.upcast()
    }

    fn page_count(&self) -> usize {
        self.canvas.engine_ref().page_count()
    }

    /// Put the pages in `order` and select `select` (new page numbers).
    fn apply(&self, (order, select): (Vec<PageSource>, Vec<usize>)) {
        self.select_next.replace(Some(select));
        self.canvas.edit(|engine| engine.rearrange_pages(&order));
    }

    fn move_selected(&self, by: isize) {
        let selected = self.selected();
        let (Some(&first), Some(&last)) = (selected.first(), selected.last()) else {
            return;
        };
        let n = self.page_count();
        let before = if by < 0 {
            if first == 0 {
                return;
            }
            first - 1
        } else {
            if last + 1 >= n {
                return;
            }
            last + 2
        };
        self.apply(order::moved(n, &selected, before));
    }

    fn copy_selected(&self) {
        let selected = self.selected();
        if !selected.is_empty() {
            self.apply(order::copied(self.page_count(), &selected));
        }
    }

    fn delete_selected(&self) {
        let selected = self.selected();
        if !selected.is_empty() {
            self.apply(order::without(self.page_count(), &selected));
        }
    }

    /// Where inserted pages go: after the last selected page, or at the end.
    fn insert_at(&self) -> usize {
        match self.selected().last() {
            Some(&last) => last + 1,
            None => self.page_count(),
        }
    }

    fn insert_blank(&self) {
        let at = self.insert_at();
        self.select_next.replace(Some(vec![at]));
        self.canvas
            .edit(|engine| engine.insert_pages(at, 1, Vec::new()));
    }

    /// Pick a PDF (`pdf`) or picture and insert it.
    fn insert_from_file(self: &Rc<Self>, pdf: bool) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let this = self.clone();
        crate::document::spawn(&state, async move |state| {
            let path = if pdf {
                imexport::pick_file(&state, "Insert Pages from PDF", "PDFs", &["pdf"]).await
            } else {
                imexport::pick_file(
                    &state,
                    "Insert Picture as a Page",
                    "Pictures",
                    &imexport::PICTURE_EXTENSIONS,
                )
                .await
            };
            let Some(path) = path else {
                return;
            };
            let at = this.insert_at();
            let result = if pdf {
                this.insert_pdf(&state, &path, at).await
            } else {
                this.insert_picture(&path, at).await
            };
            if let Err(e) = result {
                tracing::warn!("inserting {} failed: {e:#}", path.display());
                toast(
                    &state,
                    &format!("Could not insert “{}”: {e}", imexport::file_name(&path)),
                );
            }
        });
    }

    async fn insert_pdf(&self, state: &State, path: &Path, at: usize) -> anyhow::Result<()> {
        let bytes = read(path).await?;
        let info =
            pdf::pdf_info(&bytes, None).context("the PDF is damaged or password-protected")?;
        let Some(choice) = pdfpages::ask(state, &imexport::file_name(path), info.pages, None).await
        else {
            return Ok(());
        };
        let at = at.min(self.page_count());
        let top = self.canvas.engine_ref().page_top(at);
        let pos = pdfpages::fit_to_pages(&self.canvas, &info, top);
        let receiver = self.canvas.engine_ref().generate_pdf_pages_from_bytes(
            bytes,
            pos,
            Some(choice.pages),
            None,
        );
        let pages = receiver
            .await?
            .context("the PDF is damaged or password-protected")?;
        let count = pages.len();
        self.select_next.replace(Some((at..at + count).collect()));
        self.canvas
            .edit(|engine| engine.insert_pages(at, count, pages));
        Ok(())
    }

    async fn insert_picture(&self, path: &Path, at: usize) -> anyhow::Result<()> {
        let bytes = read(path).await?;
        let at = at.min(self.page_count());
        let receiver = self.canvas.engine_ref().generate_picture_page(bytes, at);
        let stroke = receiver.await?.context("the picture is damaged")?;
        self.select_next.replace(Some(vec![at]));
        self.canvas
            .edit(|engine| engine.insert_pages(at, 1, vec![(stroke, Some(StrokeLayer::Document))]));
        Ok(())
    }
}

async fn read(path: &Path) -> anyhow::Result<Vec<u8>> {
    let (bytes, _) = gio::File::for_path(path).load_contents_future().await?;
    Ok(bytes.to_vec())
}

fn icon_button(icon: &str, tip: &str) -> gtk4::Button {
    gtk4::Button::builder()
        .icon_name(icon)
        .tooltip_text(tip)
        .sensitive(false)
        .build()
}

/// New page orders for the page manager's buttons: each returns the order
/// and the new numbers of the pages it moved, copied or kept selected.
mod order {
    use super::PageSource::{self, Blank, Page};

    /// Move `moving` (in order) to just before page `before` (`n` = after
    /// the last page).
    pub fn moved(n: usize, moving: &[usize], before: usize) -> (Vec<PageSource>, Vec<usize>) {
        let rest = (0..n).filter(|p| !moving.contains(p)).collect::<Vec<_>>();
        let at = rest.iter().filter(|&&p| p < before).count();
        let order = rest[..at]
            .iter()
            .chain(moving)
            .chain(&rest[at..])
            .map(|&p| Page(p))
            .collect();
        (order, (at..at + moving.len()).collect())
    }

    /// Copies of `copying` right after the last of them.
    pub fn copied(n: usize, copying: &[usize]) -> (Vec<PageSource>, Vec<usize>) {
        let last = copying
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .min(n.saturating_sub(1));
        let order = (0..=last)
            .chain(copying.iter().copied())
            .chain(last + 1..n)
            .map(Page)
            .collect();
        (order, (last + 1..last + 1 + copying.len()).collect())
    }

    /// Without `removing`; one blank page if that would leave none. The
    /// page after the removed ones is selected.
    pub fn without(n: usize, removing: &[usize]) -> (Vec<PageSource>, Vec<usize>) {
        let order = (0..n)
            .filter(|p| !removing.contains(p))
            .map(Page)
            .collect::<Vec<_>>();
        if order.is_empty() {
            return (vec![Blank], vec![0]);
        }
        let first = removing
            .iter()
            .copied()
            .min()
            .unwrap_or(0)
            .min(order.len() - 1);
        (order, vec![first])
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn pages(order: Vec<PageSource>) -> Vec<usize> {
            order
                .into_iter()
                .map(|p| match p {
                    Page(p) => p,
                    Blank => 99,
                })
                .collect()
        }

        #[test]
        fn moving_pages() {
            // page 3 to the front
            let (order, sel) = moved(5, &[3], 0);
            assert_eq!((pages(order), sel), (vec![3, 0, 1, 2, 4], vec![0]));
            // pages 0 and 1 after page 3
            let (order, sel) = moved(5, &[0, 1], 4);
            assert_eq!((pages(order), sel), (vec![2, 3, 0, 1, 4], vec![2, 3]));
            // to the end
            let (order, sel) = moved(3, &[0], 3);
            assert_eq!((pages(order), sel), (vec![1, 2, 0], vec![2]));
            // onto itself: nothing changes
            let (order, _) = moved(3, &[1], 1);
            assert_eq!(pages(order), vec![0, 1, 2]);
        }

        #[test]
        fn copying_pages() {
            let (order, sel) = copied(4, &[1, 2]);
            assert_eq!((pages(order), sel), (vec![0, 1, 2, 1, 2, 3], vec![3, 4]));
        }

        #[test]
        fn deleting_pages() {
            let (order, sel) = without(4, &[1, 2]);
            assert_eq!((pages(order), sel), (vec![0, 3], vec![1]));
            let (order, sel) = without(2, &[1]);
            assert_eq!((pages(order), sel), (vec![0], vec![0]));
            let (order, _) = without(2, &[0, 1]);
            assert_eq!(pages(order), vec![99]);
        }
    }
}

/// The page manager in a real window: a 3-page PDF note, move, delete,
/// undo, Done, and "Add Page After This One".
#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::testutil::{block_on, discard_window, draw_stroke, run_until, test_app, tiny_pdf};

    /// How many pages the grid shows.
    fn tiles(manager: &PageManager) -> usize {
        let mut n = 0;
        while manager.flow.child_at_index(n).is_some() {
            n += 1;
        }
        n as usize
    }

    /// The page the stroke written on the PDF is on.
    fn ink_page(note: &NoteRef) -> usize {
        let engine = note.canvas.engine_ref();
        let content = engine.extract_document_content();
        let height = engine.document.config.format.height();
        let ink = content
            .strokes
            .iter()
            .find(|s| matches!(***s, vesper_engine::strokes::Stroke::BrushStroke(_)))
            .expect("the ink stroke");
        let b = vesper_compose::shapes::Shapeable::bounds(&**ink);
        ((b.mins[1] + b.maxs[1]) * 0.5 / height) as usize
    }

    #[test]
    fn edit_pages_in_a_window() {
        gtk4::test_synced(|| {
            let mut settings = crate::settings::Settings::load();
            settings.open_tabs.clear();
            settings.recent_files.clear();
            settings.save();
            let app = test_app();
            let (window, state) = crate::window::build_with_state(&app, vec![]);
            assert!(run_until(|| state.tabs_restored.get()));
            let note = state.note();

            // A 3-page PDF, like "Import PDF" into an empty note, and some
            // writing on its first page.
            {
                let config = note.canvas.engine_config();
                let mut config = config.write();
                config.import_prefs.pdf_import_prefs.adjust_document = true;
                config.import_prefs.pdf_import_prefs.page_width_perc = 100.0;
            }
            let receiver = note.canvas.engine_ref().generate_pdf_pages_from_bytes(
                tiny_pdf(3),
                na::vector![0.0, 0.0],
                None,
                None,
            );
            let pages = block_on(receiver).unwrap().unwrap();
            note.canvas
                .edit(|engine| engine.import_generated_content(pages, true));
            draw_stroke(
                &mut note.canvas.engine_mut(),
                &[(100.0, 100.0), (300.0, 120.0)],
            );
            assert_eq!(note.canvas.engine_ref().page_count(), 3);
            assert_eq!(ink_page(&note), 0);

            let _ = WidgetExt::activate_action(&window, "win.edit-pages", None);
            let manager = note.pages.borrow().clone().expect("page manager shown");
            assert_eq!(note.stack.visible_child_name().as_deref(), Some("pages"));
            assert!(run_until(|| tiles(&manager) == 3));
            // The page in view (the first) starts selected.
            assert_eq!(manager.selected(), vec![0]);

            // Move it later: the writing goes with it.
            manager.move_selected(1);
            assert!(run_until(|| manager.selected() == vec![1]));
            assert_eq!(ink_page(&note), 1);

            // Delete it, then undo.
            manager.delete_selected();
            assert!(run_until(|| tiles(&manager) == 2));
            assert_eq!(note.canvas.engine_ref().page_count(), 2);
            let _ = WidgetExt::activate_action(&window, "win.undo", None);
            assert!(run_until(|| tiles(&manager) == 3));
            assert_eq!(ink_page(&note), 1);

            // Done: back to the canvas.
            manager.done(None);
            assert!(note.pages.borrow().is_none());
            assert_eq!(note.stack.visible_child_name().as_deref(), Some("canvas"));

            // "Add Page After This One": the view shows the first page.
            let _ = WidgetExt::activate_action(&window, "win.add-page", None);
            assert_eq!(note.canvas.engine_ref().page_count(), 4);
            assert_eq!(
                ink_page(&note),
                2,
                "the new page went before the written one"
            );

            discard_window(&window, &state);
        });
    }
}
