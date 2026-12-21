//! The drawing canvas: a custom GTK widget that owns Rnote's `Engine`.
//!
//! The engine does the hard work (strokes, pressure smoothing, rendering,
//! undo history). This widget only:
//!   1. passes pen/mouse/keyboard input to the engine (see `input.rs`),
//!   2. tells the engine how big the visible area is (`size_allocate`),
//!   3. asks the engine to draw itself (`snapshot`),
//!   4. reacts to the `WidgetFlags` the engine returns after each change.
//!
//! GTK widgets in Rust come in two halves: the private `imp` module holds the
//! data and overrides GTK methods, and the public `InkCanvas` type is the
//! handle you pass around.

mod input;
mod pointer;
mod scrolling;

pub use scrolling::{CSS as SCROLL_BARS_CSS, with_scroll_bars};

use gtk4::{glib, graphene, prelude::*, subclass::prelude::*};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::path::{Path, PathBuf};
use std::time::Instant;
use vesper_compose::ext::AabbExt;
use vesper_engine::document::DocumentConfig;
use vesper_engine::engine::{EngineConfigShared, EngineSnapshot};
use vesper_engine::ext::GrapheneRectExt;
use vesper_engine::{Camera, Engine, WidgetFlags, image};

/// Whether the strokes must be rendered for `view`: it is not inside the
/// view they were last rendered for (`rendered`), give or take a margin.
pub(crate) fn view_needs_render(rendered: Option<Aabb>, view: Aabb) -> bool {
    rendered.is_none_or(|rendered| {
        !rendered
            .extend_by(rendered.extents() * image::VIEWPORT_EXTENTS_MARGIN_FACTOR * 0.8)
            .contains(&view)
    })
}

