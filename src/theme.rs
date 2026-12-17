//! The app's look, chosen in Preferences → Look:
//! - light, dark or like the system;
//! - the accent colour (buttons, selections): the system's, one of GNOME's,
//!   or any colour;
//! - a theme file: GTK CSS that changes Vesper's colours (or anything else).
//!   A few come with Vesper (`data/themes`); your own go in the themes
//!   folder (`~/.config/vesper/themes`). A theme file is reloaded as soon
//!   as you save it, so you can edit it while Vesper is open;
//! - dark pages: notes shown dark on screen (only on screen: saving,
//!   exports and printing keep the real colours).

use crate::canvas::InkCanvas;
use crate::settings::{DarkPages, Settings, Theme};
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib, graphene};
use std::cell::RefCell;
use std::path::PathBuf;

/// GNOME's accent colours (as in GNOME Settings): name, colour.
pub const ACCENTS: [(&str, &str); 9] = [
    ("Blue", "#3584e4"),
    ("Teal", "#2190a4"),
    ("Green", "#3a944a"),
    ("Yellow", "#c88800"),
    ("Orange", "#ed5b00"),
    ("Red", "#e62d42"),
    ("Pink", "#d56199"),
    ("Purple", "#9141ac"),
    ("Slate", "#6f8396"),
];

/// Above libadwaita's own style; an accent you pick beats the theme file's.
const THEME_PRIORITY: u32 = gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 10;
const ACCENT_PRIORITY: u32 = gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 20;

thread_local! {
    static BASE: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
    static ACCENT: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
    /// The theme file's style, and the watcher that reloads it.
    static THEME: RefCell<Option<(gtk4::CssProvider, Option<gio::FileMonitor>)>> =
        const { RefCell::new(None) };
}

/// Apply the app's look settings (at start). Each note's canvas gets
/// dark pages when its tab is made (`tabs::add`).
pub fn apply_all(settings: &Settings) {
    install_base_css();
    apply_style(settings.theme);
    apply_accent(settings.accent.as_deref());
    apply_theme_file(&settings.theme_file);
}

/// Light, dark or like the system.
pub fn apply_style(theme: Theme) {
    adw::StyleManager::default().set_color_scheme(match theme {
        Theme::System => adw::ColorScheme::Default,
        Theme::Light => adw::ColorScheme::ForceLight,
        Theme::Dark => adw::ColorScheme::ForceDark,
    });
}

/// Use `accent` (a CSS colour like "#3584e4") for buttons and selections,
/// or the system's accent colour if `None`.
pub fn apply_accent(accent: Option<&str>) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    ACCENT.with(|cell| {
        if let Some(old) = cell.take() {
            gtk4::style_context_remove_provider_for_display(&display, &old);
        }
        let Some(css) = accent.and_then(accent_css) else {
            return;
        };
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(&css);
        gtk4::style_context_add_provider_for_display(&display, &provider, ACCENT_PRIORITY);
        cell.replace(Some(provider));
    });
}

/// The CSS for an accent colour; `None` if `accent` isn't a colour.
fn accent_css(accent: &str) -> Option<String> {
    // Parsed and written back, so only a real colour ends up in the CSS.
    let color = gdk::RGBA::parse(accent).ok()?;
    let light = 0.2126 * color.red() + 0.7152 * color.green() + 0.0722 * color.blue();
    let text = if light > 0.6 { "#000000" } else { "#ffffff" };
    Some(format!(
        ":root {{ --accent-bg-color: {}; --accent-fg-color: {text}; }}",
        color.with_alpha(1.0)
    ))
}

/// A theme file: a `.css` in Vesper's themes or in your themes folder.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeFile {
    /// Its file name without `.css` (what the settings remember).
    pub name: String,
    /// How Preferences shows it ("my-theme" → "My theme").
    pub title: String,
    pub path: PathBuf,
}

/// Your own themes folder.
pub fn themes_folder() -> PathBuf {
    crate::user_dirs(glib::user_config_dir()).join("themes")
}

/// All theme files, by title. Yours replace Vesper's of the same name.
pub fn available() -> Vec<ThemeFile> {
    let mut themes: Vec<ThemeFile> = Vec::new();
    for dir in [crate::data_dir().join("themes"), themes_folder()] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.extension().is_none_or(|e| e != "css") || !path.is_file() {
                continue;
            }
            let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            themes.retain(|t| t.name != name);
            themes.push(ThemeFile {
                title: title(&name),
                name,
                path,
            });
        }
    }
    themes.sort_by_key(|t| t.title.to_lowercase());
    themes
}

