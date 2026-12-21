//! Vesper: the pages of a note as a list you can rearrange (the page
//! manager): move pages, copy them, remove them, add blank pages, and put
//! new pages (from a PDF or a picture) in between.
//!
//! Only for notes with pages ([Layout::FixedSize] and
//! [Layout::ContinuousVertical]): pages are strips of the page height, one
//! under the other. A stroke belongs to the page its middle is on, so a PDF
//! page and everything written on it move together.
//!
//! Each change is one step in the undo history. The note's height is not in
//! the history, so after an undo a note with a fixed number of pages only
//! grows to fit its content again (see [Engine::grow_pages_to_content]).

use crate::document::Layout;
use crate::store::StrokeKey;
use crate::store::chrono_comp::StrokeLayer;
use crate::strokes::resize::ImageSizeOption;
use crate::strokes::{BitmapImage, Stroke};
use crate::{Engine, Image, WidgetFlags};
use futures::channel::oneshot;
use hayro::hayro_syntax;
use p2d::bounding_volume::Aabb;
use rayon::prelude::*;
use std::sync::Arc;
use std::time::Instant;
use vesper_compose::shapes::Shapeable;
use vesper_compose::transform::Transformable;

/// Where a page of the new order comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSource {
    /// The page that is now at this index. Listing it twice copies it
    /// (with what is written on it); leaving it out removes it.
    Page(usize),
    /// An empty page.
    Blank,
}

/// What [pdf_info] found out about a PDF.
#[derive(Debug, Clone, Copy)]
pub struct PdfInfo {
    /// How many pages it has.
    pub pages: usize,
    /// The size of its first page (in PDF points). PDF pages are made as
    /// wide as the note's page, scaled by this page's width.
    pub first_page_size: Option<na::Vector2<f64>>,
}

/// Read how many pages a PDF has, without drawing them.
pub fn pdf_info(bytes: &[u8], password: Option<&str>) -> anyhow::Result<PdfInfo> {
    let data = Arc::new(bytes.to_vec());
    let pdf = match password {
        Some(password) => hayro_syntax::Pdf::new_with_password(data, password),
        None => hayro_syntax::Pdf::new(data),
    }
    .map_err(|err| anyhow::anyhow!("reading the PDF failed: {err:?}"))?;
    let pages = pdf.pages();
    let first_page_size = pages.first().map(|page| {
        let (w, h) = page.render_dimensions();
        na::vector![w as f64, h as f64]
    });
    Ok(PdfInfo {
        pages: pages.len(),
        first_page_size,
    })
}

impl Engine {
    /// Whether the note has pages (not an infinite canvas).
    pub fn has_pages(&self) -> bool {
        self.document.config.layout.is_fixed_width()
    }

    fn page_height(&self) -> f64 {
        self.document.config.format.height()
    }

    /// The page a stroke with these bounds is on: the one its middle is on.
    fn page_of(&self, bounds: Aabb) -> usize {
        let middle = (bounds.mins[1] + bounds.maxs[1]) * 0.5;
        ((middle - self.document.y) / self.page_height())
            .floor()
            .max(0.0) as usize
    }

    /// The strokes on each page, in drawing order. A page past the last
    /// one with something on it has no entry.
    fn strokes_by_page(&self) -> Vec<Vec<StrokeKey>> {
        let mut pages: Vec<Vec<StrokeKey>> = Vec::new();
        for key in self.store.stroke_keys_as_rendered() {
            let Some(stroke) = self.store.get_stroke_ref(key) else {
                continue;
            };
            let page = self.page_of(stroke.bounds());
            if pages.len() <= page {
                pages.resize_with(page + 1, Vec::new);
            }
            pages[page].push(key);
        }
        pages
    }

    /// How many pages the note has (0 for an infinite canvas). With
    /// "pages added as you write" that is the pages up to the last one
    /// with something on it.
    pub fn page_count(&self) -> usize {
        let with_content = self.strokes_by_page().len();
        match self.document.config.layout {
            Layout::FixedSize => {
                let pages = (self.document.height / self.page_height()).round() as usize;
                pages.max(with_content).max(1)
            }
            Layout::ContinuousVertical => with_content.max(1),
            Layout::SemiInfinite | Layout::Infinite => 0,
        }
    }

