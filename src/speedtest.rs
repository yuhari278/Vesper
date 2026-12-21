//! Speed tests (not run by default): how long undo, redo, zoom and
//! scrolling take until everything in view is drawn again, on real notes.
//!
//! ```text
//! VESPER_SPEED_NOTES=/path/to/folder cargo test --release speed -- --ignored --nocapture
//! ```
//! Every `.rnote` / `.vspr` file in the folder is measured (open copies,
//! never your real notes), plus a made-up note with a 300-page PDF.

use crate::testutil::{block_on, draw_stroke, tiny_pdf};
use std::time::{Duration, Instant};
use vesper_engine::Engine;
use vesper_engine::engine::{EngineConfigShared, EngineTask, EngineTaskReceiver};
use vesper_engine::pens::PenStyle;

/// The window the measurements use (like a laptop screen).
const VIEW: (f64, f64) = (1300.0, 900.0);

struct Run {
    engine: Engine,
    tasks: EngineTaskReceiver,
}

/// Drawing work done until the view was complete.
struct Settled {
    time: Duration,
    /// Time spent on the main (window) thread: while it works, the window
    /// can't show new frames.
    main: Duration,
    /// Strokes drawn again in the background.
    redrawn: usize,
}

impl Run {
    fn new(mut engine: Engine) -> Self {
        let tasks = engine.take_engine_tasks_rx().unwrap();
        let _ = engine.camera_set_size(na::vector![VIEW.0, VIEW.1]);
        let _ = engine.return_to_origin(Some(VIEW.0));
        Self { engine, tasks }
    }

    /// Handle the engine's background results until nothing in view is
    /// waiting to be drawn.
    fn settle(&mut self, start: Instant, mut main: Duration) -> Settled {
        let mut redrawn = 0;
        loop {
            let (busy, dirty) = self.engine.rendering_pending();
            if busy == 0 && dirty == 0 {
                break;
            }
            if busy == 0 {
                // Something needs drawing but nothing was started.
                let _ = self.engine.update_rendering_current_viewport();
                if self.engine.rendering_pending().0 == 0 {
                    break;
                }
                continue;
            }
            let Some(task) = block_on(self.tasks.recv()) else {
                break;
            };
            if matches!(task, EngineTask::UpdateStrokeWithImages { .. }) {
                redrawn += 1;
            }
            let handling = Instant::now();
            let _ = self.engine.handle_engine_task(task);
            main += handling.elapsed();
        }
        Settled {
            time: start.elapsed(),
            main,
            redrawn,
        }
    }

    fn report(&mut self, name: &str, what: &str, act: impl FnOnce(&mut Engine)) {
        let start = Instant::now();
        act(&mut self.engine);
        let s = self.settle(start, start.elapsed());
        println!(
            "{name:<20} {what:<14} {:>7.1} ms  main {:>6.1} ms  {:>5} redrawn",
            s.time.as_secs_f64() * 1000.0,
            s.main.as_secs_f64() * 1000.0,
            s.redrawn
        );
    }

    /// Everything the speed test measures on one note.
    fn measure(mut self, name: &str) {
        let items = self.engine.extract_document_content().strokes.len();
        println!("--- {name}: {items} items");
        self.report(name, "first view", |e| {
            let _ = e.update_rendering_current_viewport();
        });
        // Write something in view, then undo and redo it.
        let o = self.engine.camera.viewport().center();
        self.report(name, "write", |e| {
            draw_stroke(e, &[(o.x - 100.0, o.y), (o.x + 100.0, o.y + 30.0)]);
        });
        self.report(name, "undo", |e| {
            let _ = e.undo(Instant::now());
        });
        self.report(name, "redo", |e| {
            let _ = e.redo(Instant::now());
        });
        // Zoom in, then out again (the permanent zoom after pinching).
        self.report(name, "zoom 150 %", |e| {
            let _ = e.handle_engine_task(EngineTask::Zoom(1.5));
        });
        self.report(name, "zoom 100 %", |e| {
            let _ = e.handle_engine_task(EngineTask::Zoom(1.0));
        });
        // Scroll down a screen at a time, five times.
        for i in 1..=5 {
            self.report(name, &format!("scroll {i}"), |e| {
                let offset = e.camera.offset() + na::vector![0.0, VIEW.1];
                let _ = e.camera_set_offset_expand(offset);
                let _ = e.update_rendering_current_viewport();
            });
        }
        // And back up again.
        for i in 1..=5 {
            self.report(name, &format!("scroll up {i}"), |e| {
                let offset = e.camera.offset() - na::vector![0.0, VIEW.1];
                let _ = e.camera_set_offset_expand(offset);
                let _ = e.update_rendering_current_viewport();
            });
        }
    }
}

