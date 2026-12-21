//! Vesper — a personal pen-first note taking app.
//!
//! How the pieces fit together:
//! - `main.rs`   starts the GTK/libadwaita application and registers keyboard shortcuts.
//! - `window.rs` builds the main window (header bar, tool bar, tabs).
//! - `tabs.rs`   gives every open note its own tab and canvas.
//! - `canvas/`   is the drawing surface. It owns the `Engine`, feeds it pen
//!   input and asks it to draw itself.

// Release builds on Windows open no console window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// Short names for the math crates, the same ones Rnote's code uses.
extern crate nalgebra as na;
extern crate parry2d_f64 as p2d;

mod canvas;
mod debuglog;
mod document;
mod fonts;
mod highlighter;
mod imexport;
mod notefile;
mod pagemanager;
mod pagesettings;
mod pdfpages;
mod preferences;
mod replay;
mod settings;
mod shapes_text;
mod shortcuts;
mod sidebar;
#[cfg(test)]
mod speedtest;
mod tabs;
#[cfg(test)]
mod testutil;
mod theme;
mod tools;
mod versions;
mod window;

use adw::prelude::*;

/// Unique app id (reverse-DNS style), used by the desktop to identify the app.
const APP_ID: &str = "io.github.yuhari278.Vesper";

fn main() -> gtk4::glib::ExitCode {
    // On Windows, let Pango find fonts with fontconfig (like on Linux), not
    // with Windows' own font system: only fontconfig sees our bundled fonts
    // (see fonts.rs), and text then measures the same on both systems.
    #[cfg(windows)]
    if std::env::var_os("PANGOCAIRO_BACKEND").is_none() {
        // SAFETY: the very first thing the program does; no other thread
        // exists yet that could read the environment at the same time.
        unsafe { std::env::set_var("PANGOCAIRO_BACKEND", "fc") };
    }

    // How GTK draws (Preferences → Graphics → Renderer). Automatic uses
    // OpenGL with NVIDIA's driver, where GTK's default (Vulkan) left bits
    // of old text on screen. GSK_RENDERER=… set by you still wins.
    if std::env::var_os("GSK_RENDERER").is_none()
        && let Some(renderer) = settings::Settings::load().renderer.gsk_name()
    {
        // SAFETY: as above, nothing else runs yet.
        unsafe { std::env::set_var("GSK_RENDERER", renderer) };
    }

    // Log messages go to the terminal (RUST_LOG=debug for more), and to a
    // file with Preferences → Troubleshooting → Debug log (debuglog.rs).
    debuglog::init(settings::Settings::load().debug_log);

    // Our text fonts (see fonts.rs). Before anything draws text.
    let fonts = data_dir().join("fonts");
    if !fonts::register(&fonts) {
        tracing::warn!("could not load the fonts in {}", fonts.display());
    }
    let serif = settings::Settings::load().rnote_serif;
    if !fonts::pin_serif(&serif) {
        tracing::warn!("could not set the font for \"serif\" text to {serif}");
    }

    // Normally a second launch just activates the already-open app. In
    // development builds we always start a fresh copy, so `cargo run` shows
    // the newly built code even if an older Vesper window is still open.
    // HANDLES_OPEN: `vesper note.vspr` (or a double-click in the file
    // manager) opens that note; `vesper old.rnote` imports an Rnote note.
    let flags = if cfg!(debug_assertions) {
        gtk4::gio::ApplicationFlags::NON_UNIQUE | gtk4::gio::ApplicationFlags::HANDLES_OPEN
    } else {
        gtk4::gio::ApplicationFlags::HANDLES_OPEN
    };
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();

    // Keyboard shortcuts are given in window.rs (see shortcuts.rs).

    // Our icons (tool icons copied from Rnote) live in data/icons.
    app.connect_startup(|_| {
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::IconTheme::for_display(&display).add_search_path(data_dir().join("icons"));
        }
        // The app icon (data/icons/hicolor/scalable/apps) for all windows.
        gtk4::Window::set_default_icon_name(APP_ID);
    });

    // "activate" runs when the app starts (or is launched again).
    // "open" runs instead when files are given: one window per file.
    // "open" runs instead when files are given. Vesper has one window:
    // the files open as tabs in it.
    app.connect_open(|app, files, _| {
        let paths: Vec<_> = files.iter().filter_map(|f| f.path()).collect();
        match app.active_window() {
            Some(window) => {
                for path in &paths {
                    let path = path.to_string_lossy().to_variant();
                    let _ = WidgetExt::activate_action(&window, "win.open-file", Some(&path));
                }
                window.present();
            }
            None => show_window(app, paths),
        }
    });
    app.connect_activate(|app| match app.active_window() {
        Some(window) => window.present(),
        None => show_window(app, Vec::new()),
    });

    app.run()
}

fn show_window(app: &adw::Application, files: Vec<std::path::PathBuf>) {
    let window = window::build(app, files);
    window.present();
    debuglog::describe_window(window.upcast_ref());
    #[cfg(debug_assertions)]
    debug_screenshot::schedule(app, &window);
}

