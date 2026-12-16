//! Vesper: the text lines of imported PDF pages, so the highlighter can snap
//! to them like OneNote's.
//!
//! On import, [page_text_lines] reads where each letter of a page is. The
//! lines are stored on the page's image stroke, as fractions (0..1) of the
//! page's width and height, so they stay right when the page is moved or
//! resized. When a highlight is finished, [snap_rects] decides whether it
//! was drawn over text and, if so, which neat rectangles replace it.

use crate::pens::pensconfig::brushconfig::TextMark;
use crate::store::chrono_comp::StrokeLayer;
use crate::store::{StrokeKey, StrokeStore};
use crate::strokes::{ShapeStroke, Stroke};
use hayro::hayro_interpret::font::Glyph;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, GlyphDrawMode, Image, InterpreterSettings, Paint,
    PathDrawMode, SoftMask, TransformExt, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use kurbo013::{Affine, BezPath, Rect, Shape};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use serde::{Deserialize, Serialize};
use vesper_compose::Style;
use vesper_compose::shapes::{Rectangle, Shape as ComposeShape, Shapeable};
use vesper_compose::style::smooth::SmoothOptions;

/// One line of text on a page. All positions are fractions (0..1) of the
/// page's width (x) and height (y).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLine {
    #[serde(rename = "top")]
    pub top: f32,
    #[serde(rename = "bottom")]
    pub bottom: f32,
    /// Left and right edge of each letter, left to right.
    #[serde(rename = "glyphs")]
    pub glyphs: Vec<[f32; 2]>,
}

/// A letter's box on the page, in PDF points from the top-left corner.
#[derive(Debug, Clone, Copy)]
struct GlyphBox {
    rect: Rect,
    space: bool,
}

/// Collects the letters of a page (a "device" that draws nothing).
#[derive(Default)]
struct GlyphCollector {
    glyphs: Vec<GlyphBox>,
}

impl Device<'_> for GlyphCollector {
    fn set_soft_mask(&mut self, _: Option<SoftMask<'_>>) {}
    fn set_blend_mode(&mut self, _: BlendMode) {}
    fn draw_path(&mut self, _: &BezPath, _: Affine, _: &Paint<'_>, _: &PathDrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: Affine) {}
    fn pop_clip_path(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_glyph(
        &mut self,
        glyph: &Glyph<'_>,
        transform: Affine,
        glyph_transform: Affine,
        _: &Paint<'_>,
        _: &GlyphDrawMode,
    ) {
        let Glyph::Outline(outline) = glyph else {
            return; // Type3 fonts (drawn letters) are rare: skip them.
        };
        let space = match outline.as_unicode() {
            Some(BfString::Char(c)) => c.is_whitespace(),
            Some(BfString::String(s)) => s.chars().all(char::is_whitespace),
            None => false,
        };
        // Glyphs use 1000 units per letter height ("em"). The box is the
        // letter's advance (its slot on the line) from a bit below the
        // baseline (descenders: g, p) to the top of tall letters.
        let advance = outline
            .advance_width()
            .map(f64::from)
            .filter(|a| *a > 0.0)
            .unwrap_or_else(|| outline.outline().bounding_box().x1.max(500.0));
        let em = Rect::new(0.0, -220.0, advance, 880.0);
        let rect = (transform * glyph_transform).transform_rect_bbox(em);
        if rect.is_finite() && rect.area() > 0.0 {
            self.glyphs.push(GlyphBox { rect, space });
        }
    }
}

/// The text lines of a PDF page (empty for scanned pages, which only
/// contain pictures).
pub fn page_text_lines(page: &Page<'_>) -> Vec<TextLine> {
    let (width, height) = page.render_dimensions();
    let (width, height) = (width as f64, height as f64);
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, width, height),
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut collector = GlyphCollector::default();
    interpret_page(page, &mut context, &mut collector);

    group_into_lines(&collector.glyphs)
        .into_iter()
        .map(|line| TextLine {
            top: fraction(line.top, height),
            bottom: fraction(line.bottom, height),
            glyphs: line
                .glyphs
                .iter()
                .map(|&(l, r)| [fraction(l, width), fraction(r, width)])
                .collect(),
        })
        .collect()
}

/// `value / whole`, rounded to 4 decimals (a tenth of a pixel on a page),
/// which keeps the saved note small.
fn fraction(value: f64, whole: f64) -> f32 {
    ((value / whole * 10_000.0).round() / 10_000.0) as f32
}

/// Glyphs come in the order they are written in the PDF, which for normal
/// text is reading order. A letter continues the current line when it sits
/// at the same height and comes right after the previous letter.
fn group_into_lines(glyphs: &[GlyphBox]) -> Vec<PlacedLine> {
    let mut lines: Vec<PlacedLine> = Vec::new();
    let mut current: Option<PlacedLine> = None;
    for g in glyphs {
        let center = (g.rect.y0 + g.rect.y1) / 2.0;
        let continues = current.as_ref().is_some_and(|line| {
            let size = line.bottom - line.top;
            let last_right = line.glyphs.last().map_or(line.right(), |l| l.1);
            (center - line.center()).abs() < size * 0.4
                && g.rect.x0 > line.left() - size * 0.5
                && g.rect.x0 - last_right < size * 3.0
        });
        if !continues {
            lines.extend(current.take().filter(|l| !l.glyphs.is_empty()));
            if g.space {
                continue;
            }
            current = Some(PlacedLine {
                top: g.rect.y0,
                bottom: g.rect.y1,
                glyphs: Vec::new(),
            });
        }
        let line = current.as_mut().expect("a line was just started");
        if !g.space {
            line.top = line.top.min(g.rect.y0);
            line.bottom = line.bottom.max(g.rect.y1);
            line.glyphs.push((g.rect.x0, g.rect.x1));
        }
    }
    lines.extend(current.filter(|l| !l.glyphs.is_empty()));
    lines
}

/// A line of text where it is on the note.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLine {
    pub top: f64,
    pub bottom: f64,
    /// Left and right edge of each letter, left to right.
    pub glyphs: Vec<(f64, f64)>,
}

