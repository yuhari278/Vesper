//! One open note, as the Android app sees it: open and save, move the view,
//! write, and draw what is on screen into a block of pixels.
//!
//! Nothing here is about Java or Android, so it is tested on the computer.

use anyhow::{Context, anyhow, bail};
use futures::FutureExt;
use p2d::bounding_volume::{Aabb, BoundingVolume};
use std::time::{Duration, Instant};
use vesper_compose::Color;
use vesper_compose::builders::PenPathBuilderType;
use vesper_compose::penevent::PenEvent;
use vesper_compose::penpath::Element;
use vesper_engine::engine::{EngineConfigShared, EngineTask, EngineTaskReceiver};
use vesper_engine::pens::pensconfig::brushconfig::BrushStyle;
use vesper_engine::pens::{PenMode, PenStyle};
use vesper_engine::{Camera, Engine, WidgetFlags};

/// Tools the app offers so far. The numbers are the ones Kotlin sends
/// (`Tool` in NoteEngine.kt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Highlighter,
    Eraser,
}

impl Tool {
    pub fn from_number(n: i32) -> anyhow::Result<Self> {
        Ok(match n {
            0 => Tool::Pen,
            1 => Tool::Highlighter,
            2 => Tool::Eraser,
            _ => bail!("there is no tool {n}"),
        })
    }
}

/// What the pen does. The numbers are the ones Kotlin sends (`PenAction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Down,
    Move,
    Up,
    /// Android took the touch away (palm rejection, a system gesture). What
    /// was written stays.
    Cancel,
    /// It wasn't writing after all, but the first finger of a scroll or a
    /// zoom: forget the line.
    Discard,
}

impl Action {
    pub fn from_number(n: i32) -> anyhow::Result<Self> {
        Ok(match n {
            0 => Action::Down,
            1 => Action::Move,
            2 => Action::Up,
            3 => Action::Cancel,
            4 => Action::Discard,
            _ => bail!("there is no pen action {n}"),
        })
    }
}

/// One position of the pen.
#[derive(Debug, Clone, Copy)]
pub struct PenPoint {
    /// In pixels of the view.
    pub x: f64,
    pub y: f64,
    /// 0 to 1.
    pub pressure: f64,
    /// When, in milliseconds (Android's `eventTime`; only differences count).
    pub time_ms: i64,
}

/// A part of the view that needs drawing again, in whole pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The app may call from any thread, one at a time. That works because the
/// engine without GTK can move between threads (checked in the engine's
/// `cairo_view.rs`).
#[derive(Debug)]
pub struct Note {
    engine: Engine,
    config: EngineConfigShared,
    tasks: EngineTaskReceiver,
    tool: Tool,
    /// The engine's clock for a time from Android: (its time, ours).
    clock: Option<(i64, Instant)>,
    /// Between pen down and up.
    writing: bool,
}

/// Extra pixels around the redrawn end of a line: edges are smoothed, and
/// the line may curve a little outside of the box around its ends.
const REGION_MARGIN: f64 = 8.0;

impl Note {
    /// A new, empty note.
    pub fn new() -> anyhow::Result<Self> {
        let mut engine = Engine::default();
        let config = EngineConfigShared::default();
        {
            let mut c = config.write();
            let brush = &mut c.pens_config.brush_config;
            // As in the desktop app.
            brush.builder_type = PenPathBuilderType::Modeled;
            brush.style = BrushStyle::Solid;
        }
        let _ = engine.install_config(&config);
        let tasks = engine
            .take_engine_tasks_rx()
            .context("the engine has no task list")?;
        let mut note = Self {
            engine,
            config,
            tasks,
            tool: Tool::Pen,
            clock: None,
            writing: false,
        };
        note.set_tool(Tool::Pen);
        Ok(note)
    }

    /// Open the bytes of a `.vspr` file.
    pub fn open(bytes: &[u8]) -> anyhow::Result<Self> {
        let snapshot = vesper_notefile::from_bytes(bytes)?;
        let mut note = Self::new()?;
        let _ = note.engine.load_snapshot(snapshot);
        Ok(note)
    }

    /// The note as the bytes of a `.vspr` file.
    pub fn save(&self) -> anyhow::Result<Vec<u8>> {
        vesper_notefile::to_bytes(&self.engine.take_snapshot())
    }

    // --- The view ---------------------------------------------------------

