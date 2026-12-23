//! Vesper: drawing the view with cairo alone, without GTK. For the Android
//! app, which shows the note as one picture (see `crates/vesper-android`).
//!
//! It draws the same things in the same order as
//! [`Engine::draw_to_gtk_snapshot`]: paper, PDF pages and pictures, all
//! highlights as one group blended with *multiply*, the ink, then what the
//! current pen shows (the end of the line being written, the eraser).
//!
//! Strokes come from the pictures the engine keeps for each of them. One
//! that has none yet is drawn directly, so nothing is ever missing.

use super::{Engine, EngineView};
use crate::drawable::{Drawable, DrawableOnDoc};
use crate::pens::PenStyle;
use crate::pens::pensconfig::brushconfig::BrushStyle;
use crate::store::chrono_comp::StrokeLayer;
use crate::{Image, engine_view};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use vesper_compose::ext::AabbExt;
use vesper_compose::shapes::Shapeable;
use vesper_compose::{Color, SplitOrder};

/// Around the pages.
const DESK: Color = Color {
    r: 0.85,
    g: 0.85,
    b: 0.86,
    a: 1.0,
};

// The Android app uses the engine from more than one thread (one at a time).
// With GTK it can't move between threads: GTK's drawing objects can't.
#[cfg(not(feature = "ui"))]
const _: () = {
    const fn can_move_between_threads<T: Send>() {}
    can_move_between_threads::<Engine>()
};

impl Engine {
    /// Draw the part `region` (in pixels of the view) of what the camera
    /// sees. `cx` must be the view's picture, with (0, 0) at its top left.
    pub fn draw_to_cairo(&self, cx: &cairo::Context, region: Aabb) -> anyhow::Result<()> {
        let region = region.clamp(
            None,
            Some(Aabb::new(na::point![0.0, 0.0], self.camera.size().into())),
        );
        if region.assert_valid().is_err() || region.volume() <= 0.0 {
            return Ok(());
        }
        // The same region on the note.
        let seen = self.camera.transform_inv_bounds(region);

        cx.save()?;
        clip(cx, region);
        set_color(cx, DESK);
        cx.paint()?;

        let zoom = self.camera.total_zoom();
        let offset = self.camera.offset();
        cx.translate(-offset[0], -offset[1]);
        cx.scale(zoom, zoom);

        self.draw_paper(cx, seen)?;

        // Strokes stay on the paper.
        cx.save()?;
        clip(cx, self.document.bounds());
        // Look in the whole view, not only in `seen`: the search tree learns
        // a stroke's size when it is finished, so the one being written is
        // still a dot there. `draw_keys_to_cairo` skips what isn't in `seen`.
        let keys = self
            .store
            .stroke_keys_as_rendered_intersecting_bounds(self.camera.viewport());
        let (mut below, mut highlights, mut ink) = (vec![], vec![], vec![]);
        for key in keys {
            match self.store.layer_of(key) {
                Some(l) if l < StrokeLayer::Highlighter => below.push(key),
                Some(StrokeLayer::Highlighter) => highlights.push(key),
                _ => ink.push(key),
            }
        }
        let image_scale = self.camera.image_scale();
        let highlighting = self.highlighter_pen_active();

        self.store
            .draw_keys_to_cairo(&below, cx, seen, image_scale)?;
        if highlighting || !highlights.is_empty() {
            cx.push_group();
            self.store
                .draw_keys_to_cairo(&highlights, cx, seen, image_scale)?;
            if highlighting {
                self.penholder
                    .draw_on_doc_to_cairo(cx, &engine_view!(self))?;
            }
            cx.pop_group_to_source()?;
            cx.set_operator(cairo::Operator::Multiply);
            cx.paint()?;
            cx.set_operator(cairo::Operator::Over);
        }
        self.store.draw_keys_to_cairo(&ink, cx, seen, image_scale)?;
        cx.restore()?;

        if !highlighting {
            self.penholder
                .draw_on_doc_to_cairo(cx, &engine_view!(self))?;
        }
        cx.restore()?;
        Ok(())
    }

    /// What the current pen draws on top of the note right now, in pixels
    /// of the view: the part to draw again while writing.
    pub fn pen_bounds_on_view(&self) -> Option<Aabb> {
        let view: EngineView = engine_view!(self);
        self.penholder
            .bounds_on_doc(&view)
            .map(|bounds| self.camera.transform_bounds(bounds))
    }

