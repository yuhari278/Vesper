//! Fonts for text boxes (milestone M5).
//!
//! **Why we ship fonts:** a text box stores only a font *name*. If that name
//! means different fonts on different computers (Rnote's default "serif" is
//! DejaVu Serif in one place and Noto Serif in another), lines break
//! differently and the text grows or shrinks. Your handwriting next to it
//! then no longer lines up. So Vesper brings its own fonts (`data/fonts`,
//! Noto Sans and Noto Serif, OFL licence) and new text boxes use them **by
//! name**.

use pangocairo::prelude::*;
use std::collections::BTreeSet;
use std::path::Path;

/// The font new text boxes start with.
pub const DEFAULT_FONT: &str = "Noto Sans";

/// The fonts Vesper ships, offered first in the font list.
pub const BUNDLED_FONTS: [&str; 2] = [DEFAULT_FONT, "Noto Serif"];

/// Make the fonts in `dir` usable by the app (only by the app, nothing is
/// installed). Must run before any text is drawn: each thread reads the
/// font list once, when it first draws text.
pub fn register(dir: &Path) -> bool {
    // fontconfig decides which font files Pango (and so GTK and the engine)
    // can use. It comes with GTK on Linux, and with the MSYS2 GTK on
    // Windows, where main.rs makes Pango use it instead of Windows' own font
    // system. So text is laid out the same way on both.
    #[link(name = "fontconfig")]
    unsafe extern "C" {
        fn FcConfigAppFontAddDir(
            config: *mut std::ffi::c_void,
            dir: *const std::ffi::c_char,
        ) -> std::ffi::c_int;
    }
    // fontconfig takes the folder as bytes: the file system's own on
    // Linux, UTF-8 on Windows.
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        dir.as_os_str().as_bytes()
    };
    #[cfg(not(unix))]
    let Some(bytes) = dir.to_str().map(str::as_bytes) else {
        return false;
    };
    let Ok(dir) = std::ffi::CString::new(bytes) else {
        return false;
    };
    // SAFETY: a null config means "the current configuration", and `dir`
    // is a valid C string that lives for the whole call.
    unsafe { FcConfigAppFontAddDir(std::ptr::null_mut(), dir.as_ptr()) != 0 }
}

/// Rnote's default text font is the generic name "serif", which every
/// computer maps to some font of its own (Noto Serif, DejaVu Serif,
/// Liberation Serif, …). Text then wraps differently and handwriting next to
/// it no longer lines up. Vesper always draws "serif" with one font: the one
/// the notes were written with. Liberation Serif (bundled, Times New Roman
/// sizes) matches the user's Rnote notes.
pub const RNOTE_SERIF_DEFAULT: &str = "Liberation Serif";

/// The choices in Preferences: (label, font; "" = this computer's own).
pub const RNOTE_SERIF_CHOICES: [(&str, &str); 4] = [
    (
        "Liberation Serif (like Times New Roman)",
        "Liberation Serif",
    ),
    ("DejaVu Serif (Rnote Flatpak)", "DejaVu Serif"),
    ("Noto Serif", "Noto Serif"),
    ("This computer's serif font", ""),
];

/// Draw the generic "serif" with `family` ("" = leave it to the computer).
/// Like `register`, before any text is drawn.
pub fn pin_serif(family: &str) -> bool {
    if family.is_empty() {
        return true;
    }
    #[link(name = "fontconfig")]
    unsafe extern "C" {
        fn FcConfigParseAndLoadFromMemory(
            config: *mut std::ffi::c_void,
            buffer: *const std::ffi::c_char,
            complain: std::ffi::c_int,
        ) -> std::ffi::c_int;
        fn FcConfigGetCurrent() -> *mut std::ffi::c_void;
    }
    // A "strong" alias wins over the computer's own (weak) preferences, but
    // not over a font a text box names itself.
    let escaped = family
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let xml = format!(
        "<?xml version=\"1.0\"?><fontconfig><alias binding=\"strong\">\
         <family>serif</family><prefer><family>{escaped}</family></prefer>\
         </alias></fontconfig>"
    );
    let Ok(xml) = std::ffi::CString::new(xml) else {
        return false;
    };
    // SAFETY: unlike most fontconfig functions this one needs a real
    // config (null crashes): the current one, which fontconfig keeps alive.
    // `xml` lives for the whole call.
    unsafe {
        let config = FcConfigGetCurrent();
        !config.is_null() && FcConfigParseAndLoadFromMemory(config, xml.as_ptr(), 1) != 0
    }
}

