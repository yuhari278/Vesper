//! Ink replay (like OneNote's): plays back how a note was written, in the
//! order the strokes were made. Each pen stroke is drawn out along its path
//! at an even pace (notes don't record how fast you wrote); shapes and text
//! boxes appear whole. PDF pages and pictures stay visible throughout.
//!
//! Only the screen changes: the engine's `replay` view hides what comes
//! later. The note, saving and exports are not affected. While replaying
//! the pen does nothing (you can still scroll and zoom), and any change to
//! the note ends the replay.

use crate::canvas::InkCanvas;
use gtk4::prelude::*;
use gtk4::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use vesper_compose::penpath::PenPath;
use vesper_engine::replay::ReplayView;
use vesper_engine::store::chrono_comp::StrokeLayer;
use vesper_engine::strokes::{BrushStroke, Stroke};

/// How fast a pen stroke is drawn out at 1×, in note pixels per second
/// (about the speed of calm handwriting).
const PACE: f64 = 500.0;
/// The shortest and longest time one stroke takes at 1×.
const MIN_STROKE: f64 = 0.05;
const MAX_STROKE: f64 = 2.0;
/// How long shapes, text boxes and other whole items take to appear.
const WHOLE_ITEM: f64 = 0.3;
/// The pause between two strokes.
const GAP: f64 = 0.04;
/// The speeds you can choose.
const SPEEDS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];

/// One stroke in the replay.
struct Item {
    /// Its drawing order (`ChronoComponent::t`).
    t: u32,
    layer: StrokeLayer,
    stroke: Arc<Stroke>,
    /// When it starts being drawn, and for how long (seconds at 1×).
    start: f64,
    duration: f64,
    /// For pen strokes: the length of the path up to the end of each piece.
    lengths: Vec<f64>,
}

/// The whole replay: every highlight and ink stroke, in order.
struct Timeline {
    items: Vec<Item>,
    total: f64,
}

impl Timeline {
    fn new(snapshot: &vesper_engine::engine::EngineSnapshot) -> Self {
        let mut strokes: Vec<_> = snapshot
            .stroke_components
            .iter()
            .filter_map(|(key, stroke)| {
                let chrono = snapshot.chrono_components.get(key)?;
                (chrono.layer >= StrokeLayer::Highlighter)
                    .then(|| (chrono.t(), chrono.layer, stroke.clone()))
            })
            .collect();
        strokes.sort_by_key(|(t, ..)| *t);

        let mut items = Vec::with_capacity(strokes.len());
        let mut time = 0.0;
        for (t, layer, stroke) in strokes {
            let (duration, lengths) = match &*stroke {
                Stroke::BrushStroke(brush) => {
                    let lengths = path_lengths(&brush.path);
                    let length = lengths.last().copied().unwrap_or(0.0);
                    ((length / PACE).clamp(MIN_STROKE, MAX_STROKE), lengths)
                }
                _ => (WHOLE_ITEM, Vec::new()),
            };
            items.push(Item {
                t,
                layer,
                stroke,
                start: time,
                duration,
                lengths,
            });
            time += duration + GAP;
        }
        let total = items.last().map_or(0.0, |i| i.start + i.duration);
        Self { items, total }
    }

    /// What the screen shows `time` seconds into the replay.
    fn view_at(&self, time: f64) -> ReplayView {
        // The first stroke not finished yet.
        let current = self
            .items
            .partition_point(|item| item.start + item.duration <= time);
        let Some(item) = self.items.get(current) else {
            return ReplayView {
                shown_before: u32::MAX,
                partial: None,
            };
        };
        let partial = (time >= item.start).then(|| {
            let done = (time - item.start) / item.duration;
            let stroke = match &*item.stroke {
                Stroke::BrushStroke(brush) => {
                    let written = done * item.lengths.last().copied().unwrap_or(0.0);
                    let pieces = item.lengths.partition_point(|l| *l <= written);
                    let path = PenPath::new_w_segments(
                        brush.path.start,
                        brush.path.segments[..pieces].iter().cloned(),
                    );
                    Stroke::BrushStroke(BrushStroke::from_penpath(path, brush.style.clone()))
                }
                other => other.clone(),
            };
            (stroke, item.layer)
        });
        ReplayView {
            shown_before: item.t,
            partial,
        }
    }
}