    /// The view's size in pixels.
    pub fn set_size(&mut self, width: i32, height: i32) {
        let size = na::vector![f64::from(width.max(1)), f64::from(height.max(1))];
        let _ = self.engine.camera_set_size(size);
        self.view_changed();
    }

    /// Zoom so the page fills the view's width, and go to the top.
    pub fn fit_width(&mut self) {
        let width = self.engine.camera.size()[0];
        let zoom = width / self.engine.document.config.format.width();
        self.settle_zoom(zoom.clamp(Camera::ZOOM_MIN, Camera::ZOOM_MAX));
        let _ = self.engine.return_to_origin(Some(width));
        self.view_changed();
    }

    /// Move the note by this many pixels (fingers moving down: `dy` > 0).
    pub fn scroll(&mut self, dx: f64, dy: f64) {
        let offset = self.engine.camera.offset() - na::vector![dx, dy];
        let _ = self.engine.camera_set_offset_expand(offset);
        self.view_changed();
    }

    /// Zoom by `factor`, keeping what is at (`x`, `y`) there. While fingers
    /// move, the strokes' pictures are only stretched (quick); call
    /// [Self::zoom_done] at the end to draw them sharp.
    pub fn zoom(&mut self, factor: f64, x: f64, y: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let camera = &mut self.engine.camera;
        let at = na::vector![x, y];
        let before = camera.total_zoom();
        let on_note = (camera.offset() + at) / before;
        let _ = camera.zoom_temporarily_to(before * factor / camera.zoom());
        let offset = on_note * camera.total_zoom() - at;
        let _ = self.engine.camera_set_offset_expand(offset);
    }

    pub fn zoom_done(&mut self) {
        self.settle_zoom(self.engine.camera.total_zoom());
        self.view_changed();
    }

    fn settle_zoom(&mut self, zoom: f64) {
        let _ = self.engine.handle_engine_task(EngineTask::Zoom(zoom));
    }

    /// Zoom now (1 = 100 %).
    pub fn zoom_level(&self) -> f64 {
        self.engine.camera.total_zoom()
    }

    /// Have the strokes that came into view drawn (in the background).
    fn view_changed(&mut self) {
        let _ = self.engine.update_rendering_current_viewport();
    }