/// Callback the window registers to refresh its buttons after engine changes.
type UiUpdateFn = Box<dyn Fn(&InkCanvas, &WidgetFlags)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct InkCanvas {
        pub(super) engine: RefCell<Engine>,
        /// Shared pen settings (style, colors, widths). The engine reads it
        /// live, and our toolbar writes to it.
        pub(super) config: RefCell<EngineConfigShared>,
        pub(super) ui_update: RefCell<Vec<UiUpdateFn>>,
        /// Last pointer position over the canvas (used as the zoom center).
        pub(super) pointer_pos: Cell<Option<na::Vector2<f64>>>,
        /// We center the document once, on the first layout.
        pub(super) initialized: Cell<bool>,
        /// True while a frame callback for an engine animation is running.
        pub(super) animating: Cell<bool>,
        /// The `.vspr` file this note is saved in (None = not saved yet).
        pub(super) file: RefCell<Option<PathBuf>>,
        /// Unsaved changes since the last save/open.
        pub(super) modified: Cell<bool>,
        pub(super) task_handler: RefCell<Option<glib::JoinHandle<()>>>,
        /// A finger on the touch screen draws (else it scrolls).
        pub(super) touch_draws: Cell<bool>,
        /// Ink replay is showing (`replay.rs`): the pen and keyboard do
        /// nothing to the note; scrolling and zooming still work.
        pub(super) replaying: Cell<bool>,
        /// Show the note with dark pages (`theme::dark_pages_filter`).
        pub(super) dark_pages: Cell<bool>,
        /// The pointer shown now (made again only when it changes).
        pub(super) pointer_look: RefCell<Option<pointer::Look>>,
        /// What the pen shows over the page (Preferences).
        pub(super) pen_pointer: Cell<crate::settings::PenPointer>,
        /// Keyboard input, and the input method used while typing in a text
        /// box (accents, compose key, other scripts). Set up in `input.rs`.
        pub(super) keys: RefCell<Option<(gtk4::EventControllerKey, gtk4::IMMulticontext)>>,
        /// The scroll bars over the canvas (see `scrolling.rs`).
        pub(super) scroll_bars: RefCell<Option<std::rc::Rc<scrolling::ScrollBars>>>,
        /// A glide after a flick: its speed now, and whether it runs.
        pub(super) glide_velocity: Cell<na::Vector2<f64>>,
        pub(super) gliding: Cell<bool>,
        /// Wheel and touchpad scrolling, times normal (Preferences).
        pub(super) scroll_speed: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for InkCanvas {
        const NAME: &'static str = "InkCanvas";
        type Type = super::InkCanvas;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for InkCanvas {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            obj.set_hexpand(true);
            obj.set_vexpand(true);
            obj.set_focusable(true); // needed to receive key presses
            obj.set_overflow(gtk4::Overflow::Hidden);
            self.scroll_speed.set(1.0);

            // Give the engine its settings.
            let flags = self
                .engine
                .borrow_mut()
                .install_config(&self.config.borrow());
            obj.handle_widget_flags(flags);

            input::setup_controllers(&obj);
            obj.setup_engine_tasks();

            // Re-render sharply when the window moves to a HiDPI screen.
            obj.connect_scale_factor_notify(|canvas| {
                let scale = canvas.scale_factor() as f64;
                canvas.edit(|engine| engine.set_scale_factor(scale));
            });
        }

        fn dispose(&self) {
            if let Some(handle) = self.task_handler.take() {
                handle.abort();
            }
        }
    }

    impl WidgetImpl for InkCanvas {
        /// Called by GTK whenever the canvas gets a (new) size.
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            let obj = self.obj();

            if !self.initialized.get() {
                self.initialized.set(true);
                let scale = obj.scale_factor() as f64;
                let _ = obj.engine_mut().set_scale_factor(scale);
                // Show the top of the first page, horizontally centered.
                let _ = obj.engine_mut().return_to_origin(Some(width as f64));
            }

            // Tell the camera the visible size, and re-clamp its position.
            let mut engine = obj.engine_mut();
            let offset = engine.camera.offset();
            let _ = engine.camera_set_size(na::vector![width as f64, height as f64]);
            let _ = engine.camera_set_offset(offset);
            let new_viewport = engine.camera.viewport();
            let _ = engine.update_background_rendering_current_viewport();

            // Re-render strokes only when the view moved outside the area
            // last rendered (plus a margin). Same idea as Rnote, but the
            // engine remembers that area: it also renders by itself (undo,
            // edits), and a view remembered here missed those, leaving
            // strokes undrawn or out of date when scrolled into view.
            if view_needs_render(engine.content_rendered_viewport(), new_viewport) {
                let _ = engine.update_content_rendering_current_viewport();
            }
            drop(engine);
            obj.sync_scroll_bars();
            obj.queue_draw();
        }

        /// Called by GTK to draw the canvas.
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let started = Instant::now();
            let obj = self.obj();
            let bounds = Aabb::new_positive(
                na::point![0.0, 0.0],
                na::point![obj.width() as f64, obj.height() as f64],
            );
            snapshot.push_clip(&graphene::Rect::from_p2d_aabb(bounds));
            let dark = self.dark_pages.get();
            if dark {
                let (matrix, offset) = crate::theme::dark_pages_filter();
                snapshot.push_color_matrix(&matrix, &offset);
            }
            if let Err(e) = self.engine.borrow().draw_to_gtk_snapshot(snapshot, bounds) {
                tracing::error!("drawing the canvas failed: {e:?}");
            }
            if dark {
                snapshot.pop();
            }
            snapshot.pop();
            // A frame should take well under 16 ms; note slow ones.
            let took = started.elapsed();
            if took.as_millis() >= 50 {
                tracing::warn!("drawing the page took {} ms", took.as_millis());
            }
        }
    }
}