/// The length of a pen path up to the end of each piece (straight-line
/// distances; close enough for pacing).
fn path_lengths(path: &PenPath) -> Vec<f64> {
    let mut last = path.start.pos;
    let mut length = 0.0;
    path.segments
        .iter()
        .map(|segment| {
            let end = segment.end().pos;
            length += (end - last).norm();
            last = end;
            length
        })
        .collect()
}

/// "1:05" for 65 seconds.
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The replay bar at the bottom of the window, and the replay itself.
pub struct Replay {
    pub bar: gtk4::Box,
    canvas: InkCanvas,
    play: gtk4::Button,
    scale: gtk4::Scale,
    time_label: gtk4::Label,
    speed: gtk4::DropDown,
    timeline: RefCell<Option<Timeline>>,
    /// Seconds (at 1×) into the replay.
    time: Cell<f64>,
    playing: Cell<bool>,
    /// The frame clock time of the last frame (µs), while playing.
    last_frame: Cell<Option<i64>>,
    tick: RefCell<Option<gtk4::TickCallbackId>>,
    /// The slider is being moved by the replay, not by you.
    moving_scale: Cell<bool>,
}

impl Replay {
    pub fn new(canvas: &InkCanvas) -> Rc<Self> {
        let play = gtk4::Button::builder()
            .icon_name("media-playback-pause-symbolic")
            .tooltip_text("Pause")
            .css_classes(["flat", "circular"])
            .build();
        let scale = gtk4::Scale::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .hexpand(true)
            .draw_value(false)
            .tooltip_text("Drag to go to any point")
            .build();
        let time_label = gtk4::Label::builder()
            .css_classes(["numeric", "dim-label"])
            .width_chars(11)
            .xalign(1.0)
            .build();
        let names: Vec<String> = SPEEDS.iter().map(|s| format!("{s}×")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let speed = gtk4::DropDown::from_strings(&names);
        speed.set_tooltip_text(Some("Replay speed"));
        speed.set_selected(1);
        let close = gtk4::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("End ink replay")
            .css_classes(["flat", "circular"])
            .build();
        let title = gtk4::Label::builder()
            .label("Ink replay")
            .css_classes(["heading"])
            .build();

        let bar = gtk4::Box::builder()
            .spacing(8)
            .margin_start(12)
            .margin_end(6)
            .margin_top(4)
            .margin_bottom(4)
            .visible(false)
            .build();
        bar.append(&title);
        bar.append(&play);
        bar.append(&scale);
        bar.append(&time_label);
        bar.append(&speed);
        bar.append(&close);

        let replay = Rc::new(Self {
            bar,
            canvas: canvas.clone(),
            play: play.clone(),
            scale: scale.clone(),
            time_label,
            speed,
            timeline: RefCell::new(None),
            time: Cell::new(0.0),
            playing: Cell::new(false),
            last_frame: Cell::new(None),
            tick: RefCell::new(None),
            moving_scale: Cell::new(false),
        });

        let weak = Rc::downgrade(&replay);
        play.connect_clicked(move |_| {
            if let Some(r) = weak.upgrade() {
                r.set_playing(!r.playing.get());
            }
        });
        let weak = Rc::downgrade(&replay);
        close.connect_clicked(move |_| {
            if let Some(r) = weak.upgrade() {
                r.stop();
            }
        });
        let weak = Rc::downgrade(&replay);
        scale.connect_value_changed(move |scale| {
            if let Some(r) = weak.upgrade()
                && !r.moving_scale.get()
            {
                r.time.set(scale.value());
                r.show_frame();
            }
        });
        // Any change to the note (or another note opened) ends the replay.
        let weak = Rc::downgrade(&replay);
        canvas.connect_ui_update(move |canvas, flags| {
            if let Some(r) = weak.upgrade()
                && r.is_active()
                && (flags.store_modified || canvas.engine_ref().replay.is_none())
            {
                r.stop();
            }
        });
        replay
    }

    pub fn is_active(&self) -> bool {
        self.timeline.borrow().is_some()
    }

    /// Start replaying the note from the beginning. `false` if it has no
    /// strokes to replay.
    pub fn start(self: &Rc<Self>) -> bool {
        let timeline = Timeline::new(&self.canvas.engine_ref().take_snapshot());
        if timeline.items.is_empty() {
            return false;
        }
        self.scale.set_range(0.0, timeline.total.max(0.01));
        self.timeline.replace(Some(timeline));
        self.time.set(0.0);
        self.canvas.set_replaying(true);
        self.bar.set_visible(true);
        self.show_frame();
        self.set_playing(true);
        true
    }

    /// End the replay and show the whole note again.
    pub fn stop(self: &Rc<Self>) {
        self.set_playing(false);
        self.timeline.replace(None);
        self.bar.set_visible(false);
        self.canvas.set_replaying(false);
        self.canvas.engine_mut().replay = None;
        self.canvas.queue_draw();
    }

    fn speed(&self) -> f64 {
        SPEEDS[(self.speed.selected() as usize).min(SPEEDS.len() - 1)]
    }

    fn set_playing(self: &Rc<Self>, playing: bool) {
        let total = self.timeline.borrow().as_ref().map_or(0.0, |t| t.total);
        if playing && self.time.get() >= total {
            self.time.set(0.0); // at the end: play again from the start
        }
        self.playing.set(playing);
        let (icon, tip) = if playing {
            ("media-playback-pause-symbolic", "Pause")
        } else {
            ("media-playback-start-symbolic", "Play")
        };
        self.play.set_icon_name(icon);
        self.play.set_tooltip_text(Some(tip));

        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
        if playing {
            self.last_frame.set(None);
            let weak = Rc::downgrade(self);
            let tick = self.canvas.add_tick_callback(move |_, clock| {
                let Some(r) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if r.advance(clock) {
                    return glib::ControlFlow::Continue;
                }
                // Finished: stay on the whole note, ready to play again.
                // (`Break` removes this callback, so forget it first.)
                r.tick.take();
                r.set_playing(false);
                glib::ControlFlow::Break
            });
            self.tick.replace(Some(tick));
        }
    }

    /// One frame of playing. `false` once the end is reached.
    fn advance(&self, clock: &gdk::FrameClock) -> bool {
        let now = clock.frame_time();
        if let Some(last) = self.last_frame.replace(Some(now)) {
            let elapsed = (now - last) as f64 / 1_000_000.0;
            self.time.set(self.time.get() + elapsed * self.speed());
        }
        let total = self.timeline.borrow().as_ref().map_or(0.0, |t| t.total);
        let finished = self.time.get() >= total;
        if finished {
            self.time.set(total);
        }
        self.show_frame();
        !finished
    }

    /// Show the note as it was at the current time.
    fn show_frame(&self) {
        let time = self.time.get();
        let Some(view) = self.timeline.borrow().as_ref().map(|t| t.view_at(time)) else {
            return;
        };
        let total = self.timeline.borrow().as_ref().map_or(0.0, |t| t.total);
        self.canvas.engine_mut().replay = Some(view);
        self.canvas.queue_draw();
        self.moving_scale.set(true);
        self.scale.set_value(time);
        self.moving_scale.set(false);
        self.time_label
            .set_label(&format!("{} / {}", clock(time), clock(total)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::draw_stroke;
    use vesper_engine::Engine;
    use vesper_engine::engine::EngineConfigShared;
    use vesper_engine::pens::PenStyle;

    fn note_with_two_strokes() -> Engine {
        let mut engine = Engine::default();
        let _ = engine.install_config(&EngineConfigShared::default());
        write_two_strokes(&mut engine);
        engine
    }

    fn write_two_strokes(engine: &mut Engine) {
        let _ = engine.change_pen_style(PenStyle::Brush);
        // About 500 px long: about 1 s at 1×.
        draw_stroke(engine, &[(0.0, 0.0), (500.0, 0.0)]);
        // Very short: the minimum time.
        draw_stroke(engine, &[(0.0, 100.0), (1.0, 100.0)]);
    }

    #[test]
    fn strokes_play_in_order_at_an_even_pace() {
        let engine = note_with_two_strokes();
        let timeline = Timeline::new(&engine.take_snapshot());
        assert_eq!(timeline.items.len(), 2);
        let (first, second) = (&timeline.items[0], &timeline.items[1]);
        assert!(first.t < second.t);
        let length = *first.lengths.last().unwrap();
        assert!((450.0..550.0).contains(&length), "length {length}");
        assert!((first.duration - length / PACE).abs() < 1e-9);
        assert_eq!(second.duration, MIN_STROKE);
        assert!((second.start - (first.duration + GAP)).abs() < 1e-9);
        assert!((timeline.total - (first.duration + GAP + MIN_STROKE)).abs() < 1e-9);

        // Before anything: nothing shown, the first stroke just starting.
        let view = timeline.view_at(0.0);
        assert_eq!(view.shown_before, first.t);
        // Half way through the first stroke: about half of it is drawn.
        let view = timeline.view_at(first.duration / 2.0);
        let Some((Stroke::BrushStroke(part), _)) = &view.partial else {
            panic!("the first stroke should be partly drawn")
        };
        let Stroke::BrushStroke(whole) = &*first.stroke else {
            unreachable!()
        };
        let reached = part
            .path
            .segments
            .last()
            .map_or(part.path.start.pos.x, |s| s.end().pos.x);
        assert!((reached - 250.0).abs() < 30.0, "reached x = {reached}");
        assert!(part.path.segments.len() < whole.path.segments.len());
        // In the pause after it: the first is shown whole, nothing partial.
        let view = timeline.view_at(first.duration + GAP / 2.0);
        assert_eq!(view.shown_before, second.t);
        assert!(view.partial.is_none());
        // At the end: everything.
        let view = timeline.view_at(timeline.total);
        assert_eq!(view.shown_before, u32::MAX);
        assert!(view.partial.is_none());
    }

    #[test]
    fn replay_only_changes_the_screen_and_ends_on_any_change() {
        gtk4::test_synced(|| {
            let canvas = InkCanvas::new();
            write_two_strokes(&mut canvas.engine_mut());
            let replay = Replay::new(&canvas);
            assert!(replay.start());
            assert!(replay.is_active() && replay.bar.is_visible());
            assert!(canvas.engine_ref().replay.is_some());
            // Jump to the middle with the slider.
            replay.scale.set_value(0.5);
            assert_eq!(replay.time.get(), 0.5);
            // Nothing in the note changed.
            assert!(!canvas.is_modified());
            assert_eq!(
                canvas.engine_ref().extract_document_content().strokes.len(),
                2
            );
            // Undo changes the note: the replay ends.
            canvas.undo();
            assert!(!replay.is_active());
            assert!(canvas.engine_ref().replay.is_none());
            assert!(!replay.bar.is_visible());

            // Opening another note ends it too.
            assert!(replay.start());
            canvas.load_snapshot(note_with_two_strokes().take_snapshot(), None, false);
            assert!(!replay.is_active());
        });
    }

    /// What the screen shows during replay: nothing at the start, part of
    /// the first stroke half way through it, everything at the end.
    /// `VESPER_RENDER_OUT=/folder` saves the pictures.
    #[test]
    fn the_screen_shows_the_note_part_way() {
        use crate::testutil::{inked, render};
        gtk4::test_synced(|| {
            let note = note_with_two_strokes().take_snapshot();
            let timeline = Timeline::new(&note);
            let first = timeline.items[0].duration;
            let at = |time: Option<f64>, name: &str| {
                // A fresh engine each time (`render` takes its task queue).
                let mut engine = Engine::default();
                let _ = engine.install_config(&EngineConfigShared::default());
                let _ = engine.load_snapshot(note.clone());
                engine.replay = time.map(|t| timeline.view_at(t));
                let (texture, pixels) = render(&mut engine, (700.0, 300.0));
                if let Ok(out) = std::env::var("VESPER_RENDER_OUT") {
                    texture
                        .save_to_png(format!("{out}/replay-{name}.png"))
                        .unwrap();
                }
                inked(&pixels)
            };
            let whole = at(None, "whole");
            let start = at(Some(0.0), "start");
            let half = at(Some(first / 2.0), "half");
            let end = at(Some(timeline.total), "end");
            assert!(start < 20, "only the pen's first touch: {start}");
            assert!(
                half > whole / 4 && half < whole * 3 / 4,
                "{half} of {whole}"
            );
            assert_eq!(end, whole);
        });
    }

    #[test]
    fn an_empty_note_has_nothing_to_replay() {
        gtk4::test_synced(|| {
            let canvas = InkCanvas::new();
            let replay = Replay::new(&canvas);
            assert!(!replay.start());
            assert!(!replay.is_active());
        });
    }
}
