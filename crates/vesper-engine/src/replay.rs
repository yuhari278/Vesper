//! Vesper: ink replay. The app steps through a note's strokes in the order
//! they were written and tells the engine, with [`ReplayView`], how far it
//! has got. The engine then only changes what it shows on screen: the note
//! itself, exports and saving are not affected.

use crate::store::chrono_comp::StrokeLayer;
use crate::strokes::Stroke;

/// What the screen shows during ink replay.
#[derive(Debug, Clone, Default)]
pub struct ReplayView {
    /// Highlights and ink whose drawing order (`ChronoComponent::t`) is
    /// below this are shown, later ones hidden. Paper, PDF pages and
    /// pictures always show.
    pub shown_before: u32,
    /// The stroke being written at this moment, already cut to the part
    /// written so far, and its layer. Drawn on top of that layer.
    pub partial: Option<(Stroke, StrokeLayer)>,
}

impl ReplayView {
    /// Whether a stroke at drawing order `t` in `layer` is shown.
    pub fn shows(&self, t: u32, layer: StrokeLayer) -> bool {
        layer < StrokeLayer::Highlighter || t < self.shown_before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backgrounds_always_show_ink_only_when_reached() {
        let view = ReplayView {
            shown_before: 5,
            partial: None,
        };
        assert!(view.shows(9, StrokeLayer::Document));
        assert!(view.shows(9, StrokeLayer::Image));
        assert!(view.shows(4, StrokeLayer::Highlighter));
        assert!(!view.shows(5, StrokeLayer::Highlighter));
        assert!(view.shows(4, StrokeLayer::UserLayer(0)));
        assert!(!view.shows(6, StrokeLayer::UserLayer(0)));
    }
}
