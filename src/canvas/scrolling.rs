//! Scroll bars over the page, and gliding after a flick.
//!
//! The scroll bars are libadwaita's thin "overlay" bars, laid over the
//! canvas: they show while the view moves or while the pointer is over
//! them, then fade. They follow the camera (`sync_scroll_bars`, called on
//! every layout pass) and move it when dragged.
//!
//! A flick on a touchpad or touch screen keeps the page gliding, slowing
//! down like GTK's own lists (`glide`).

use super::InkCanvas;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// How many pixels one mouse-wheel click scrolls at normal speed.
pub(super) const WHEEL_STEP: f64 = 120.0;
/// How quickly a glide slows down: it travels its starting speed / FRICTION.
const FRICTION: f64 = 4.0;
/// A glide stops below this speed (pixels per second).
const MIN_GLIDE_SPEED: f64 = 30.0;
/// The scroll bars fade this long after the view stopped moving.
const SHOW_BARS_FOR: Duration = Duration::from_millis(1200);

/// The two scroll bars of a canvas.
pub(super) struct ScrollBars {
    horizontal: gtk4::Scrollbar,
    vertical: gtk4::Scrollbar,
    /// Set while the bars are updated from the camera, so that doesn't move
    /// the camera again.
    syncing: Cell<bool>,
    /// The view the bars showed last (offset, size), to show them only when
    /// the view moved.
    last_view: Cell<Option<(na::Vector2<f64>, na::Vector2<f64>)>>,
    /// Fades the bars after `SHOW_BARS_FOR`.
    fade: RefCell<Option<glib::SourceId>>,
}

impl ScrollBars {
    fn bars(&self) -> [&gtk4::Scrollbar; 2] {
        [&self.horizontal, &self.vertical]
    }

    fn hovered(&self) -> bool {
        self.bars().iter().any(|bar| bar.has_css_class("hovering"))
    }

    /// Show the bars, and fade them later unless the pointer is over them.
    fn show(self: &Rc<Self>) {
        for bar in self.bars() {
            bar.remove_css_class("faded");
        }
        if let Some(fade) = self.fade.take() {
            fade.remove();
        }
        if self.hovered() {
            return;
        }
        let bars = Rc::downgrade(self);
        let fade = glib::timeout_add_local_once(SHOW_BARS_FOR, move || {
            if let Some(bars) = bars.upgrade() {
                bars.fade.take();
                for bar in bars.bars() {
                    bar.add_css_class("faded");
                }
            }
        });
        self.fade.replace(Some(fade));
    }
}

/// The canvas with its scroll bars laid over it: put this in the window
/// where the canvas goes.
pub fn with_scroll_bars(canvas: &InkCanvas) -> gtk4::Overlay {
    let overlay = gtk4::Overlay::builder()
        .child(canvas)
        .hexpand(true)
        .vexpand(true)
        .build();
    let bar = |orientation, halign, valign| {
        let bar = gtk4::Scrollbar::builder()
            .orientation(orientation)
            .adjustment(&gtk4::Adjustment::default())
            .halign(halign)
            .valign(valign)
            .css_classes(["overlay-indicator", "vesper-scroll", "faded"])
            .build();
        overlay.add_overlay(&bar);
        bar
    };
    let bars = Rc::new(ScrollBars {
        horizontal: bar(
            gtk4::Orientation::Horizontal,
            gtk4::Align::Fill,
            gtk4::Align::End,
        ),
        vertical: bar(
            gtk4::Orientation::Vertical,
            gtk4::Align::End,
            gtk4::Align::Fill,
        ),
        syncing: Cell::new(false),
        last_view: Cell::new(None),
        fade: RefCell::new(None),
    });
    // The horizontal bar stops where the vertical one starts.
    bars.horizontal.set_margin_end(8);

    for (axis, bar) in bars.bars().into_iter().enumerate() {
        // Over a bar: it widens (libadwaita's "hovering") and stays.
        let motion = gtk4::EventControllerMotion::new();
        motion.connect_enter(glib::clone!(
            #[weak]
            bar,
            #[weak]
            bars,
            move |_, _, _| {
                bar.add_css_class("hovering");
                bars.show();
            }
        ));
        motion.connect_leave(glib::clone!(
            #[weak]
            bar,
            #[weak]
            bars,
            move |_| {
                bar.remove_css_class("hovering");
                bars.show();
            }
        ));
        bar.add_controller(motion);

        // Dragging a bar (or clicking beside its handle) moves the view.
        bar.adjustment().connect_value_changed(glib::clone!(
            #[weak]
            canvas,
            #[weak]
            bars,
            move |adjustment| {
                if bars.syncing.get() {
                    return;
                }
                canvas.stop_glide();
                let mut offset = canvas.engine_ref().camera.offset();
                offset[axis] = adjustment.value();
                let flags = canvas.engine_mut().camera_set_offset_expand(offset);
                canvas.handle_widget_flags(flags);
            }
        ));
    }
    canvas.imp().scroll_bars.replace(Some(bars));
    overlay
}