/// Vesper's folder inside `base` (the system's folder for settings or for
/// app data). `VESPER_HOME=/some/folder` puts everything there instead:
/// used by tests, and for a portable copy (e.g. on a USB stick).
/// Vesper was called inkpad before: an `inkpad` folder is moved over once.
pub fn user_dirs(base: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(test)]
    {
        // Tests never touch your real settings and versions.
        let _ = base;
        return testutil::home();
    }
    #[allow(unreachable_code)]
    match std::env::var_os("VESPER_HOME") {
        Some(home) if !home.is_empty() => std::path::PathBuf::from(home),
        _ => {
            let dir = base.join("vesper");
            let old = base.join("inkpad");
            if !dir.exists() && old.is_dir() {
                match std::fs::rename(&old, &dir) {
                    Ok(()) => tracing::info!("moved {} to {}", old.display(), dir.display()),
                    Err(e) => tracing::warn!("cannot move {}: {e}", old.display()),
                }
            }
            dir
        }
    }
}

/// Folder with our app data (icons, ...). Uses `data/` next to the program
/// when installed, otherwise the `data/` folder of the source tree (`cargo run`).
pub fn data_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("data")))
        .filter(|dir| dir.is_dir())
    {
        return dir;
    }
    std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data"))
}

/// Developer tool (debug builds only): `VESPER_SCREENSHOT=out.png cargo run`
/// saves a picture of the window after 2 seconds and quits. Optional:
/// `VESPER_SCREENSHOT_SIZE=1200x800` sets the window size first,
/// `VESPER_SCREENSHOT_TOOL=select` picks a tool,
/// `VESPER_SCREENSHOT_IMPORT=file.pdf` imports a file,
/// `VESPER_SCREENSHOT_ACTION=preferences` runs a window action,
/// `VESPER_SCREENSHOT_SCROLL=2000` scrolls down that many pixels.
#[cfg(debug_assertions)]
mod debug_screenshot {
    use adw::prelude::*;
    use gtk4::{glib, graphene};

    pub fn schedule(app: &adw::Application, window: &adw::ApplicationWindow) {
        let Ok(path) = std::env::var("VESPER_SCREENSHOT") else {
            return;
        };
        if let Some((w, h)) = std::env::var("VESPER_SCREENSHOT_SIZE")
            .ok()
            .and_then(|s| {
                s.split_once('x')
                    .map(|(w, h)| (w.parse().ok(), h.parse().ok()))
            })
            .and_then(|(w, h)| w.zip(h))
        {
            window.set_default_size(w, h);
        }
        // Optional: VESPER_SCREENSHOT_TOOL=select picks a tool first.
        // Optional: VESPER_SCREENSHOT_IMPORT=file.pdf imports a file first.
        if let Ok(file) = std::env::var("VESPER_SCREENSHOT_IMPORT") {
            let _ =
                WidgetExt::activate_action(window, "win.debug-import", Some(&file.to_variant()));
        }
        if let Ok(tool) = std::env::var("VESPER_SCREENSHOT_TOOL") {
            let _ = WidgetExt::activate_action(window, "win.tool", Some(&tool.to_variant()));
        }
        // Optional: VESPER_SCREENSHOT_ACTION=preferences runs a window action.
        if let Ok(action) = std::env::var("VESPER_SCREENSHOT_ACTION") {
            let window = window.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                let _ = WidgetExt::activate_action(&window, &format!("win.{action}"), None);
            });
        }
        // Optional: VESPER_SCREENSHOT_SCROLL=2000 scrolls down that far.
        if let Some(dy) = std::env::var("VESPER_SCREENSHOT_SCROLL")
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
        {
            let window = window.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
                let _ =
                    WidgetExt::activate_action(&window, "win.debug-scroll", Some(&dy.to_variant()));
            });
        }
        let (app, window) = (app.clone(), window.clone());
        glib::timeout_add_seconds_local_once(2, move || {
            if let Err(e) = save_png(&window, &path) {
                eprintln!("screenshot failed: {e}");
            }
            app.quit();
        });
    }

    fn save_png(window: &adw::ApplicationWindow, path: &str) -> Result<(), String> {
        // The window's own child also holds open dialogs (Preferences).
        let content = window.first_child().ok_or("window has no content")?;
        let (w, h) = (content.width(), content.height());
        let snapshot = gtk4::Snapshot::new();
        // The window paints its own background; the content is transparent.
        let bg = if adw::StyleManager::default().is_dark() {
            gtk4::gdk::RGBA::new(0.13, 0.13, 0.15, 1.0)
        } else {
            gtk4::gdk::RGBA::new(0.98, 0.98, 0.98, 1.0)
        };
        snapshot.append_color(&bg, &graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
        gtk4::WidgetPaintable::new(Some(&content)).snapshot(&snapshot, w as f64, h as f64);
        let node = snapshot.to_node().ok_or("nothing was drawn")?;
        let renderer = window.renderer().ok_or("no renderer")?;
        let viewport = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
        let texture = renderer.render_texture(node, Some(&viewport));
        texture.save_to_png(path).map_err(|e| e.to_string())
    }
}
