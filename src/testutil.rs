//! Helpers shared by tests (only compiled for `cargo test`).

use std::time::{Duration, Instant};
use vesper_compose::penevent::{ModifierKey, PenEvent};
use vesper_compose::penpath::Element;
use vesper_engine::Engine;

/// A small but valid PDF with `pages` A4 pages, each with a few text lines.
pub fn tiny_pdf(pages: usize) -> Vec<u8> {
    let mut objects: Vec<String> = Vec::new();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 4 + i * 2)).collect();
    objects.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {pages} >>",
        kids.join(" ")
    ));
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for p in 0..pages {
        let content_id = 5 + p * 2;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        let text: String = (0..5)
            .map(|l| {
                format!(
                    "BT /F1 14 Tf 72 {} Td (Page {} line {}) Tj ET\n",
                    760 - l * 24,
                    p + 1,
                    l + 1
                )
            })
            .collect();
        objects.push(format!(
            "<< /Length {} >>\nstream\n{text}endstream",
            text.len()
        ));
    }
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf += &format!("{} 0 obj\n{obj}\nendobj\n", i + 1);
    }
    let xref = pdf.len();
    pdf += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        pdf += &format!("{o:010} 00000 n \n");
    }
    pdf += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    pdf.into_bytes()
}

/// Wait for an engine result (background work) inside a test.
pub fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
    // Each test gets its own loop: GTK forbids sharing one between threads.
    gtk4::glib::MainContext::new().block_on(f)
}

/// Draw one stroke with the current tool through `points` (note
/// coordinates), with extra points in between, like a real pen.
pub fn draw_stroke(engine: &mut Engine, points: &[(f64, f64)]) {
    draw_stroke_holding(engine, points, &[]);
}

/// [draw_stroke] while holding `keys` (e.g. Alt).
pub fn draw_stroke_holding(engine: &mut Engine, points: &[(f64, f64)], keys: &[ModifierKey]) {
    let start = Instant::now();
    let mut t = 0;
    let mut path = Vec::new();
    for pair in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        for i in 0..20 {
            let f = i as f64 / 20.0;
            path.push((x0 + (x1 - x0) * f, y0 + (y1 - y0) * f));
        }
    }
    path.push(*points.last().unwrap());
    let last = path.len() - 1;
    for (i, (x, y)) in path.into_iter().enumerate() {
        let element = Element::new(na::vector![x, y], 0.5);
        let modifier_keys = keys.iter().copied().collect();
        let event = if i == last {
            PenEvent::Up {
                element,
                modifier_keys,
            }
        } else {
            PenEvent::Down {
                element,
                modifier_keys,
            }
        };
        t += 8;
        let _ = engine.handle_pen_event(event, None, start + Duration::from_millis(t));
    }
}

/// The folder tests use instead of your settings and data folders (see
/// `user_dirs`): `target/test-home`, emptied at the start of each test run.
pub fn home() -> std::path::PathBuf {
    static HOME: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        let dir =
            std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-home"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
    .clone()
}

/// End a test's window like closing it does: saves still being written
/// finish, it no longer remembers its tabs, then it goes.
///
/// Before, a save could still be writing when the test ended and its
/// folder was deleted: the folder stayed (with the note), the shared
/// settings still listed it as an open tab, and a later test's window
/// opened it too. Tests then failed now and then, e.g.
/// "the_tabs_come_back_after_a_restart".
pub fn discard_window(window: &adw::ApplicationWindow, state: &crate::window::State) {
    use gtk4::prelude::*;
    run_until(|| state.notes().iter().all(|note| !note.busy.get()));
    state.close_confirmed.set(true);
    window.destroy();
    let context = gtk4::glib::MainContext::default();
    while context.iteration(false) {}
}

