// Imports
use crate::Drawable;
use crate::Svg;
use crate::document::Background;
use crate::strokes::Stroke;
use p2d::bounding_volume::{Aabb, BoundingVolume};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::warn;
use vesper_compose::shapes::Shapeable;

/// Stroke content.
///
/// Used when exporting and pasting/copying/cutting from/into the clipboard.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename = "stroke_content")]
pub struct StrokeContent {
    #[serde(rename = "strokes")]
    pub strokes: Vec<Arc<Stroke>>,
    #[serde(rename = "bounds")]
    pub bounds: Option<Aabb>,
    #[serde(rename = "background")]
    pub background: Option<Background>,
    /// Vesper: `highlighters[i]` is true when `strokes[i]` is a highlight
    /// (drawn with multiply, see `draw_to_cairo`). Empty means "none".
    /// Not written when empty, and ignored by Rnote, so the clipboard
    /// format stays compatible.
    // (The saved name is from when Vesper was called inkpad: notes use it.)
    #[serde(rename = "inkpad_highlighters", skip_serializing_if = "Vec::is_empty")]
    pub highlighters: Vec<bool>,
}

impl StrokeContent {
    pub const MIME_TYPE: &'static str = "application/rnote-stroke-content";
    pub const CLIPBOARD_EXPORT_MARGIN: f64 = 6.0;

    pub fn with_bounds(mut self, bounds: Aabb) -> Self {
        self.bounds = Some(bounds);
        self
    }

    pub fn with_strokes(mut self, strokes: Vec<Arc<Stroke>>) -> Self {
        self.strokes = strokes;
        self
    }

    /// Vesper: see [StrokeContent::highlighters].
    pub fn with_highlighters(mut self, highlighters: Vec<bool>) -> Self {
        self.highlighters = highlighters;
        self
    }

    /// Vesper: whether the stroke at `index` is a highlight.
    pub fn is_highlighter(&self, index: usize) -> bool {
        self.highlighters.get(index).copied().unwrap_or(false)
    }

    pub fn with_background(mut self, background: Background) -> Self {
        self.background = Some(background);
        self
    }

    pub fn bounds(&self) -> Option<Aabb> {
        if self.bounds.is_some() {
            return self.bounds;
        }
        if self.strokes.is_empty() {
            return None;
        }
        Some(
            self.strokes
                .iter()
                .map(|s| s.bounds())
                .fold(Aabb::new_invalid(), |acc, x| acc.merged(&x)),
        )
    }

    pub fn size(&self) -> Option<na::Vector2<f64>> {
        self.bounds().map(|b| b.extents())
    }

    /// Vesper: draw the content straight into a picture. Unlike going
    /// through [Self::gen_svg] this keeps the highlights' multiply blend
    /// (SVG renderers don't support how cairo writes it).
    ///
    /// Returns Ok(None) if there is no content stored.
    pub fn gen_image(
        &self,
        draw_background: bool,
        draw_pattern: bool,
        optimize_printing: bool,
        margin: f64,
        image_scale: f64,
    ) -> anyhow::Result<Option<crate::Image>> {
        let Some(bounds) = self.bounds().map(|b| b.loosened(margin)) else {
            return Ok(None);
        };
        let width = (bounds.extents()[0] * image_scale).round() as i32;
        let height = (bounds.extents()[1] * image_scale).round() as i32;
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
        {
            let cairo_cx = cairo::Context::new(&surface)?;
            cairo_cx.scale(image_scale, image_scale);
            cairo_cx.translate(-bounds.mins[0], -bounds.mins[1]);
            self.draw_to_cairo(
                &cairo_cx,
                draw_background,
                draw_pattern,
                optimize_printing,
                margin,
                image_scale,
            )?;
        }
        Ok(Some(crate::Image::try_from_cairo_surface(surface, bounds)?))
    }

    /// Generate a Svg from the content.
    ///
    /// Moves the bounds to mins: [0.0, 0.0], maxs: extents.
    ///
    /// Returns Ok(None) if there is no content stored.
    pub fn gen_svg(
        &self,
        draw_background: bool,
        draw_pattern: bool,
        optimize_printing: bool,
        margin: f64,
    ) -> anyhow::Result<Option<Svg>> {
        let Some(bounds_loosened) = self.bounds().map(|b| b.loosened(margin)) else {
            return Ok(None);
        };
        let mut svg = Svg::gen_with_cairo(
            |cairo_cx| {
                self.draw_to_cairo(
                    cairo_cx,
                    draw_background,
                    draw_pattern,
                    optimize_printing,
                    margin,
                    1.0,
                )
            },
            bounds_loosened,
        )?;
        // The simplification also moves the bounds to mins: [0.0, 0.0], maxs: extents
        if let Err(e) = svg.simplify() {
            warn!("Simplifying Svg while generating StrokeContent Svg failed, Err: {e:?}");
        };
        Ok(Some(svg))
    }

