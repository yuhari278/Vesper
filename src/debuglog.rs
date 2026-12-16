//! Debug log (Preferences → Troubleshooting): with it on, Vesper writes
//! everything that goes wrong or looks odd to a file, to find problems
//! later. Off, nothing is written; the terminal shows warnings as always.
//!
//! What the file gets:
//! - errors, warnings and details (info, debug) from Vesper and its engine;
//! - GTK's and GLib's warnings and criticals;
//! - crashes (Rust panics), with where they happened;
//! - frames that took long to draw;
//! - when it was turned on: Vesper's version, the system, GTK, the renderer.
//!
//! The file is `vesper.log` in the log folder (`log_folder`). Past 5 MB it
//! is renamed `vesper.old.log` and a new one is started.

use gtk4::glib;
use gtk4::prelude::*;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};
use tracing::Level;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::prelude::*;

/// A log file past this size is set aside when the log is turned on.
const MAX_SIZE: u64 = 5 * 1024 * 1024;

static ENABLED: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<File>> = Mutex::new(None);
static INIT: Once = Once::new();

/// Where the log files are.
pub fn log_folder() -> PathBuf {
    crate::user_dirs(glib::user_data_dir()).join("logs")
}

/// The log file.
pub fn log_file() -> PathBuf {
    log_folder().join("vesper.log")
}

/// Set up logging (once, at start): the terminal as before, and the file
/// when `enabled`.
pub fn init(enabled: bool) {
    INIT.call_once(|| {
        let terminal = tracing_subscriber::fmt::layer().with_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,vesper=info".into()),
        );
        let file = tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_timer(LocalTime)
            .with_writer(LogFile)
            .with_filter(tracing_subscriber::filter::filter_fn(|meta| {
                ENABLED.load(Ordering::Relaxed)
                    && (*meta.level() <= Level::WARN
                        || (meta.target().starts_with("vesper") && *meta.level() <= Level::DEBUG))
            }));
        // Another logger set up already (tests): leave it.
        let _ = tracing_subscriber::registry()
            .with(terminal)
            .with(file)
            .try_init();
        catch_glib_messages();
        catch_panics();
    });
    set_enabled(enabled, None);
}

/// Turn the log file on or off. `window`, if given, is described in the
/// header (its renderer).
pub fn set_enabled(enabled: bool, window: Option<&gtk4::Window>) {
    if enabled == ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if enabled {
        match open() {
            Ok(file) => {
                *FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
                ENABLED.store(true, Ordering::Relaxed);
                tracing::info!("debug log on. {}", describe(window));
            }
            Err(e) => tracing::warn!("cannot open the debug log {}: {e}", log_file().display()),
        }
    } else {
        tracing::info!("debug log off");
        ENABLED.store(false, Ordering::Relaxed);
        FILE.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

/// Whether the log file is on.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Note the window's renderer, once it is shown (if the log is on).
pub fn describe_window(window: &gtk4::Window) {
    let window = window.clone();
    glib::idle_add_local_once(move || {
        if enabled() {
            tracing::info!("window shown. {}", describe(Some(&window)));
        }
    });
}

/// The log file, appended to; a big one is set aside first.
fn open() -> std::io::Result<File> {
    let folder = log_folder();
    std::fs::create_dir_all(&folder)?;
    let path = log_file();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = std::fs::rename(&path, folder.join("vesper.old.log"));
    }
    File::options().create(true).append(true).open(path)
}

/// Vesper's version, the system, GTK and (with a window) the renderer.
fn describe(window: Option<&gtk4::Window>) -> String {
    let mut text = format!(
        "Vesper {} on {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    // GTK and libadwaita can be asked only once GTK has started (the
    // window's own line has them when the log is on at start).
    if gtk4::is_initialized_main_thread() {
        text += &format!(
            ", GTK {}.{}.{}, libadwaita {}.{}",
            gtk4::major_version(),
            gtk4::minor_version(),
            gtk4::micro_version(),
            adw::major_version(),
            adw::minor_version(),
        );
    }
    if let Some(renderer) = window.and_then(|w| w.renderer()) {
        text += &format!(", renderer {}", renderer.type_().name());
    }
    if let Some(display) = gtk4::is_initialized_main_thread()
        .then(gtk4::gdk::Display::default)
        .flatten()
    {
        text += &format!(", display {}", display.type_().name());
    }
    if let Some(chosen) = std::env::var_os("GSK_RENDERER") {
        text += &format!(", GSK_RENDERER={}", chosen.to_string_lossy());
    }
    text
}

/// GTK's and GLib's messages also go to the log (and to the terminal as
/// before).
fn catch_glib_messages() {
    glib::log_set_writer_func(|level, fields| {
        if ENABLED.load(Ordering::Relaxed)
            && matches!(
                level,
                glib::LogLevel::Error | glib::LogLevel::Critical | glib::LogLevel::Warning
            )
        {
            let field = |key: &str| {
                fields
                    .iter()
                    .find(|f| f.key() == key)
                    .and_then(|f| f.value_str())
                    .unwrap_or("")
                    .to_owned()
            };
            let (domain, message) = (field("GLIB_DOMAIN"), field("MESSAGE"));
            // GTK says this on some screens all the time; it means nothing.
            if !message.contains("gdk_frame_timings_presented") {
                match level {
                    glib::LogLevel::Warning => {
                        tracing::warn!(target: "vesper::gtk", "{domain}: {message}")
                    }
                    _ => tracing::error!(target: "vesper::gtk", "{domain}: {message}"),
                }
            }
        }
        glib::log_writer_default(level, fields)
    });
}

/// A crash is logged, with where it happened, before the usual message.
fn catch_panics() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if ENABLED.load(Ordering::Relaxed) {
            let backtrace = std::backtrace::Backtrace::force_capture();
            tracing::error!("crash: {info}\n{backtrace}");
        }
        usual(info);
    }));
}