/// Run the app's main loop for `time`, e.g. to give something the chance
/// to happen that must not.
pub fn run_for(time: std::time::Duration) {
    let context = gtk4::glib::MainContext::default();
    let end = std::time::Instant::now() + time;
    while std::time::Instant::now() < end {
        while context.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Run the app's main loop until `done()` (or 30 s pass). Returns `done()`.
/// It returns as soon as `done()`; the long limit is for a busy computer
/// (5 s was too short while other builds ran, and a save then "failed").
pub fn run_until(done: impl Fn() -> bool) -> bool {
    let context = gtk4::glib::MainContext::default();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::time::Instant::now() < end {
        while context.iteration(false) {}
        if done() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    done()
}

/// A note with `strokes` short strokes.
fn note_with_strokes(strokes: usize) -> Engine {
    let mut engine = Engine::default();
    for i in 0..strokes {
        let y = 100.0 + 40.0 * i as f64;
        draw_stroke(&mut engine, &[(100.0, y), (200.0, y), (300.0, y)]);
    }
    engine
}

/// `.vspr` bytes of a note with `strokes` short strokes.
pub fn note_bytes(strokes: usize) -> Vec<u8> {
    crate::notefile::to_bytes(&note_with_strokes(strokes).take_snapshot()).unwrap()
}

/// `.rnote` (Rnote) bytes of a note with `strokes` short strokes.
pub fn rnote_bytes(strokes: usize) -> Vec<u8> {
    block_on(note_with_strokes(strokes).save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap()
}

/// What `engine` shows in a window of `size`, drawn offscreen (on the
/// GPU, like the app): the picture and its RGBA pixels. Run inside
/// `gtk4::test_synced`. Works without a screen being on.
pub fn render(engine: &mut Engine, size: (f64, f64)) -> (gtk4::gdk::Texture, Vec<u8>) {
    use gtk4::{gdk, glib, gsk, prelude::*};
    let mut tasks = engine.take_engine_tasks_rx().unwrap();
    let _ = engine.camera.set_size(na::vector![size.0, size.1]);
    // Strokes are drawn from pictures made in the background: wait for all.
    let _ = engine.clear_rendering();
    let _ = engine.update_rendering_current_viewport();
    while let Ok(Some(task)) = block_on(glib::future_with_timeout(
        Duration::from_millis(500),
        tasks.recv(),
    )) {
        let _ = engine.handle_engine_task(task);
    }
    let snapshot = gtk4::Snapshot::new();
    let bounds = p2d::bounding_volume::Aabb::new(na::point![0.0, 0.0], na::point![size.0, size.1]);
    engine.draw_to_gtk_snapshot(&snapshot, bounds).unwrap();
    let node = snapshot.to_node().unwrap();
    let renderer = gsk::GLRenderer::new();
    renderer
        .realize_for_display(&gdk::Display::default().unwrap())
        .unwrap();
    let viewport = gtk4::graphene::Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
    let texture = renderer.render_texture(node, Some(&viewport));
    renderer.unrealize();
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, _stride) = downloader.download_bytes();
    (texture, bytes.to_vec())
}

/// Pixels that are not white-ish paper: to make sure a render shows
/// something.
pub fn inked(pixels: &[u8]) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] < 200 || p[1] < 200 || p[2] < 200)
        .count()
}

/// An app for a test window (each needs its own name on the session bus).
/// Its window starts with the default tools: one test choosing the Select
/// tool must not make another test's pen draw nothing.
pub fn test_app() -> adw::Application {
    use adw::prelude::*;
    let mut settings = crate::settings::Settings::load();
    settings.tools.clear();
    settings.save();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let _ = adw::init();
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let app = adw::Application::builder()
        .application_id(format!("io.github.yuhari278.Vesper.Test{id}"))
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gtk4::gio::Cancellable::NONE).unwrap();
    app
}

/// The first `T` inside `widget` (itself included).
pub fn find<T: gtk4::prelude::IsA<gtk4::Widget>>(widget: &gtk4::Widget) -> Option<T> {
    use gtk4::prelude::*;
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

/// The button labelled `label` inside `widget`.
pub fn find_button(widget: &gtk4::Widget, label: &str) -> Option<gtk4::Button> {
    use gtk4::prelude::*;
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

/// How many strokes the note file at `path` has.
pub fn strokes_in_file(path: &std::path::Path) -> usize {
    let bytes = std::fs::read(path).unwrap();
    crate::notefile::from_bytes(&bytes)
        .unwrap()
        .stroke_components
        .len()
}