impl InkCanvas {
    /// Make the scroll bars match the view (after every layout pass).
    pub(super) fn sync_scroll_bars(&self) {
        let Some(bars) = self.imp().scroll_bars.borrow().clone() else {
            return;
        };
        let (mins, maxs, offset, size) = {
            let engine = self.engine_ref();
            let (mins, maxs) = engine.camera.surface_mins_maxs(&engine.document);
            (mins, maxs, engine.camera.offset(), engine.camera.size())
        };
        bars.syncing.set(true);
        for (axis, bar) in bars.bars().into_iter().enumerate() {
            let lower = mins[axis].min(offset[axis]);
            let upper = maxs[axis].max(offset[axis] + size[axis]);
            bar.adjustment().configure(
                offset[axis],
                lower,
                upper,
                WHEEL_STEP,
                size[axis] * 0.9,
                size[axis],
            );
            // Nothing to scroll (e.g. a page narrower than the window).
            bar.set_visible(upper - lower > size[axis] + 1.0);
        }
        bars.syncing.set(false);

        let view = Some((offset, size));
        let moved = bars
            .last_view
            .replace(view)
            .is_some_and(|(old_offset, _)| (old_offset - offset).norm() > 0.5);
        if moved {
            bars.show();
        }
    }

    /// Keep moving the page at `velocity` (pixels per second, in the
    /// direction the view moves), slowing down until it stops. A new
    /// flick replaces the glide; touching the page stops it.
    pub(super) fn glide(&self, velocity: na::Vector2<f64>) {
        let imp = self.imp();
        if velocity.norm() < MIN_GLIDE_SPEED {
            return;
        }
        imp.glide_velocity.set(velocity);
        if imp.gliding.replace(true) {
            return; // the running glide takes the new speed
        }
        let last_frame = Cell::new(None::<i64>);
        self.add_tick_callback(move |canvas, clock| {
            let imp = canvas.imp();
            let now = clock.frame_time(); // microseconds
            let dt = last_frame
                .replace(Some(now))
                .map_or(1.0 / 60.0, |last| (now - last) as f64 / 1e6)
                .clamp(0.0, 0.1);
            let mut velocity = imp.glide_velocity.get();
            if velocity.norm() >= MIN_GLIDE_SPEED {
                let before = canvas.engine_ref().camera.offset();
                canvas.pan_by(velocity * dt);
                let moved = canvas.engine_ref().camera.offset() - before;
                // At an edge, stop going that way.
                for axis in 0..2 {
                    if moved[axis].abs() < 0.01 && (velocity[axis] * dt).abs() >= 0.01 {
                        velocity[axis] = 0.0;
                    }
                }
                velocity = slow_down(velocity, dt);
                imp.glide_velocity.set(velocity);
            }
            if velocity.norm() < MIN_GLIDE_SPEED {
                imp.glide_velocity.set(na::Vector2::zeros());
                imp.gliding.set(false);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// Stop a glide (the page was touched, or scrolled again).
    pub(crate) fn stop_glide(&self) {
        self.imp().glide_velocity.set(na::Vector2::zeros());
    }

    /// How far the wheel and touchpad scroll, times normal (Preferences).
    pub fn set_scroll_speed(&self, factor: f64) {
        self.imp().scroll_speed.set(factor);
    }

    pub(super) fn scroll_speed(&self) -> f64 {
        self.imp().scroll_speed.get()
    }
}

/// A glide's speed `dt` seconds later.
fn slow_down(velocity: na::Vector2<f64>, dt: f64) -> na::Vector2<f64> {
    velocity * (-FRICTION * dt).exp()
}

/// CSS for the bars: they fade out, and come back at once.
pub const CSS: &str = "scrollbar.vesper-scroll { transition: opacity 150ms ease-out; }\n\
                       scrollbar.vesper-scroll.faded { opacity: 0; \
                       transition: opacity 400ms ease-in; }\n";

#[cfg(test)]
mod tests {
    use super::*;

    /// A canvas showing a long note with pages, 800×600 pixels.
    fn long_note() -> (InkCanvas, gtk4::Overlay) {
        let canvas = InkCanvas::new();
        let overlay = with_scroll_bars(&canvas);
        let config = vesper_engine::document::DocumentConfig {
            layout: vesper_engine::document::Layout::FixedSize,
            ..Default::default()
        };
        canvas.new_document(config);
        {
            let mut engine = canvas.engine_mut();
            for _ in 0..20 {
                let _ = engine.doc_add_page_fixed_size();
            }
            let _ = engine.camera_set_size(na::vector![800.0, 600.0]);
        }
        canvas.sync_scroll_bars();
        (canvas, overlay)
    }

    fn bars(canvas: &InkCanvas) -> Rc<ScrollBars> {
        canvas.imp().scroll_bars.borrow().clone().unwrap()
    }

    #[test]
    fn the_scroll_bars_follow_the_view_and_move_it() {
        gtk4::test_synced(|| {
            let (canvas, _overlay) = long_note();
            let bars = bars(&canvas);
            let vertical = bars.vertical.adjustment();
            assert_eq!(vertical.page_size(), 600.0);
            assert!(vertical.upper() - vertical.lower() > 20.0 * 600.0);
            assert!(bars.vertical.is_visible());

            // Scrolling moves the bar's handle …
            canvas.pan_by(na::vector![0.0, 1000.0]);
            canvas.sync_scroll_bars();
            assert_eq!(vertical.value(), canvas.engine_ref().camera.offset().y);
            assert!(!bars.vertical.has_css_class("faded"), "shown while moving");

            // … and dragging the handle moves the view.
            vertical.set_value(5000.0);
            assert_eq!(canvas.engine_ref().camera.offset().y, 5000.0);
        });
    }

    #[test]
    fn nothing_to_scroll_sideways_hides_that_bar() {
        gtk4::test_synced(|| {
            let (canvas, _overlay) = long_note();
            // The page (A4 at 100 %) is narrower than a wide window.
            {
                // As the canvas does on a resize: new size, then place again.
                let mut engine = canvas.engine_mut();
                let _ = engine.camera_set_size(na::vector![2000.0, 600.0]);
                let offset = engine.camera.offset();
                let _ = engine.camera_set_offset(offset);
            }
            canvas.sync_scroll_bars();
            assert!(!bars(&canvas).horizontal.is_visible());
        });
    }

    #[test]
    fn a_flick_glides_a_quarter_of_its_speed_and_stops_soon() {
        // A flick at 2000 pixels per second, frame by frame at 60 Hz.
        let (mut velocity, mut travelled, mut time) = (na::vector![0.0, 2000.0], 0.0, 0.0);
        let dt = 1.0 / 60.0;
        while velocity.norm() >= MIN_GLIDE_SPEED {
            travelled += velocity.y * dt;
            velocity = slow_down(velocity, dt);
            time += dt;
        }
        assert!((470.0..=510.0).contains(&travelled), "{travelled}");
        assert!(time < 1.2, "{time}");
    }

    #[test]
    fn the_scroll_speed_setting_scales_the_wheel() {
        gtk4::test_synced(|| {
            let canvas = InkCanvas::new();
            assert_eq!(canvas.scroll_speed(), 1.0);
            canvas.set_scroll_speed(crate::settings::ScrollSpeed::Fast.factor());
            assert_eq!(canvas.scroll_speed() * WHEEL_STEP, 240.0);
        });
    }
}