/// Times in the file are your computer's own time (not UTC), so they match
/// the clock when you saw a problem.
struct LocalTime;

impl tracing_subscriber::fmt::time::FormatTime for LocalTime {
    fn format_time(&self, w: &mut tracing_subscriber::fmt::format::Writer<'_>) -> std::fmt::Result {
        let now = glib::DateTime::now_local()
            .and_then(|now| now.format("%Y-%m-%d %H:%M:%S.%f"))
            .map(|text| text.to_string())
            .unwrap_or_default();
        write!(w, "{now}")
    }
}

/// Writes to the log file when it is open.
struct LogFile;

impl Write for LogFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            file.write_all(buf)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(file) = FILE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogFile {
    type Writer = LogFile;
    fn make_writer(&'a self) -> LogFile {
        LogFile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Turning the log on writes Vesper's and GTK's messages to the file,
    /// and turning it off stops that.
    #[test]
    fn the_debug_log_writes_problems_to_the_file_while_on() {
        gtk4::test_synced(|| {
            init(false);
            let read = || std::fs::read_to_string(log_file()).unwrap_or_default();

            set_enabled(true, None);
            tracing::warn!("odd thing 4711");
            tracing::debug!("detail 4712");
            glib::g_warning!("Gtk", "gtk complaint 4713");
            let text = read();
            assert!(text.contains("debug log on. Vesper"), "{text}");
            assert!(text.contains("odd thing 4711"));
            assert!(text.contains("detail 4712"));
            assert!(text.contains("Gtk: gtk complaint 4713"));

            set_enabled(false, None);
            tracing::warn!("after 4714");
            assert!(!read().contains("after 4714"));
        });
    }

    /// A log past 5 MB is set aside as `vesper.old.log` and a new one is
    /// started, so the log can't fill the disk.
    #[test]
    fn a_big_log_is_set_aside() {
        // On the GTK test thread, like the other log test (same file).
        gtk4::test_synced(|| {
            let old = log_folder().join("vesper.old.log");
            std::fs::create_dir_all(log_folder()).unwrap();
            std::fs::write(log_file(), vec![b'x'; MAX_SIZE as usize + 1]).unwrap();
            drop(open().unwrap());
            assert_eq!(std::fs::metadata(&old).unwrap().len(), MAX_SIZE + 1);
            assert_eq!(std::fs::metadata(log_file()).unwrap().len(), 0);
            // A small log just goes on.
            std::fs::write(log_file(), "small").unwrap();
            drop(open().unwrap());
            assert_eq!(std::fs::read_to_string(log_file()).unwrap(), "small");
            let _ = std::fs::remove_file(old);
        });
    }
}