    /// Paper color, its lines or dots, and the page edges.
    fn draw_paper(&self, cx: &cairo::Context, seen: Aabb) -> anyhow::Result<()> {
        let paper = self.document.bounds();
        if !paper.intersects(&seen) {
            return Ok(());
        }
        let config = &self.document.config;
        cx.save()?;
        rectangle(cx, paper);
        set_color(cx, config.background.color);
        cx.fill_preserve()?;
        if let Some(tile) = &self.background_tile_image {
            // The tile repeats from the note's origin.
            let size = config.background.tile_size();
            let pattern = cairo::SurfacePattern::create(tile.to_cairo_surface()?);
            pattern.set_extend(cairo::Extend::Repeat);
            pattern.set_matrix(cairo::Matrix::new(
                f64::from(tile.pixel_width) / size[0],
                0.0,
                0.0,
                f64::from(tile.pixel_height) / size[1],
                0.0,
                0.0,
            ));
            cx.set_source(&pattern)?;
            cx.fill()?;
        }
        cx.new_path();
        if config.format.show_borders {
            set_color(cx, config.format.border_color);
            cx.set_line_width(1.0 / self.camera.total_zoom());
            for page in
                paper.split_extended_origin_aligned(config.format.size(), SplitOrder::default())
            {
                if page.intersects(&seen) {
                    rectangle(cx, page);
                }
            }
            cx.stroke()?;
        }
        cx.restore()?;
        Ok(())
    }

    /// Whether the highlighter (brush in marker style) is the current tool,
    /// so its stroke in progress is drawn like a highlight.
    pub(super) fn highlighter_pen_active(&self) -> bool {
        self.penholder
            .current_pen_style_w_override(&engine_view!(self))
            == PenStyle::Brush
            && self.config.read().pens_config.brush_config.style == BrushStyle::Marker
    }
}

impl Image {
    /// Draw it where its rectangle is.
    pub(crate) fn draw_with_cairo(&self, cx: &cairo::Context) -> anyhow::Result<()> {
        if self.pixel_width == 0 || self.pixel_height == 0 {
            return Ok(());
        }
        let m = self.rect.transform.affine.matrix();
        let local = self.rect.cuboid.local_aabb();
        cx.save()?;
        cx.transform(cairo::Matrix::new(
            m[(0, 0)],
            m[(1, 0)],
            m[(0, 1)],
            m[(1, 1)],
            m[(0, 2)],
            m[(1, 2)],
        ));
        cx.translate(local.mins[0], local.mins[1]);
        cx.scale(
            local.extents()[0] / f64::from(self.pixel_width),
            local.extents()[1] / f64::from(self.pixel_height),
        );
        cx.set_source_surface(self.to_cairo_surface()?, 0.0, 0.0)?;
        cx.paint()?;
        cx.restore()?;
        Ok(())
    }

    /// A cairo picture of it (cairo wants BGRA, images are RGBA).
    fn to_cairo_surface(&self) -> anyhow::Result<cairo::ImageSurface> {
        let mut data = self.data.to_vec();
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Ok(cairo::ImageSurface::create_for_data(
            data,
            cairo::Format::ARgb32,
            self.pixel_width as i32,
            self.pixel_height as i32,
            self.pixel_width as i32 * 4,
        )?)
    }
}

impl crate::StrokeStore {
    /// Draw the part of strokes that is in `seen`, from their pictures, or
    /// directly without any.
    fn draw_keys_to_cairo(
        &self,
        keys: &[crate::store::StrokeKey],
        cx: &cairo::Context,
        seen: Aabb,
        image_scale: f64,
    ) -> anyhow::Result<()> {
        for &key in keys {
            let images = self.stroke_images(key);
            if images.is_empty()
                && let Some(stroke) = self.stroke(key)
                && stroke.bounds().intersects(&seen)
            {
                stroke.draw_to_cairo(cx, image_scale)?;
            }
            for image in images {
                if image.rect.bounds().intersects(&seen) {
                    image.draw_with_cairo(cx)?;
                }
            }
        }
        Ok(())
    }
}

fn set_color(cx: &cairo::Context, c: Color) {
    cx.set_source_rgba(c.r, c.g, c.b, c.a);
}

fn rectangle(cx: &cairo::Context, b: Aabb) {
    cx.rectangle(b.mins[0], b.mins[1], b.extents()[0], b.extents()[1]);
}

fn clip(cx: &cairo::Context, b: Aabb) {
    rectangle(cx, b);
    cx.clip();
}