/// "my_dark-theme" → "My dark theme".
fn title(name: &str) -> String {
    let words = name.replace(['-', '_'], " ");
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Use the theme file called `name` ("" = none), and reload it whenever it
/// is saved.
pub fn apply_theme_file(name: &str) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    THEME.with(|cell| {
        if let Some((old, monitor)) = cell.take() {
            gtk4::style_context_remove_provider_for_display(&display, &old);
            if let Some(monitor) = monitor {
                monitor.cancel();
            }
        }
        if name.is_empty() {
            return;
        }
        let Some(theme) = available().into_iter().find(|t| t.name == name) else {
            tracing::warn!("theme file {name}.css not found");
            return;
        };
        let provider = gtk4::CssProvider::new();
        provider.connect_parsing_error(|_, section, error| {
            tracing::warn!("theme file, {section}: {error}");
        });
        provider.load_from_path(&theme.path);
        gtk4::style_context_add_provider_for_display(&display, &provider, THEME_PRIORITY);

        let file = gio::File::for_path(&theme.path);
        let monitor = file
            .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
            .ok();
        if let Some(monitor) = &monitor {
            let path = theme.path.clone();
            let provider = provider.downgrade();
            monitor.connect_changed(move |_, _, _, event| {
                if matches!(
                    event,
                    gio::FileMonitorEvent::ChangesDoneHint | gio::FileMonitorEvent::Created
                ) && let Some(provider) = provider.upgrade()
                {
                    provider.load_from_path(&path);
                }
            });
        }
        cell.replace(Some((provider, monitor)));
    });
}

/// Make your themes folder, with a commented example theme to start from
/// the first time. Returns the folder.
pub fn prepare_themes_folder() -> std::io::Result<PathBuf> {
    let dir = themes_folder();
    std::fs::create_dir_all(&dir)?;
    let has_themes = std::fs::read_dir(&dir)?
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x == "css"));
    if !has_themes {
        std::fs::write(dir.join("my-theme.css"), EXAMPLE_THEME)?;
    }
    Ok(dir)
}