    /// The top-left corner of page `i` (counted from 0).
    pub fn page_top(&self, i: usize) -> na::Vector2<f64> {
        na::vector![
            self.document.x,
            self.document.y + i as f64 * self.page_height()
        ]
    }

    fn page_bounds(&self, i: usize) -> Aabb {
        let top = self.page_top(i);
        let size = na::vector![self.document.config.format.width(), self.page_height()];
        Aabb::new(top.into(), (top + size).into())
    }

    /// The page in the middle of the view.
    pub fn current_page(&self) -> usize {
        let viewport = self.camera.viewport();
        let middle = (viewport.mins[1] + viewport.maxs[1]) * 0.5;
        let page = ((middle - self.document.y) / self.page_height())
            .floor()
            .max(0.0) as usize;
        page.min(self.page_count().saturating_sub(1))
    }

    /// Small pictures of all pages, `width_px` wide, drawn in the
    /// background. `None` for a page that could not be drawn.
    pub fn page_thumbnails(&self, width_px: f64) -> oneshot::Receiver<Vec<Option<Image>>> {
        let (sender, receiver) = oneshot::channel();
        let mut by_page = self.strokes_by_page();
        by_page.resize_with(self.page_count(), Vec::new);
        let background = self.document.config.background;
        let contents = by_page
            .iter()
            .enumerate()
            .map(|(i, keys)| {
                self.store
                    .stroke_content_for(keys)
                    .with_bounds(self.page_bounds(i))
                    .with_background(background)
            })
            .collect::<Vec<_>>();
        let scale = width_px / self.document.config.format.width();
        rayon::spawn(move || {
            let images = contents
                .into_par_iter()
                .map(
                    |content| match content.gen_image(true, true, false, 0.0, scale) {
                        Ok(image) => image,
                        Err(e) => {
                            tracing::warn!("drawing a page thumbnail failed: {e:?}");
                            None
                        }
                    },
                )
                .collect();
            let _ = sender.send(images);
        });
        receiver
    }

    /// Put the pages in a new order (see [PageSource]). One undo step.
    pub fn rearrange_pages(&mut self, order: &[PageSource]) -> WidgetFlags {
        if !self.has_pages() || order.is_empty() {
            return WidgetFlags::default();
        }
        self.move_pages(order);
        self.after_page_change()
    }

    /// Add `count` blank pages before page `at` and put `strokes` there
    /// (made at [Self::page_top]`(at)`, e.g. PDF pages). One undo step.
    pub fn insert_pages(
        &mut self,
        at: usize,
        count: usize,
        strokes: Vec<(Stroke, Option<StrokeLayer>)>,
    ) -> WidgetFlags {
        if !self.has_pages() || count == 0 {
            return WidgetFlags::default();
        }
        let pages = self.page_count();
        let at = at.min(pages);
        let order = (0..at)
            .map(PageSource::Page)
            .chain(std::iter::repeat_n(PageSource::Blank, count))
            .chain((at..pages).map(PageSource::Page))
            .collect::<Vec<_>>();
        self.move_pages(&order);
        for (stroke, layer) in strokes {
            self.store.insert_stroke(stroke, layer);
        }
        self.after_page_change()
    }

    /// Make a picture fill page `at` (as large as fits, centered), to be
    /// put there with [Self::insert_pages].
    pub fn generate_picture_page(
        &self,
        bytes: Vec<u8>,
        at: usize,
    ) -> oneshot::Receiver<anyhow::Result<Stroke>> {
        let (sender, receiver) = oneshot::channel();
        let page = self.page_bounds(at);
        rayon::spawn(move || {
            let result = || -> anyhow::Result<Stroke> {
                let original = BitmapImage::from_image_bytes(
                    &bytes,
                    na::Vector2::zeros(),
                    ImageSizeOption::RespectOriginalSize,
                )?;
                let size = original.bounds().extents();
                let room = page.extents();
                let scale = (room[0] / size[0]).min(room[1] / size[1]);
                let size = size * scale;
                let pos = page.mins.coords + (room - size) * 0.5;
                Ok(Stroke::BitmapImage(BitmapImage::from_image_bytes(
                    &bytes,
                    pos,
                    ImageSizeOption::ImposeSize(size),
                )?))
            };
            let _ = sender.send(result());
        });
        receiver
    }

