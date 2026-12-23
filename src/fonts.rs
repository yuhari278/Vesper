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
pub use vesper_engine::fonts::{RNOTE_SERIF_DEFAULT, pin_serif, register};

/// The font new text boxes start with.
pub const DEFAULT_FONT: &str = "Noto Sans";

/// The fonts Vesper ships, offered first in the font list.
pub const BUNDLED_FONTS: [&str; 2] = [DEFAULT_FONT, "Noto Serif"];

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