fn engine() -> Engine {
    let mut engine = Engine::default();
    let _ = engine.install_config(&EngineConfigShared::default());
    engine
}

#[test]
#[ignore = "speed test: run by hand, see the top of speedtest.rs"]
fn speed() {
    gtk4::test_synced(|| {
        if let Ok(folder) = std::env::var("VESPER_SPEED_NOTES") {
            let mut files: Vec<_> = std::fs::read_dir(&folder)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    matches!(
                        p.extension().and_then(|e| e.to_str()),
                        Some("rnote" | "vspr")
                    )
                })
                .collect();
            files.sort();
            for path in files {
                let bytes = std::fs::read(&path).unwrap();
                let start = Instant::now();
                let snapshot = if crate::notefile::is_rnote(&path) {
                    block_on(crate::notefile::import_rnote(bytes))
                } else {
                    block_on(crate::notefile::decode(bytes))
                }
                .unwrap();
                let read = start.elapsed();
                let mut engine = engine();
                let main = Instant::now();
                let _ = engine.load_snapshot(snapshot);
                let main = main.elapsed();
                let name = path.file_stem().unwrap().to_string_lossy().to_string();
                println!(
                    "{name}: opened in {:.0} ms ({:.0} ms reading in the background, {:.1} ms on the main thread)",
                    start.elapsed().as_secs_f64() * 1000.0,
                    read.as_secs_f64() * 1000.0,
                    main.as_secs_f64() * 1000.0
                );
                Run::new(engine).measure(&name);
            }
        }

        // A note made from a 300-page PDF.
        let mut engine = engine();
        let start = Instant::now();
        let receiver =
            engine.generate_pdf_pages_from_bytes(tiny_pdf(300), na::vector![0.0, 0.0], None, None);
        let pages = block_on(receiver).unwrap().unwrap();
        let _ = engine.import_generated_content(pages, true);
        println!(
            "300-page PDF: imported in {:.0} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
        Run::new(engine).measure("300-page PDF");
    });
}

/// Undo and redo draw again only the strokes that changed; the others keep
/// their drawing.
#[test]
fn undo_and_redo_draw_only_what_changed() {
    gtk4::test_synced(|| {
        let mut run = Run::new(engine());
        for i in 0..20 {
            let y = 100.0 + f64::from(i) * 30.0;
            draw_stroke(&mut run.engine, &[(100.0, y), (400.0, y + 10.0)]);
        }
        let _ = run.engine.update_rendering_current_viewport();
        run.settle(Instant::now(), Duration::ZERO);
        draw_stroke(&mut run.engine, &[(500.0, 100.0), (700.0, 300.0)]);
        run.settle(Instant::now(), Duration::ZERO);

        let _ = run.engine.undo(Instant::now());
        assert_eq!(
            run.engine.rendering_pending(),
            (0, 0),
            "nothing to draw after undo"
        );
        let _ = run.engine.redo(Instant::now());
        let (busy, dirty) = run.engine.rendering_pending();
        assert_eq!(busy + dirty, 1, "only the stroke that came back");
        assert_eq!(run.settle(Instant::now(), Duration::ZERO).redrawn, 1);
    });
}