    /// After an undo or redo: a note with a fixed number of pages gets
    /// enough pages for what is on it again.
    pub(crate) fn grow_pages_to_content(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if self.document.config.layout != Layout::FixedSize {
            return widget_flags;
        }
        let needed = self.strokes_by_page().len() as f64 * self.page_height();
        if needed > self.document.height + 0.5 {
            self.document.height = needed;
            widget_flags.resize = true;
        }
        widget_flags
    }

    /// Move, copy and remove the strokes for the new page order.
    fn move_pages(&mut self, order: &[PageSource]) {
        let height = self.page_height();
        let mut by_page = self.strokes_by_page();
        let pages = self.page_count();
        by_page.resize_with(pages, Vec::new);

        let all = self.store.stroke_keys_as_rendered();
        self.store.set_selected_keys(&all, false);

        // Where each page goes; the first time a page is listed its strokes
        // move there, any further time they are copied there.
        let mut moves: Vec<Option<usize>> = vec![None; pages];
        let mut copies: Vec<(usize, usize)> = Vec::new();
        for (to, source) in order.iter().enumerate() {
            if let PageSource::Page(from) = *source
                && from < pages
            {
                if moves[from].is_none() {
                    moves[from] = Some(to);
                } else {
                    copies.push((from, to));
                }
            }
        }
        let offset = |from: usize, to: usize| na::vector![0.0, (to as f64 - from as f64) * height];

        // Copy first, from the strokes where they are now.
        for (from, to) in copies {
            for &key in &by_page[from] {
                let Some(stroke) = self.store.get_stroke_ref(key) else {
                    continue;
                };
                let mut copy = stroke.clone();
                copy.translate(offset(from, to));
                let layer = self.store.layer_of(key);
                self.store.insert_stroke(copy, layer);
            }
        }
        let mut removed = Vec::new();
        for (from, to) in moves.into_iter().enumerate() {
            let keys = &by_page[from];
            match to {
                Some(to) if to != from => {
                    self.store.translate_strokes(keys, offset(from, to));
                    self.store.translate_strokes_images(keys, offset(from, to));
                }
                Some(_) => {}
                None => removed.extend_from_slice(keys),
            }
        }
        self.store.set_trashed_keys(&removed, true);

        if self.document.config.layout == Layout::FixedSize {
            self.document.height = order.len() as f64 * height;
        }
    }

    fn after_page_change(&mut self) -> WidgetFlags {
        let mut widget_flags = self.document.resize_autoexpand(&self.store, &self.camera);
        widget_flags |= self.current_pen_update_state();
        widget_flags |= self.store.record(Instant::now());
        widget_flags |= self.update_rendering_current_viewport();
        widget_flags.resize = true;
        widget_flags.redraw = true;
        widget_flags.store_modified = true;
        widget_flags
    }
}

#[cfg(test)]
mod tests {
    use super::PageSource::{self, Blank, Page};
    use crate::Engine;
    use crate::document::Layout;
    use crate::store::chrono_comp::StrokeLayer;
    use crate::strokes::{BrushStroke, Stroke};
    use vesper_compose::PenPath;
    use vesper_compose::penpath::{Element, Segment};
    use vesper_compose::shapes::Shapeable;
    use vesper_compose::style::Style;

    /// A note with fixed pages and one short stroke in the middle of each
    /// of `pages` pages; the stroke on page `i` is `i + 1` wide, so you can
    /// tell them apart.
    fn note(pages: usize) -> Engine {
        let mut engine = Engine::default();
        let _ = engine.set_doc_layout(Layout::FixedSize);
        for _ in 1..pages {
            let _ = engine.doc_add_page_fixed_size();
        }
        for i in 0..pages {
            let y = engine.page_top(i)[1] + engine.page_height() * 0.5;
            let stroke = line(10.0, y, 10.0 + (i + 1) as f64, y);
            engine.store.insert_stroke(stroke, None);
        }
        let _ = engine.store.record(std::time::Instant::now());
        engine
    }