impl PlacedLine {
    fn left(&self) -> f64 {
        self.glyphs.first().map_or(0.0, |g| g.0)
    }
    fn right(&self) -> f64 {
        self.glyphs.last().map_or(0.0, |g| g.1)
    }
    fn center(&self) -> f64 {
        (self.top + self.bottom) / 2.0
    }
    fn height(&self) -> f64 {
        self.bottom - self.top
    }

    /// Whether a point of the highlight is on this line.
    fn holds(&self, x: f64, y: f64) -> bool {
        let h = self.height();
        y >= self.top - h * 0.3
            && y <= self.bottom + h * 0.3
            && x >= self.left() - h
            && x <= self.right() + h
    }

    /// The rectangle covering the letters from `from` to `to` (x positions).
    /// A letter counts once the range reaches its middle.
    fn cover(&self, from: f64, to: f64) -> Option<Aabb> {
        let picked: Vec<_> = self
            .glyphs
            .iter()
            .filter(|(l, r)| (l + r) / 2.0 >= from && (l + r) / 2.0 <= to)
            .collect();
        let (first, last) = (picked.first()?, picked.last()?);
        Some(Aabb::new(
            na::point![first.0, self.top],
            na::point![last.1, self.bottom],
        ))
    }
}

/// Place the lines stored for an image onto the note. Rotated images are
/// skipped (the highlight stays freehand there).
pub(crate) fn place_lines(lines: &[TextLine], rectangle: &Rectangle) -> Vec<PlacedLine> {
    let m = rectangle.transform.affine.matrix();
    if m[(0, 1)].abs() > 1e-6 || m[(1, 0)].abs() > 1e-6 {
        return Vec::new();
    }
    let half = rectangle.cuboid.half_extents;
    let point = |u: f32, v: f32| {
        rectangle.transform.transform_point(na::point![
            -half.x + u as f64 * 2.0 * half.x,
            -half.y + v as f64 * 2.0 * half.y
        ])
    };
    lines
        .iter()
        .map(|line| {
            let (a, b) = (point(0.0, line.top), point(0.0, line.bottom));
            PlacedLine {
                top: a.y.min(b.y),
                bottom: a.y.max(b.y),
                glyphs: line
                    .glyphs
                    .iter()
                    .map(|&[l, r]| {
                        let (l, r) = (point(l, 0.0).x, point(r, 0.0).x);
                        (l.min(r), l.max(r))
                    })
                    .collect(),
            }
        })
        .collect()
}

/// Where an underline or strike-through goes on a covered piece of text,
/// and how thick it is. Letter boxes run from 0.22 em below the baseline
/// to 0.88 em above it (see `draw_glyph`), 1.1 em in all.
fn text_mark_bar(cover: Aabb, mark: TextMark) -> Aabb {
    let h = cover.maxs.y - cover.mins.y;
    let em = h / 1.1;
    let baseline = cover.maxs.y - 0.22 * em;
    // Just under the letters' foot / through the middle of small letters.
    let middle = match mark {
        TextMark::StrikeThrough => baseline - 0.27 * em,
        _ => baseline + 0.1 * em,
    };
    let half = (0.03 * em).max(0.4);
    Aabb::new(
        na::point![cover.mins.x, middle - half],
        na::point![cover.maxs.x, middle + half],
    )
}