    pub fn draw_to_cairo(
        &self,
        cairo_cx: &cairo::Context,
        draw_background: bool,
        draw_pattern: bool,
        optimize_printing: bool,
        margin: f64,
        image_scale: f64,
    ) -> anyhow::Result<()> {
        let Some(bounds) = self.bounds() else {
            return Ok(());
        };
        let bounds_loosened = bounds.loosened(margin);

        cairo_cx.save()?;
        cairo_cx.rectangle(
            bounds_loosened.mins[0],
            bounds_loosened.mins[1],
            bounds_loosened.extents()[0],
            bounds_loosened.extents()[1],
        );
        cairo_cx.clip();

        if draw_background && let Some(background) = &self.background {
            background.draw_to_cairo(cairo_cx, bounds_loosened, draw_pattern, optimize_printing)?;
        }

        cairo_cx.restore()?;
        cairo_cx.save()?;
        cairo_cx.rectangle(
            bounds.mins[0],
            bounds.mins[1],
            bounds.extents()[0],
            bounds.extents()[1],
        );
        cairo_cx.clip();

        let image_bounds = self
            .strokes
            .iter()
            .filter_map(|stroke| match stroke.as_ref() {
                Stroke::BitmapImage(image) => Some(image.rectangle.bounds()),
                Stroke::VectorImage(image) => Some(image.rectangle.bounds()),
                _ => None,
            })
            .collect::<Vec<Aabb>>();

        let draw_stroke = |stroke: &Stroke| -> anyhow::Result<()> {
            let stroke_bounds = stroke.bounds();

            if optimize_printing
                && image_bounds
                    .iter()
                    .all(|bounds| !bounds.contains(&stroke_bounds))
            {
                // Using the stroke's bounds instead of hitboxes works for inclusion.
                // If this is changed to intersection, all hitboxes must be checked individually.

                let mut darkest_color_stroke = stroke.clone();
                darkest_color_stroke.set_to_darkest_color();

                darkest_color_stroke.draw_to_cairo(cairo_cx, image_scale)?;
            } else {
                stroke.draw_to_cairo(cairo_cx, image_scale)?;
            }
            Ok(())
        };

        if self.highlighters.iter().any(|&h| h) {
            // Vesper: like on screen, pictures/PDF pages first, then all
            // highlights as one group blended with multiply (text stays
            // readable, overlaps don't get darker), then the ink on top.
            let is_image =
                |s: &Stroke| matches!(s, Stroke::BitmapImage(_) | Stroke::VectorImage(_));
            for (i, stroke) in self.strokes.iter().enumerate() {
                if !self.is_highlighter(i) && is_image(stroke) {
                    draw_stroke(stroke)?;
                }
            }
            cairo_cx.push_group();
            for (i, stroke) in self.strokes.iter().enumerate() {
                if self.is_highlighter(i) {
                    // never darkened for printing: highlights keep their color
                    stroke.draw_to_cairo(cairo_cx, image_scale)?;
                }
            }
            cairo_cx.pop_group_to_source()?;
            if cairo_cx.target().type_() == cairo::SurfaceType::Svg {
                // SVG renderers don't understand cairo's multiply. Fall back
                // to see-through highlights: text stays readable, and
                // overlaps still don't darken (they are one group).
                cairo_cx.paint_with_alpha(0.45)?;
            } else {
                cairo_cx.set_operator(cairo::Operator::Multiply);
                cairo_cx.paint()?;
                cairo_cx.set_operator(cairo::Operator::Over);
            }
            for (i, stroke) in self.strokes.iter().enumerate() {
                if !self.is_highlighter(i) && !is_image(stroke) {
                    draw_stroke(stroke)?;
                }
            }
        } else {
            for stroke in self.strokes.iter() {
                draw_stroke(stroke)?;
            }
        }

        cairo_cx.restore()?;

        Ok(())
    }
}