const EXAMPLE_THEME: &str = r#"/* Your own Vesper theme.
 *
 * Pick it in Preferences → Look → Theme file ("My theme"). Vesper reloads
 * it every time you save this file, so you can try things out live.
 * Copy this file to make more themes; the file name is the theme's name.
 *
 * It is GTK CSS (https://docs.gtk.org/gtk4/css-overview.html). The easiest
 * way is to change libadwaita's colours, as below
 * (https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/css-variables.html).
 * Remove the "/*" and "*/" around a line to use it.
 */

:root {
  /* --window-bg-color: #f6f5f4; */
  /* --window-fg-color: #2e3436; */
  /* --headerbar-bg-color: #ebebeb; */
  /* --sidebar-bg-color: #ebebeb; */
  /* --popover-bg-color: #ffffff; */
  /* --accent-bg-color: #3584e4; */
}

/* The same for the dark style. */
@media (prefers-color-scheme: dark) {
  :root {
    /* --window-bg-color: #222226; */
    /* --headerbar-bg-color: #2e2e32; */
    /* --accent-bg-color: #78aeed; */
  }
}
"#;

/// Whether pages are shown dark with this setting right now.
pub fn pages_dark(setting: DarkPages) -> bool {
    match setting {
        DarkPages::Off => false,
        DarkPages::On => true,
        DarkPages::WithDarkStyle => adw::StyleManager::default().is_dark(),
    }
}

pub fn apply_dark_pages(canvas: &InkCanvas, setting: DarkPages) {
    canvas.set_dark_pages(pages_dark(setting));
}

/// The colour filter for dark pages (a GTK colour matrix and offset): it
/// turns light into dark and dark into light but keeps the hue, so white
/// paper becomes dark grey, black ink becomes light, and a red pen stays
/// red. (Inverting, then turning the hue half way round.)
pub fn dark_pages_filter() -> (graphene::Matrix, graphene::Vec4) {
    // Turning the hue by 180°, from the CSS `hue-rotate()` filter: row =
    // output red, green, blue; column = input red, green, blue.
    const HUE_180: [[f32; 3]; 3] = [
        [-0.574, 1.430, 0.144],
        [0.426, 0.430, 0.144],
        [0.426, 1.430, -0.856],
    ];
    // White becomes this grey (not black: softer on the eyes).
    const PAPER: f32 = 0.12;
    // out = 1 − (1 − PAPER) · HUE_180 · in. GTK multiplies the colour as a
    // row vector, so each matrix row holds one *input* channel.
    let k = 1.0 - PAPER;
    let mut m = [0.0f32; 16];
    for input in 0..3 {
        for output in 0..3 {
            m[input * 4 + output] = -k * HUE_180[output][input];
        }
    }
    m[15] = 1.0; // alpha unchanged
    (
        graphene::Matrix::from_float(m),
        graphene::Vec4::new(1.0, 1.0, 1.0, 0.0),
    )
}

/// Shapes and colours of the accent swatches in Preferences.
fn install_base_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    BASE.with(|cell| {
        if cell.borrow().is_some() {
            return;
        }
        let mut css = String::from(
            ".accent-swatch { min-width: 24px; min-height: 24px; padding: 0; \
             border-radius: 9999px; box-shadow: inset 0 0 0 1px alpha(black, 0.1); }\n\
             .accent-swatch:checked { outline: 2px solid var(--window-fg-color); \
             outline-offset: 2px; }\n\
             .accent-swatch.system { background: conic-gradient(#3584e4, #3a944a, \
             #c88800, #e62d42, #9141ac, #3584e4); }\n",
        );
        for (name, color) in ACCENTS {
            css += &format!(
                ".accent-swatch.{} {{ background: {color}; }}\n",
                name.to_lowercase()
            );
        }
        css += crate::canvas::SCROLL_BARS_CSS;
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(&css);
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        cell.replace(Some(provider));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_colours_become_safe_css() {
        let css = accent_css("#3584e4").unwrap();
        assert!(css.contains("--accent-bg-color: rgb(53,132,228)"), "{css}");
        assert!(css.contains("--accent-fg-color: #ffffff"));
        // A light accent gets dark text.
        assert!(accent_css("#f6d32d").unwrap().contains("#000000"));
        // Anything that isn't a colour is refused.
        assert_eq!(accent_css("red; } * { color: red"), None);
    }

    #[test]
    fn theme_titles_read_nicely() {
        assert_eq!(title("my-theme"), "My theme");
        assert_eq!(title("nord"), "Nord");
        assert_eq!(title("dark_blue"), "Dark blue");
    }

    #[test]
    fn your_themes_folder_gets_an_example_and_your_themes_are_listed() {
        let dir = prepare_themes_folder().unwrap();
        assert!(dir.join("my-theme.css").is_file());
        // Yours replace Vesper's own of the same name.
        std::fs::write(dir.join("nord.css"), ":root {}").unwrap();
        let themes = available();
        let names: Vec<_> = themes.iter().map(|t| t.name.as_str()).collect();
        for name in ["my-theme", "nord", "sepia", "solarized"] {
            assert!(names.contains(&name), "{names:?}");
        }
        let nord = themes.iter().find(|t| t.name == "nord").unwrap();
        assert!(nord.path.starts_with(&dir));
        std::fs::remove_file(dir.join("nord.css")).unwrap();
        // The bundled themes are valid CSS.
        for theme in available() {
            let css = std::fs::read_to_string(&theme.path).unwrap();
            assert!(css.contains("--window-bg-color") || theme.name == "my-theme");
        }
    }

    /// The filter on a real GPU render: white paper → dark grey, black ink →
    /// light, red stays red, a see-through area stays see-through.
    #[test]
    fn dark_pages_turn_paper_dark_and_keep_colours() {
        use gtk4::{gdk::RGBA, gsk};
        gtk4::test_synced(|| {
            let colors = [
                RGBA::new(1.0, 1.0, 1.0, 1.0),
                RGBA::new(0.0, 0.0, 0.0, 1.0),
                RGBA::new(0.9, 0.1, 0.1, 1.0),
                RGBA::new(0.1, 0.3, 0.9, 1.0),
                RGBA::new(0.0, 0.0, 0.0, 0.0),
            ];
            let snapshot = gtk4::Snapshot::new();
            let (matrix, offset) = dark_pages_filter();
            snapshot.push_color_matrix(&matrix, &offset);
            for (i, color) in colors.iter().enumerate() {
                let rect = graphene::Rect::new(i as f32 * 10.0, 0.0, 10.0, 10.0);
                snapshot.append_color(color, &rect);
            }
            snapshot.pop();
            let node = snapshot.to_node().unwrap();
            let renderer = gsk::GLRenderer::new();
            renderer
                .realize_for_display(&gdk::Display::default().unwrap())
                .unwrap();
            let viewport = graphene::Rect::new(0.0, 0.0, 50.0, 10.0);
            let texture = renderer.render_texture(node, Some(&viewport));
            renderer.unrealize();
            let mut downloader = gdk::TextureDownloader::new(&texture);
            downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
            let (bytes, stride) = downloader.download_bytes();
            let pixel = |i: usize| {
                let at = 5 * stride + (i * 10 + 5) * 4;
                [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
            };
            let [r, g, b, _] = pixel(0);
            assert!(
                r.abs_diff(31) <= 2 && g.abs_diff(31) <= 2 && b.abs_diff(31) <= 2,
                "white → {r},{g},{b}"
            );
            let [r, g, b, _] = pixel(1);
            assert!(r > 245 && g > 245 && b > 245, "black → {r},{g},{b}");
            let [r, g, b, _] = pixel(2);
            assert!(r > g + 60 && r > b + 60, "red → {r},{g},{b}");
            let [r, g, b, _] = pixel(3);
            assert!(b > r + 40 && b > g, "blue → {r},{g},{b}");
            assert_eq!(pixel(4)[3], 0, "see-through stays see-through");
        });
    }
}