/// Turn the finished highlight `key` into neat rectangles over the PDF
/// text it was drawn on (it stays as drawn when it isn't on text). With
/// [`TextMark::Underline`] or [`TextMark::StrikeThrough`] they become
/// thin solid lines with the ink instead (on top, not blended).
/// Returns the keys of the strokes that changed or were added.
pub(crate) fn snap_highlight(
    store: &mut StrokeStore,
    key: StrokeKey,
    mark: TextMark,
) -> Vec<StrokeKey> {
    let Some(Stroke::BrushStroke(brush)) = store.get_stroke_ref(key) else {
        return Vec::new();
    };
    let Style::Smooth(options) = &brush.style else {
        return Vec::new();
    };
    let color = options.stroke_color;
    let points: Vec<na::Point2<f64>> = brush
        .path
        .clone()
        .into_elements()
        .into_iter()
        .map(|e| e.pos.into())
        .collect();
    let near = brush.bounds().loosened(100.0);
    let lines: Vec<PlacedLine> = store
        .keys_sorted_chrono_intersecting_bounds(near)
        .into_iter()
        .filter_map(|k| match store.get_stroke_ref(k)? {
            Stroke::VectorImage(image) => Some(place_lines(&image.text_lines, &image.rectangle)),
            Stroke::BitmapImage(image) => Some(place_lines(&image.text_lines, &image.rectangle)),
            _ => None,
        })
        .flatten()
        .collect();
    let Some(rects) = snap_rects(&points, &lines) else {
        return Vec::new();
    };

    let rect_stroke = |bounds: Aabb| {
        Stroke::ShapeStroke(ShapeStroke::new(
            ComposeShape::Rectangle(Rectangle::from_p2d_aabb(bounds)),
            Style::Smooth(SmoothOptions {
                stroke_color: None,
                fill_color: color,
                stroke_width: 0.0,
                ..Default::default()
            }),
        ))
    };
    if mark != TextMark::Highlight {
        // A line is ink: the drawn stroke goes, the lines go in the ink
        // layer. Still one undo step (it is recorded after this).
        store.remove_stroke(key);
        return rects
            .into_iter()
            .map(|r| {
                store.insert_stroke(
                    rect_stroke(text_mark_bar(r, mark)),
                    Some(StrokeLayer::UserLayer(0)),
                )
            })
            .collect();
    }
    let mut rects = rects.into_iter();
    let mut keys = vec![key];
    // The highlight itself becomes the first rectangle, so undo still
    // removes it all in one step.
    if let (Some(first), Some(stroke)) = (rects.next(), store.get_stroke_mut(key)) {
        *stroke = rect_stroke(first);
    }
    store.update_geometry_for_stroke(key);
    for bounds in rects {
        keys.push(store.insert_stroke(rect_stroke(bounds), Some(StrokeLayer::Highlighter)));
    }
    keys
}

