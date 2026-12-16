//! App settings that survive restarts, stored as JSON in
//! `~/.config/vesper/settings.json` (Linux) or `%LOCALAPPDATA%\vesper\` (Windows).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use vesper_engine::document::DocumentConfig;

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)] // missing fields (e.g. from older versions) get default values
pub struct Settings {
    /// Folder shown in the sidebar, where notes are saved by default.
    pub notes_folder: Option<PathBuf>,
    /// Recently opened/saved notes, newest first.
    pub recent_files: Vec<PathBuf>,
    /// The notes that had a tab when Vesper closed, in tab order …
    pub open_tabs: Vec<PathBuf>,
    /// … and which of them was shown.
    pub active_tab: usize,
    /// Page settings (layout, size, background) for new notes: the last
    /// page settings you chose.
    pub new_document: DocumentConfig,
    /// The tool bar's choices: tool, colors, widths, pen settings, … (see
    /// `tools::Choices`).
    pub tools: BTreeMap<String, String>,
    /// Light or dark look.
    pub theme: Theme,
    /// Accent colour (a CSS colour like "#3584e4"); none = the system's.
    pub accent: Option<String>,
    /// The theme file in use, by name ("" = none); see `theme.rs`.
    pub theme_file: String,
    /// Show pages dark on screen.
    pub dark_pages: DarkPages,
    /// The pen's pointer over the page.
    pub pen_pointer: PenPointer,
    /// When the highlighter snaps to PDF text.
    pub highlight_snap: HighlightSnap,
    /// How GTK draws the window (applies at the next start).
    pub renderer: Renderer,
    /// Write problems and details to a log file (see `debuglog.rs`).
    pub debug_log: bool,
    /// A finger on a touch screen draws (`false`: it scrolls and zooms).
    pub touch_draws: bool,
    /// How far the mouse wheel and touchpad scroll.
    pub scroll_speed: ScrollSpeed,
    /// Save notes that have a file automatically …
    pub autosave: bool,
    /// … this many seconds after a change.
    pub autosave_secs: u32,
    /// The font for Rnote's generic "serif" text ("" = the computer's own),
    /// see `fonts::RNOTE_SERIF_DEFAULT`.
    pub rnote_serif: String,
    /// Your keyboard shortcuts, where they differ from the defaults:
    /// action name → keys (see `shortcuts.rs`).
    pub shortcuts: BTreeMap<String, Vec<String>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notes_folder: None,
            recent_files: Vec::new(),
            open_tabs: Vec::new(),
            active_tab: 0,
            new_document: DocumentConfig::default(),
            tools: BTreeMap::new(),
            theme: Theme::System,
            accent: None,
            theme_file: String::new(),
            dark_pages: DarkPages::Off,
            pen_pointer: PenPointer::Dot,
            highlight_snap: HighlightSnap::Automatic,
            renderer: Renderer::Automatic,
            debug_log: false,
            touch_draws: false,
            scroll_speed: ScrollSpeed::Normal,
            autosave: true,
            autosave_secs: 30,
            shortcuts: BTreeMap::new(),
            rnote_serif: crate::fonts::RNOTE_SERIF_DEFAULT.to_string(),
        }
    }
}

/// Light or dark look.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Like the rest of the computer.
    #[default]
    System,
    Light,
    Dark,
}

/// Show notes with dark pages (on screen only).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DarkPages {
    #[default]
    Off,
    On,
    /// When the app looks dark.
    WithDarkStyle,
}

/// How GTK draws the window: its `GSK_RENDERER`. Chosen before GTK
/// starts, so a change applies when Vesper starts again. Starting Vesper
/// with `GSK_RENDERER=…` set still wins.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Renderer {
    /// OpenGL with NVIDIA's own driver on Linux (GTK's Vulkan renderer left
    /// bits of old text on screen there); otherwise GTK's choice.
    #[default]
    Automatic,
    OpenGl,
    Vulkan,
    /// Drawn by the processor, without the graphics card (slow; for
    /// trouble with the graphics driver).
    Software,
}

impl Renderer {
    /// The `GSK_RENDERER` value, or `None` for GTK's own choice.
    pub fn gsk_name(self) -> Option<&'static str> {
        match self {
            Renderer::Automatic => nvidia_driver().then_some("gl"),
            Renderer::OpenGl => Some("gl"),
            Renderer::Vulkan => Some("vulkan"),
            Renderer::Software => Some("cairo"),
        }
    }
}

/// Whether NVIDIA's own (not the open Nouveau) driver is loaded.
fn nvidia_driver() -> bool {
    cfg!(target_os = "linux") && std::path::Path::new("/proc/driver/nvidia/version").exists()
}

/// When the highlighter (also underline, strike-through) snaps to PDF text.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightSnap {
    /// Over text it snaps; hold Alt to draw freely.
    #[default]
    Automatic,
    /// Free unless Shift is held (Shift also draws it straight).
    WithShift,
}