    // --- Tools ------------------------------------------------------------

    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        let style = match tool {
            Tool::Pen | Tool::Highlighter => {
                self.config.write().pens_config.brush_config.style = if tool == Tool::Highlighter {
                    BrushStyle::Marker
                } else {
                    BrushStyle::Solid
                };
                PenStyle::Brush
            }
            Tool::Eraser => PenStyle::Eraser,
        };
        let _ = self.engine.change_pen_style(style);
    }

    /// Color (`0xAARRGGBB`, like Android) and width of the pen or the
    /// highlighter; for the eraser only the width counts.
    pub fn set_tool_look(&mut self, tool: Tool, argb: u32, width: f64) {
        let part = |shift: u32| f64::from((argb >> shift) & 0xff) / 255.0;
        let color = Color::new(part(16), part(8), part(0), part(24));
        let mut config = self.config.write();
        let pens = &mut config.pens_config;
        match tool {
            Tool::Pen => {
                let options = &mut pens.brush_config.solid_options;
                options.stroke_color = Some(color);
                options.stroke_width = width;
                options.update_piet_stroke_style();
            }
            Tool::Highlighter => {
                let options = &mut pens.brush_config.marker_options;
                options.stroke_color = Some(color);
                options.stroke_width = width;
                options.update_piet_stroke_style();
            }
            Tool::Eraser => pens.eraser_config.width = width,
        }
    }

    /// The pen touched, moved or left. `eraser_end`: it is held upside down.
    /// Returns what to draw again.
    pub fn pen(&mut self, action: Action, point: PenPoint, eraser_end: bool) -> Option<Region> {
        // A move or a lift without a touch before it draws nothing.
        if !self.writing && action != Action::Down {
            return None;
        }
        self.writing = matches!(action, Action::Down | Action::Move);

        let before = self.engine.pen_bounds_on_view();
        let camera = &self.engine.camera;
        let on_note = (na::vector![point.x, point.y] + camera.offset()) / camera.total_zoom();
        let element = Element::new(on_note, point.pressure.clamp(0.0, 1.0));
        let modifier_keys = Default::default();
        let event = match action {
            Action::Down | Action::Move => PenEvent::Down {
                element,
                modifier_keys,
            },
            Action::Up => PenEvent::Up {
                element,
                modifier_keys,
            },
            Action::Cancel | Action::Discard => PenEvent::Cancel,
        };
        let mode = if eraser_end {
            PenMode::Eraser
        } else {
            PenMode::Pen
        };
        let now = self.engine_time(point.time_ms);
        let (_, flags) = self.engine.handle_pen_event(event, Some(mode), now);

        // The eraser may have erased nothing: then undo would take back
        // something else.
        if action == Action::Discard && !eraser_end && self.tool != Tool::Eraser {
            self.undo();
        }

        let only_the_line_grew =
            action == Action::Move && !eraser_end && self.tool != Tool::Eraser && !flags.resize;
        if only_the_line_grew {
            let after = self.engine.pen_bounds_on_view();
            let changed = match (before, after) {
                (Some(a), Some(b)) => Some(a.merged(&b)),
                (a, b) => a.or(b),
            };
            if let Some(changed) = changed {
                return self.region(changed.loosened(REGION_MARGIN));
            }
        }
        self.whole_view()
    }

    /// Android's time as the engine's.
    fn engine_time(&mut self, time_ms: i64) -> Instant {
        let (start_ms, start) = *self.clock.get_or_insert_with(|| (time_ms, Instant::now()));
        start + Duration::from_millis(time_ms.saturating_sub(start_ms).max(0) as u64)
    }

    pub fn undo(&mut self) {
        let _ = self.engine.undo(Instant::now());
    }

    pub fn redo(&mut self) {
        let _ = self.engine.redo(Instant::now());
    }

    pub fn can_undo(&self) -> bool {
        self.engine.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.engine.can_redo()
    }

    // --- Drawing ----------------------------------------------------------

    /// Take over strokes drawn in the background. Call before each frame.
    /// Returns (draw the view again, more is coming).
    pub fn update(&mut self) -> (bool, bool) {
        let mut flags = WidgetFlags::default();
        while let Some(Some(task)) = self.tasks.recv().now_or_never() {
            flags |= self.engine.handle_engine_task(task).0;
        }
        (flags.redraw, self.engine.rendering_pending().0 > 0)
    }

    fn whole_view(&self) -> Option<Region> {
        self.region(Aabb::new(
            na::point![0.0, 0.0],
            self.engine.camera.size().into(),
        ))
    }

    /// `bounds` in whole pixels, as far as they are in the view.
    fn region(&self, bounds: Aabb) -> Option<Region> {
        let size = self.engine.camera.size();
        let x = bounds.mins[0].floor().clamp(0.0, size[0]);
        let y = bounds.mins[1].floor().clamp(0.0, size[1]);
        let right = bounds.maxs[0].ceil().clamp(0.0, size[0]);
        let bottom = bounds.maxs[1].ceil().clamp(0.0, size[1]);
        (right > x && bottom > y).then_some(Region {
            x: x as i32,
            y: y as i32,
            width: (right - x) as i32,
            height: (bottom - y) as i32,
        })
    }

    /// Draw `region` of the view into `pixels`: `region.width` ×
    /// `region.height` RGBA pixels without gaps, as Android's `Bitmap` wants
    /// them.
    pub fn draw(&self, region: Region, pixels: &mut [u8]) -> anyhow::Result<()> {
        let Region {
            x,
            y,
            width,
            height,
        } = region;
        if width <= 0 || height <= 0 {
            return Ok(());
        }
        let len = width as usize * height as usize * 4;
        let pixels = pixels
            .get_mut(..len)
            .ok_or_else(|| anyhow!("{width} × {height} pixels don't fit"))?;

        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
        {
            let cx = cairo::Context::new(&surface)?;
            cx.translate(-f64::from(x), -f64::from(y));
            self.engine.draw_to_cairo(
                &cx,
                Aabb::new(
                    na::point![f64::from(x), f64::from(y)],
                    na::point![f64::from(x + width), f64::from(y + height)],
                ),
            )?;
        }
        // cairo's pixels are BGRA. (Its rows have no gaps at 4 bytes a pixel.)
        let data = surface.data()?;
        let (to, from) = (pixels.as_chunks_mut::<4>().0, data.as_chunks::<4>().0);
        for (to, from) in to.iter_mut().zip(from) {
            *to = [from[2], from[1], from[0], from[3]];
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