/// The rectangles a highlight drawn through `points` becomes, or `None`
/// to keep it as drawn: it must start and end on text, and mostly follow
/// text in between.
///
/// On one line it covers the letters it went over. Across several lines it
/// covers like selecting text: from the start to the end of the first line,
/// the whole lines in between, and the last line up to where it ended.
pub fn snap_rects(points: &[na::Point2<f64>], lines: &[PlacedLine]) -> Option<Vec<Aabb>> {
    let line_at = |p: &na::Point2<f64>| {
        lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.holds(p.x, p.y))
            .min_by(|(_, a), (_, b)| {
                (a.center() - p.y)
                    .abs()
                    .total_cmp(&(b.center() - p.y).abs())
            })
            .map(|(i, _)| i)
    };
    let (first, last) = (points.first()?, points.last()?);
    let (mut start, mut end) = (line_at(first)?, line_at(last)?);
    let on_text = points.iter().filter(|p| line_at(p).is_some()).count();
    if (on_text as f64) < points.len() as f64 * 0.6 {
        return None;
    }

    if start == end {
        let xs = points
            .iter()
            .filter(|p| line_at(p) == Some(start))
            .map(|p| p.x);
        let from = xs.clone().fold(f64::INFINITY, f64::min);
        let to = xs.fold(f64::NEG_INFINITY, f64::max);
        let line = &lines[start];
        // A short dab still marks the letter it is on.
        return line
            .cover(from, to)
            .or_else(|| {
                let mid = (from + to) / 2.0;
                let nearest = line.glyphs.iter().min_by(|a, b| {
                    let d = |g: &&(f64, f64)| ((g.0 + g.1) / 2.0 - mid).abs();
                    d(a).total_cmp(&d(b))
                })?;
                line.cover(nearest.0, nearest.1)
            })
            .map(|r| vec![r]);
    }

    // Read top to bottom, whichever way the highlight was drawn.
    let (mut from_x, mut to_x) = (first.x, last.x);
    if lines[start].center() > lines[end].center() {
        std::mem::swap(&mut start, &mut end);
        std::mem::swap(&mut from_x, &mut to_x);
    }
    let (top, bottom) = (&lines[start], &lines[end]);
    // Lines in between: below the first, above the last, and in the same
    // column (overlapping them sideways).
    let left = top.left().min(bottom.left());
    let right = top.right().max(bottom.right());
    let mut rects = vec![top.cover(from_x, f64::INFINITY)];
    let mut middle: Vec<&PlacedLine> = lines
        .iter()
        .filter(|l| {
            l.center() > top.center()
                && l.center() < bottom.center()
                && l.left() < right
                && l.right() > left
        })
        .collect();
    middle.sort_by(|a, b| a.center().total_cmp(&b.center()));
    rects.extend(
        middle
            .iter()
            .map(|l| l.cover(f64::NEG_INFINITY, f64::INFINITY)),
    );
    rects.push(bottom.cover(f64::NEG_INFINITY, to_x));
    let rects: Vec<Aabb> = rects.into_iter().flatten().collect();
    (!rects.is_empty()).then_some(rects)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three lines like a page of text: 20 high, letters 10 wide with a
    /// gap after every 4 letters (words), starting at x = 100.
    fn page() -> Vec<PlacedLine> {
        (0..3)
            .map(|i| {
                let top = 100.0 + i as f64 * 30.0;
                PlacedLine {
                    top,
                    bottom: top + 20.0,
                    glyphs: (0..12)
                        .map(|g| {
                            let x = 100.0 + g as f64 * 10.0 + (g / 4) as f64 * 10.0;
                            (x, x + 10.0)
                        })
                        .collect(),
                }
            })
            .collect()
    }

    fn stroke(from: (f64, f64), to: (f64, f64)) -> Vec<na::Point2<f64>> {
        (0..=20)
            .map(|i| {
                let f = i as f64 / 20.0;
                na::point![from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f]
            })
            .collect()
    }

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Aabb {
        Aabb::new(na::point![x0, y0], na::point![x1, y1])
    }

    #[test]
    fn one_line_covers_whole_letters_it_went_over() {
        // From the middle of letter 2 to inside letter 6 (second word).
        let rects = snap_rects(&stroke((122.0, 112.0), (176.0, 108.0)), &page()).unwrap();
        assert_eq!(rects, vec![rect(120.0, 100.0, 180.0, 120.0)]);
    }

    #[test]
    fn several_lines_cover_like_selecting_text() {
        // Starts in the first line's 2nd word, ends in the third line's
        // first word: the middle line is covered whole.
        let rects = snap_rects(&stroke((160.0, 110.0), (125.0, 170.0)), &page()).unwrap();
        assert_eq!(
            rects,
            vec![
                rect(160.0, 100.0, 240.0, 120.0),
                rect(100.0, 130.0, 240.0, 150.0),
                rect(100.0, 160.0, 130.0, 180.0),
            ]
        );
        // Drawn bottom to top, the result is the same.
        let reverse = snap_rects(&stroke((125.0, 170.0), (160.0, 110.0)), &page()).unwrap();
        assert_eq!(rects, reverse);
    }

    #[test]
    fn a_dab_marks_one_letter() {
        let rects = snap_rects(&[na::point![133.0, 140.0]], &page()).unwrap();
        assert_eq!(rects, vec![rect(130.0, 130.0, 140.0, 150.0)]);
    }

    #[test]
    fn highlights_away_from_text_stay_freehand() {
        // Below all text.
        assert_eq!(
            snap_rects(&stroke((100.0, 300.0), (200.0, 300.0)), &page()),
            None
        );
        // Starts on text but ends far away (e.g. a margin note).
        assert_eq!(
            snap_rects(&stroke((110.0, 110.0), (600.0, 400.0)), &page()),
            None
        );
        // No text at all.
        assert_eq!(
            snap_rects(&stroke((110.0, 110.0), (200.0, 110.0)), &[]),
            None
        );
    }

    #[test]
    fn letters_group_into_lines_and_columns() {
        let glyph = |x: f64, y: f64, space: bool| GlyphBox {
            rect: Rect::new(x, y, x + 10.0, y + 20.0),
            space,
        };
        let glyphs = [
            glyph(100.0, 100.0, false),
            glyph(110.0, 100.0, true),
            glyph(120.0, 101.0, false),
            // next line
            glyph(100.0, 130.0, false),
            // same height but far to the right: another column
            glyph(400.0, 130.0, false),
        ];
        let lines = group_into_lines(&glyphs);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].glyphs, vec![(100.0, 110.0), (120.0, 130.0)]);
        assert_eq!((lines[0].top, lines[0].bottom), (100.0, 121.0));
    }
}