impl HighlightSnap {
    pub fn engine(self) -> vesper_engine::pens::pensconfig::brushconfig::TextSnap {
        use vesper_engine::pens::pensconfig::brushconfig::TextSnap;
        match self {
            HighlightSnap::Automatic => TextSnap::Automatic,
            HighlightSnap::WithShift => TextSnap::WithShift,
        }
    }
}

/// How far the mouse wheel and touchpad scroll.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollSpeed {
    Slow,
    /// One wheel click: 120 pixels.
    #[default]
    Normal,
    Fast,
    VeryFast,
}

impl ScrollSpeed {
    /// Times the normal distance.
    pub fn factor(self) -> f64 {
        match self {
            ScrollSpeed::Slow => 0.5,
            ScrollSpeed::Normal => 1.0,
            ScrollSpeed::Fast => 2.0,
            ScrollSpeed::VeryFast => 3.0,
        }
    }
}

/// What the pen (stylus) shows over the page with the pen, highlighter
/// and shapes tools (see `canvas/pointer.rs`). The mouse keeps the normal
/// pointers.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PenPointer {
    /// A small dark dot in a light ring.
    #[default]
    Dot,
    /// A small thin cross.
    Crosshair,
    /// A dot in the pen's colour, as wide as its line.
    PenDot,
    /// Nothing: the ink shows where you write.
    Hidden,
    /// The normal arrow (the large crosshair while writing).
    Arrow,
}

impl Settings {
    const MAX_RECENT: usize = 10;

    /// Where the settings file lives.
    pub fn default_path() -> PathBuf {
        crate::user_dirs(gtk4::glib::user_config_dir()).join("settings.json")
    }

    /// Load settings; on any problem (no file yet, broken file) use defaults.
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Save settings. Writes a temporary file first and then renames it, so
    /// a crash while saving can never leave a half-written settings file.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)
    }

    pub fn load() -> Self {
        Self::load_from(&Self::default_path())
    }

    pub fn save(&self) {
        if let Err(e) = self.save_to(&Self::default_path()) {
            tracing::warn!("could not save settings: {e}");
        }
    }

    /// Put `file` at the top of the recent list (no duplicates, max 10).
    pub fn add_recent(&mut self, file: &Path) {
        self.recent_files.retain(|f| f != file);
        self.recent_files.insert(0, file.to_path_buf());
        self.recent_files.truncate(Self::MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vesper_engine::document::Layout;

    #[test]
    fn the_renderer_choice_becomes_gsk_renderer() {
        assert_eq!(Renderer::OpenGl.gsk_name(), Some("gl"));
        assert_eq!(Renderer::Vulkan.gsk_name(), Some("vulkan"));
        assert_eq!(Renderer::Software.gsk_name(), Some("cairo"));
        // Automatic: OpenGL only with NVIDIA's driver.
        assert_eq!(Renderer::Automatic.gsk_name().is_some(), nvidia_driver());
        // Stored by name; older settings files without it use Automatic.
        let json = serde_json::to_string(&Settings {
            renderer: Renderer::Vulkan,
            ..Default::default()
        })
        .unwrap();
        assert!(json.contains("\"renderer\":\"vulkan\""), "{json}");
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.renderer, Renderer::Automatic);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/settings.json");

        let mut settings = Settings {
            notes_folder: Some("/home/me/Notes".into()),
            ..Default::default()
        };
        settings.add_recent(Path::new("/a.vspr"));
        settings.new_document.layout = Layout::FixedSize;
        settings.save_to(&path).unwrap();

        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.notes_folder, settings.notes_folder);
        assert_eq!(loaded.recent_files, settings.recent_files);
        assert_eq!(loaded.new_document.layout, Layout::FixedSize);
    }

    /// Settings files from older Vesper versions lack the newer fields:
    /// those get their defaults (not zero / off).
    #[test]
    fn old_settings_files_get_the_new_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{ "notes_folder": "/home/me/Notes" }"#).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.notes_folder, Some("/home/me/Notes".into()));
        assert!(loaded.autosave);
        assert_eq!(loaded.autosave_secs, 30);
        assert_eq!(loaded.theme, Theme::System);
        assert!(loaded.tools.is_empty());
        assert_eq!(loaded.rnote_serif, "Liberation Serif");
    }

    #[test]
    fn missing_or_broken_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert!(Settings::load_from(&path).recent_files.is_empty());
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Settings::load_from(&path).notes_folder.is_none());
    }

    #[test]
    fn recent_list_is_deduplicated_and_limited() {
        let mut settings = Settings::default();
        for i in 0..15 {
            settings.add_recent(Path::new(&format!("/{i}.vspr")));
        }
        settings.add_recent(Path::new("/7.vspr"));
        assert_eq!(settings.recent_files.len(), Settings::MAX_RECENT);
        assert_eq!(settings.recent_files[0], Path::new("/7.vspr"));
        assert_eq!(
            settings
                .recent_files
                .iter()
                .filter(|f| f.ends_with("7.vspr"))
                .count(),
            1
        );
    }
}