/// Generic names ("serif", "sans-serif", …) always give *some* font, but
/// a different one per computer.
fn is_generic(family: &str) -> bool {
    matches!(
        family.to_ascii_lowercase().as_str(),
        "serif"
            | "sans"
            | "sans-serif"
            | "monospace"
            | "mono"
            | "cursive"
            | "fantasy"
            | "system-ui"
    )
}

/// The font families the text boxes of a note use.
pub fn used_in(engine: &vesper_engine::Engine) -> Vec<String> {
    use vesper_engine::strokes::Stroke;
    use vesper_engine::strokes::textstroke::TextAttribute;

    let mut families = Vec::new();
    for stroke in engine.extract_document_content().strokes {
        if let Stroke::TextStroke(text) = &*stroke {
            let style = &text.text_style;
            families.push(style.font_family.clone());
            families.extend(style.ranged_text_attributes.iter().filter_map(
                |r| match &r.attribute {
                    TextAttribute::FontFamily(family) => Some(family.clone()),
                    _ => None,
                },
            ));
        }
    }
    families
}

/// The font families from `used` that this computer doesn't have, so a
/// note's text would be drawn with another font. Generic names are left out.
pub fn missing(used: impl IntoIterator<Item = String>) -> Vec<String> {
    let installed: BTreeSet<String> = pangocairo::FontMap::default()
        .list_families()
        .iter()
        .map(|f| f.name().to_lowercase())
        .collect();
    used.into_iter()
        .filter(|f| !f.is_empty() && !is_generic(f) && !installed.contains(&f.to_lowercase()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn register_ours() {
        assert!(register(&crate::data_dir().join("fonts")));
    }

    #[test]
    fn bundled_fonts_are_found() {
        register_ours();
        assert_eq!(
            missing(BUNDLED_FONTS.map(String::from)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn rnote_serif_is_pinned() {
        gtk4::test_synced(|| {
            register_ours();
            assert!(pin_serif(RNOTE_SERIF_DEFAULT));
            let map = pangocairo::FontMap::default();
            let context = map.create_context();
            let font = map
                .load_font(
                    &context,
                    &pangocairo::pango::FontDescription::from_string("serif 12"),
                )
                .unwrap();
            assert_eq!(
                font.describe().family().unwrap().as_str(),
                RNOTE_SERIF_DEFAULT
            );
            // A font a text box names itself still wins.
            let font = map
                .load_font(
                    &context,
                    &pangocairo::pango::FontDescription::from_string("Noto Serif 12"),
                )
                .unwrap();
            assert_eq!(font.describe().family().unwrap().as_str(), "Noto Serif");
        });
    }

    #[test]
    fn missing_fonts_are_reported_once_and_generic_names_are_not() {
        register_ours();
        let used = ["No Such Font", "serif", "No Such Font", "Noto Sans"].map(String::from);
        assert_eq!(missing(used), vec!["No Such Font".to_string()]);
    }

    /// The size of a text in our default font: one long line, and the same
    /// text wrapped at 300 px. If these change, text boxes would no longer
    /// line up with handwriting written next to them. Check which font file
    /// was used before updating the numbers.
    #[test]
    fn text_layout_is_stable() {
        use vesper_compose::shapes::Shapeable;
        use vesper_engine::strokes::TextStroke;
        use vesper_engine::strokes::textstroke::TextStyle;

        register_ours();
        let size = |family: &str, wrap: Option<f64>| {
            let mut style = TextStyle::default();
            style.font_family = family.into();
            style.font_size = 16.0;
            style.set_max_width(wrap);
            let text = "Question 3: A 2.0 kg block slides down a frictionless ramp \
                        of height 1.5 m. Find its speed at the bottom.";
            TextStroke::new(text.into(), na::vector![0.0, 0.0], style)
                .bounds()
                .extents()
        };
        // (DejaVu Sans, a common fallback, would be 824 wide.)
        assert_eq!(size(DEFAULT_FONT, None), na::vector![775.0, 23.0]);
        assert_eq!(size(DEFAULT_FONT, Some(300.0)).y, 69.0);
    }
}