glib::wrapper! {
    pub struct InkCanvas(ObjectSubclass<imp::InkCanvas>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Default for InkCanvas {
    fn default() -> Self {
        Self::new()
    }
}

impl InkCanvas {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// A canvas that uses `config` for its pen settings, so the tool bar
    /// works the same for every open note (tabs).
    pub fn with_config(config: &EngineConfigShared) -> Self {
        let canvas = Self::new();
        canvas.imp().config.replace(config.clone());
        canvas.edit(|engine| engine.install_config(config));
        canvas
    }

    /// Read access to the engine. Don't hold it across calls that may change it.
    pub fn engine_ref(&self) -> Ref<'_, Engine> {
        self.imp().engine.borrow()
    }

    /// Write access to the engine.
    pub fn engine_mut(&self) -> RefMut<'_, Engine> {
        self.imp().engine.borrow_mut()
    }

    /// Whether a finger on the touch screen draws (Preferences).
    pub fn set_touch_draws(&self, draws: bool) {
        self.imp().touch_draws.set(draws);
    }

    /// Show the note with dark pages (on screen only; see `theme.rs`).
    pub fn set_dark_pages(&self, dark: bool) {
        if self.imp().dark_pages.replace(dark) != dark {
            self.queue_draw();
        }
    }

    /// Ink replay is showing: ignore the pen and keyboard (see `replay.rs`).
    pub fn set_replaying(&self, replaying: bool) {
        self.imp().replaying.set(replaying);
    }

    /// The pen settings shared with the engine. Write to it to change
    /// colors, widths and styles: `canvas.engine_config().write().pens_config...`
    pub fn engine_config(&self) -> EngineConfigShared {
        self.imp().config.borrow().clone()
    }

    /// Register a callback for refreshing buttons/labels after engine changes.
    pub fn connect_ui_update<F: Fn(&InkCanvas, &WidgetFlags) + 'static>(&self, f: F) {
        self.imp().ui_update.borrow_mut().push(Box::new(f));
    }

    /// Change the note with `change` and update the canvas for it.
    pub fn edit(&self, change: impl FnOnce(&mut Engine) -> WidgetFlags) {
        let flags = change(&mut self.engine_mut());
        self.handle_widget_flags(flags);
    }

    /// Every engine call returns `WidgetFlags` saying what must be updated.
    /// This is the single place where we act on them.
    pub fn handle_widget_flags(&self, flags: WidgetFlags) {
        if flags.redraw {
            self.queue_draw();
        }
        if flags.resize || flags.view_modified || flags.zoomed_temporarily {
            self.queue_allocate();
        }
        if flags.store_modified {
            self.imp().modified.set(true);
        }
        if let Some(typing) = flags.enable_text_preprocessing
            && let Some((keys, im)) = self.imp().keys.borrow().as_ref()
        {
            // While typing, letters come as text from the input method;
            // otherwise as plain key presses (e.g. Delete for a selection).
            keys.set_im_context(typing.then_some(im));
        }
        if flags.zoomed {
            // After a zoom, everything visible must be re-rendered at the new
            // resolution, so forget the previously rendered area.
            self.engine_mut().forget_content_rendered_viewport();
            self.queue_allocate();
        }
        for f in self.imp().ui_update.borrow().iter() {
            f(self, &flags);
        }
        self.schedule_animation_frame();
    }

    /// The file this note is saved in, if any.
    pub fn file(&self) -> Option<PathBuf> {
        self.imp().file.borrow().clone()
    }

    pub fn set_file(&self, file: Option<&Path>) {
        self.imp().file.replace(file.map(Path::to_path_buf));
    }

    /// Whether there are changes that are not saved yet.
    pub fn is_modified(&self) -> bool {
        self.imp().modified.get()
    }

    pub fn set_modified(&self, modified: bool) {
        self.imp().modified.set(modified);
    }

    /// Replace the current note with a loaded one. `keep_view`: stay at the
    /// same place and zoom (when reloading the same note).
    pub fn load_snapshot(&self, snapshot: EngineSnapshot, file: Option<&Path>, keep_view: bool) {
        let view = keep_view.then(|| self.engine_ref().camera.clone());
        // Another note: an ink replay of the old one ends.
        self.engine_mut().replay = None;
        let mut flags = self.engine_mut().load_snapshot(snapshot);
        if let Some(camera) = view {
            self.engine_mut().camera = camera;
        }
        // The file's camera has its own scale; use this screen's.
        flags |= self
            .engine_mut()
            .set_scale_factor(self.scale_factor() as f64);
        self.engine_mut().forget_content_rendered_viewport();
        self.set_file(file);
        self.handle_widget_flags(flags);
        self.set_modified(false);
    }

    /// Start a new, empty note with the given page settings.
    pub fn new_document(&self, config: DocumentConfig) {
        let mut flags = {
            let mut engine = self.engine_mut();
            engine.document.config = config;
            engine.clear() // removes all strokes and the undo history
                | engine.doc_resize_to_fit_content()
                | engine.background_rendering_regenerate()
                // top of the first page, horizontally centered
                | engine.return_to_origin(Some(self.width() as f64))
        };
        flags.refresh_ui = true;
        self.engine_mut().forget_content_rendered_viewport();
        self.set_file(None);
        self.handle_widget_flags(flags);
        self.set_modified(false);
    }

    /// Last pointer position over the canvas, if the pointer is on it.
    pub(super) fn pointer_pos(&self) -> Option<na::Vector2<f64>> {
        self.imp().pointer_pos.get()
    }

    pub(super) fn set_pointer_pos(&self, pos: Option<na::Vector2<f64>>) {
        self.imp().pointer_pos.set(pos);
    }

    pub fn undo(&self) {
        self.edit(|engine| engine.undo(Instant::now()));
    }

    pub fn redo(&self) {
        self.edit(|engine| engine.redo(Instant::now()));
    }

    /// Multiply the zoom by `factor`, keeping the point `focus` (in widget
    /// coordinates) fixed on screen. Without a focus, the center stays fixed.
    pub fn zoom_by(&self, factor: f64, focus: Option<na::Vector2<f64>>) {
        let (old_zoom, offset, size) = {
            let engine = self.engine_ref();
            (
                engine.camera.total_zoom(),
                engine.camera.offset(),
                engine.camera.size(),
            )
        };
        let new_zoom = (old_zoom * factor).clamp(Camera::ZOOM_MIN, Camera::ZOOM_MAX);
        let focus = focus.unwrap_or(size * 0.5);
        let new_offset = ((offset + focus) / old_zoom) * new_zoom - focus;

        let mut flags = self.engine_mut().zoom_w_timeout(new_zoom);
        flags |= self.engine_mut().camera_set_offset_expand(new_offset);
        self.handle_widget_flags(flags);
    }

    /// Move the view by `delta` pixels.
    pub fn pan_by(&self, delta: na::Vector2<f64>) {
        let offset = self.engine_ref().camera.offset();
        self.edit(|engine| engine.camera_set_offset_expand(offset + delta));
    }

    /// The engine runs slow work (e.g. rendering images, zoom timeouts) in the
    /// background and sends "tasks" back to us. We handle them here, on the
    /// UI thread.
    fn setup_engine_tasks(&self) {
        let handle = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            async move {
                let Some(mut tasks) = canvas.engine_mut().take_engine_tasks_rx() else {
                    tracing::error!("engine task receiver was already taken");
                    return;
                };
                while let Some(task) = tasks.recv().await {
                    let (flags, quit) = canvas.engine_mut().handle_engine_task(task);
                    canvas.handle_widget_flags(flags);
                    if quit {
                        break;
                    }
                }
            }
        ));
        self.imp().task_handler.replace(Some(handle));
    }

    /// Some tools (e.g. the laser pointer) animate: the engine "claims" a
    /// frame and wants to be called on the next screen refresh. We run a
    /// per-frame callback only while frames are wanted, so the app stays
    /// idle (no CPU use) when nothing moves.
    fn schedule_animation_frame(&self) {
        if self.imp().animating.get() || !self.engine_ref().animation.frame_in_flight() {
            return;
        }
        self.imp().animating.set(true);
        self.add_tick_callback(|canvas, _clock| {
            if canvas.engine_mut().animation.process_frame() {
                canvas.engine_mut().handle_animation_frame();
                canvas.queue_draw();
            }
            if canvas.engine_ref().animation.frame_in_flight() {
                glib::ControlFlow::Continue
            } else {
                canvas.imp().animating.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    /// Show the right pointer for an event from the pen (`stylus`) or the
    /// mouse, touching the page (`down`) or not (see `pointer.rs`). Called
    /// for every pen event, so it only acts when the pointer changes.
    pub(crate) fn update_pointer(&self, stylus: bool, down: bool) {
        let look = pointer::look(self, stylus, down);
        if self.imp().pointer_look.borrow().as_ref() == Some(&look) {
            return;
        }
        self.set_cursor(pointer::cursor(&look).as_ref());
        self.imp().pointer_look.replace(Some(look));
    }

    /// What the pen shows over the page (Preferences → Look).
    pub fn set_pen_pointer(&self, pointer: crate::settings::PenPointer) {
        self.imp().pen_pointer.set(pointer);
        // Shown from the pen's next movement on.
        self.imp().pointer_look.replace(None);
    }
}