/// Strokes scrolled just out of view keep their drawing, so scrolling back
/// draws nothing again.
#[test]
fn scrolling_back_keeps_the_drawings() {
    gtk4::test_synced(|| {
        let mut run = Run::new(engine());
        for i in 0..40 {
            let y = 100.0 + f64::from(i) * 40.0;
            draw_stroke(&mut run.engine, &[(100.0, y), (400.0, y + 10.0)]);
        }
        let _ = run.engine.update_rendering_current_viewport();
        run.settle(Instant::now(), Duration::ZERO);
        let scroll = |e: &mut Engine, dy: f64| {
            let offset = e.camera.offset() + na::vector![0.0, dy];
            let _ = e.camera_set_offset_expand(offset);
            let _ = e.update_rendering_current_viewport();
        };
        scroll(&mut run.engine, VIEW.1);
        run.settle(Instant::now(), Duration::ZERO);
        scroll(&mut run.engine, -VIEW.1);
        assert_eq!(run.settle(Instant::now(), Duration::ZERO).redrawn, 0);
    });
}

/// A stroke that changed while just off screen (here: brought back by
/// redo) is drawn when scrolled into view, even when the view stays near
/// where the canvas last asked for rendering. Before, the canvas only knew
/// its own renders and skipped it; the stroke stayed an empty placeholder.
#[test]
fn a_stroke_changed_off_screen_is_drawn_when_scrolled_into_view() {
    gtk4::test_synced(|| {
        let mut run = Run::new(engine());
        // What the canvas does on each layout pass (see `size_allocate`).
        let canvas_moves_to = |e: &mut Engine, y: f64| {
            let x = e.camera.offset().x;
            let _ = e.camera_set_offset_expand(na::vector![x, y]);
            if crate::canvas::view_needs_render(e.content_rendered_viewport(), e.camera.viewport())
            {
                let _ = e.update_content_rendering_current_viewport();
            }
        };
        canvas_moves_to(&mut run.engine, 1800.0);
        // A stroke just below the view, in its rendered margin.
        draw_stroke(&mut run.engine, &[(100.0, 2930.0), (400.0, 2990.0)]);
        run.settle(Instant::now(), Duration::ZERO);
        // Up a little: no new rendering needed.
        canvas_moves_to(&mut run.engine, 1620.0);
        // Undo and redo: the stroke comes back, to be drawn again; the
        // engine renders for this view, which doesn't reach it.
        let _ = run.engine.undo(Instant::now());
        let _ = run.engine.redo(Instant::now());
        run.settle(Instant::now(), Duration::ZERO);
        // Down until the stroke shows: it must be drawn (or on its way).
        canvas_moves_to(&mut run.engine, 2080.0);
        let (_, waiting_in_view) = run.engine.rendering_pending();
        assert_eq!(waiting_in_view, 0, "a stroke in view was left undrawn");
    });
}

/// The eraser takes away a stroke it rubs over (the whole stroke, the
/// default), leaves others alone, and undo brings it back.
#[test]
fn the_eraser_removes_what_it_touches_and_undo_brings_it_back() {
    let mut engine = engine();
    let count = |engine: &Engine| engine.extract_document_content().strokes.len();
    draw_stroke(&mut engine, &[(100.0, 300.0), (400.0, 300.0)]);
    draw_stroke(&mut engine, &[(100.0, 600.0), (400.0, 600.0)]);
    assert_eq!(count(&engine), 2);

    let _ = engine.change_pen_style(PenStyle::Eraser);
    draw_stroke(&mut engine, &[(250.0, 200.0), (250.0, 400.0)]);
    assert_eq!(
        count(&engine),
        1,
        "the crossed stroke is gone, the other stays"
    );

    let _ = engine.undo(Instant::now());
    assert_eq!(count(&engine), 2);
}