    fn line(x0: f64, y0: f64, x1: f64, y1: f64) -> Stroke {
        let path = PenPath::new_w_segments(
            Element::new(na::vector![x0, y0], 0.5),
            [Segment::LineTo {
                end: Element::new(na::vector![x1, y1], 0.5),
            }],
        );
        Stroke::BrushStroke(BrushStroke::from_penpath(path, Style::default()))
    }

    /// For each page, the widths of the strokes on it.
    fn pages(engine: &Engine) -> Vec<Vec<usize>> {
        let mut by_page = engine.strokes_by_page();
        by_page.resize_with(engine.page_count(), Vec::new);
        by_page
            .iter()
            .map(|keys| {
                let mut widths = keys
                    .iter()
                    .map(|&k| width(engine.store.get_stroke_ref(k).unwrap()))
                    .collect::<Vec<_>>();
                widths.sort();
                widths
            })
            .collect()
    }

    /// How wide a stroke is drawn (its length plus the pen's width).
    fn width(stroke: &Stroke) -> usize {
        let b = stroke.bounds();
        (b.maxs[0] - b.mins[0]).round() as usize
    }

    fn rearrange(engine: &mut Engine, order: &[PageSource]) {
        let _ = engine.rearrange_pages(order);
    }

    #[test]
    fn pages_move_with_their_writing() {
        let mut engine = note(3);
        let before = pages(&engine);
        assert_eq!(engine.page_count(), 3);
        rearrange(&mut engine, &[Page(2), Page(0), Page(1)]);
        assert_eq!(
            pages(&engine),
            vec![before[2].clone(), before[0].clone(), before[1].clone()]
        );
    }

    #[test]
    fn blank_copy_and_remove() {
        let mut engine = note(3);
        let p = pages(&engine);
        // drop page 1, copy page 0 to the end, blank in the middle
        rearrange(&mut engine, &[Page(0), Blank, Page(2), Page(0)]);
        assert_eq!(engine.page_count(), 4);
        assert_eq!(
            pages(&engine),
            vec![p[0].clone(), vec![], p[2].clone(), p[0].clone()]
        );
    }

    #[test]
    fn undo_brings_pages_back() {
        let mut engine = note(3);
        let before = pages(&engine);
        rearrange(&mut engine, &[Page(1)]);
        assert_eq!(engine.page_count(), 1);
        let _ = engine.undo(std::time::Instant::now());
        assert_eq!(pages(&engine), before);
        assert_eq!(engine.page_count(), 3);
    }

    #[test]
    fn inserted_pages_push_the_rest_down() {
        let mut engine = note(2);
        let p = pages(&engine);
        let y = engine.page_top(1)[1] + 10.0;
        let new = line(10.0, y, 10.0 + 9.0, y);
        let new_width = width(&new);
        let _ = engine.insert_pages(1, 2, vec![(new, Some(StrokeLayer::Document))]);
        assert_eq!(engine.page_count(), 4);
        assert_eq!(
            pages(&engine),
            vec![p[0].clone(), vec![new_width], vec![], p[1].clone()]
        );
    }

    #[test]
    fn a_picture_fills_its_page() {
        let engine = note(2);
        // a wide 200 x 100 picture
        let mut png = Vec::new();
        image::RgbaImage::new(200, 100)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let receiver = engine.generate_picture_page(png, 1);
        let stroke = futures::executor::block_on(receiver).unwrap().unwrap();
        let b = stroke.bounds();
        let page = engine.page_bounds(1);
        // as wide as the page, half as high, in the middle of page 2
        assert!((b.extents()[0] - page.extents()[0]).abs() < 0.5);
        assert!((b.extents()[1] - page.extents()[0] * 0.5).abs() < 0.5);
        let middle = (b.mins[1] + b.maxs[1]) * 0.5;
        assert!((middle - (page.mins[1] + page.maxs[1]) * 0.5).abs() < 0.5);
    }

    #[test]
    fn current_page_follows_the_view() {
        let engine = note(3);
        assert_eq!(engine.current_page(), 0);
    }

    #[test]
    fn no_pages_on_an_infinite_canvas() {
        let mut engine = note(2);
        let _ = engine.set_doc_layout(Layout::Infinite);
        assert!(!engine.has_pages());
        assert_eq!(engine.page_count(), 0);
        assert!(!engine.rearrange_pages(&[Page(1), Page(0)]).store_modified);
    }
}
