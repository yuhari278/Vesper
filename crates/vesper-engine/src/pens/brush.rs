// Imports
use super::PenBehaviour;
use super::PenStyle;
use super::pensconfig::brushconfig::{BrushStyle, TextSnap};
use crate::engine::{EngineView, EngineViewMut};
use crate::store::StrokeKey;
use crate::strokes::BrushStroke;
use crate::strokes::Stroke;
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use piet::RenderContext;
use std::time::Instant;
use vesper_compose::Constraints;
use vesper_compose::Style;
use vesper_compose::builders::buildable::{Buildable, BuilderCreator, BuilderProgress};
use vesper_compose::builders::{
    PenPathBuilderType, PenPathCurvedBuilder, PenPathModeledBuilder, PenPathSimpleBuilder,
};
use vesper_compose::eventresult::{EventPropagation, EventResult};
use vesper_compose::penevent::{ModifierKey, PenEvent, PenProgress};
use vesper_compose::penpath::{Element, PenPath, Segment};

#[derive(Debug)]
// Vesper: one per pen; its size doesn't matter.
#[allow(clippy::large_enum_variant)]
enum BrushState {
    Idle,
    Drawing {
        path_builder: Box<dyn Buildable<Emit = Segment> + Send>,
        current_stroke_key: StrokeKey,
        preview_style: Style,
        /// Vesper: set once Shift is held: the stroke is a straight line.
        straight: Option<Straight>,
    },
}

/// Vesper: a straight line drawn with Shift held.
#[derive(Debug, Clone, Copy)]
struct Straight {
    start: na::Vector2<f64>,
    /// The firmest pressure so far. The whole line gets it, so it doesn't
    /// thin out where the pen touches down or lifts.
    pressure: f64,
}

#[derive(Debug)]
pub struct Brush {
    state: BrushState,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            state: BrushState::Idle,
        }
    }
}

impl PenBehaviour for Brush {
    fn init(&mut self, _engine_view: &EngineView) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn deinit(&mut self) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn style(&self) -> PenStyle {
        PenStyle::Brush
    }

    fn update_state(&mut self, _engine_view: &mut EngineViewMut) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn handle_event(
        &mut self,
        event: PenEvent,
        now: Instant,
        engine_view: &mut EngineViewMut,
    ) -> (EventResult<PenProgress>, WidgetFlags) {
        let mut widget_flags = WidgetFlags::default();

        let event_result = match (&mut self.state, event) {
            (BrushState::Idle, PenEvent::Down { element, .. }) => {
                if !element.filter_by_bounds(
                    engine_view
                        .document
                        .bounds()
                        .loosened(Self::INPUT_OVERSHOOT),
                ) {
                    engine_view
                        .config
                        .pens_config
                        .brush_config
                        .new_style_seeds();

                    let preview_style = Self::get_preview_style(&engine_view.as_im());
                    let brushstroke =
                        Stroke::BrushStroke(BrushStroke::new(element, preview_style.clone()));

                    let current_stroke_key = engine_view.store.insert_stroke(
                        brushstroke,
                        Some(
                            engine_view
                                .config
                                .pens_config
                                .brush_config
                                .layer_for_current_options(),
                        ),
                    );

                    engine_view.store.regenerate_rendering_for_stroke(
                        current_stroke_key,
                        engine_view.camera.viewport(),
                        engine_view.camera.image_scale(),
                    );

                    self.state = BrushState::Drawing {
                        path_builder: new_builder(
                            engine_view.config.pens_config.brush_config.builder_type,
                            element,
                            now,
                        ),
                        current_stroke_key,
                        preview_style,
                        straight: None,
                    };

                    EventResult {
                        handled: true,
                        propagate: EventPropagation::Stop,
                        progress: PenProgress::InProgress,
                    }
                } else {
                    EventResult {
                        handled: false,
                        propagate: EventPropagation::Proceed,
                        progress: PenProgress::Idle,
                    }
                }
            }
            (BrushState::Idle, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::Idle,
            },
            (
                BrushState::Drawing {
                    current_stroke_key, ..
                },
                PenEvent::Cancel,
            ) => {
                widget_flags |= finish_stroke(engine_view, *current_stroke_key, false);
                self.state = BrushState::Idle;

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::Finished,
                }
            }
            // Vesper: Shift held (now or earlier in this stroke): a straight line.
            (
                BrushState::Drawing {
                    current_stroke_key,
                    straight,
                    ..
                },
                pen_event,
            ) if straight.is_some() || shift_held(&pen_event) => {
                let key = *current_stroke_key;
                let straight = straight.get_or_insert_with(|| {
                    // Start where the stroke started.
                    let start = match engine_view.store.get_stroke_ref(key) {
                        Some(Stroke::BrushStroke(brushstroke)) => brushstroke.path.start,
                        _ => Element::default(),
                    };
                    Straight {
                        start: start.pos,
                        pressure: start.pressure,
                    }
                });
                match pen_event {
                    PenEvent::Down { element, .. } | PenEvent::Up { element, .. } => {
                        straight.pressure = straight.pressure.max(element.pressure);
                        let end = straight_line_end(straight.start, element.pos);
                        let path = PenPath::new_w_segments(
                            Element::new(straight.start, straight.pressure),
                            [Segment::LineTo {
                                end: Element::new(end, straight.pressure),
                            }],
                        );
                        if let Some(Stroke::BrushStroke(brushstroke)) =
                            engine_view.store.get_stroke_mut(key)
                        {
                            brushstroke.replace_path(path);
                        }
                        widget_flags.redraw = true;
                        widget_flags.store_modified = true;

                        if matches!(pen_event, PenEvent::Up { .. }) {
                            let snap_to_text = snaps_to_text(engine_view, &pen_event);
                            widget_flags |= finish_stroke(engine_view, key, snap_to_text);
                            self.state = BrushState::Idle;
                            EventResult {
                                handled: true,
                                propagate: EventPropagation::Stop,
                                progress: PenProgress::Finished,
                            }
                        } else {
                            engine_view.store.update_geometry_for_stroke(key);
                            engine_view.store.regenerate_rendering_for_stroke(
                                key,
                                engine_view.camera.viewport(),
                                engine_view.camera.image_scale(),
                            );
                            EventResult {
                                handled: true,
                                propagate: EventPropagation::Stop,
                                progress: PenProgress::InProgress,
                            }
                        }
                    }
                    _ => EventResult {
                        handled: false,
                        propagate: EventPropagation::Proceed,
                        progress: PenProgress::InProgress,
                    },
                }
            }
            (
                BrushState::Drawing {
                    path_builder,
                    current_stroke_key,
                    ..
                },
                pen_event,
            ) => {
                // Vesper: a finished highlight snaps to PDF text (see
                // `snaps_to_text`).
                let snap_to_text = snaps_to_text(engine_view, &pen_event);
                let builder_result =
                    path_builder.handle_event(pen_event, now, Constraints::default());
                let handled = builder_result.handled;
                let propagate = builder_result.propagate;

                let progress = match builder_result.progress {
                    BuilderProgress::InProgress => PenProgress::InProgress,
                    BuilderProgress::EmitContinue(segments) => {
                        let n_segments = segments.len();

                        if n_segments != 0 {
                            if let Some(Stroke::BrushStroke(brushstroke)) =
                                engine_view.store.get_stroke_mut(*current_stroke_key)
                            {
                                brushstroke.extend_w_segments(segments);
                                widget_flags.store_modified = true;
                            }

                            engine_view.store.append_rendering_last_segments(
                                engine_view.tasks_tx.clone(),
                                *current_stroke_key,
                                n_segments,
                                engine_view.camera.viewport(),
                                engine_view.camera.image_scale(),
                            );
                        }

                        PenProgress::InProgress
                    }
                    BuilderProgress::Finished(segments) => {
                        let n_segments = segments.len();

                        if n_segments != 0 {
                            if let Some(Stroke::BrushStroke(brushstroke)) =
                                engine_view.store.get_stroke_mut(*current_stroke_key)
                            {
                                brushstroke.extend_w_segments(segments);
                                widget_flags.store_modified = true;
                            }

                            engine_view.store.append_rendering_last_segments(
                                engine_view.tasks_tx.clone(),
                                *current_stroke_key,
                                n_segments,
                                engine_view.camera.viewport(),
                                engine_view.camera.image_scale(),
                            );
                        }

                        widget_flags |=
                            finish_stroke(engine_view, *current_stroke_key, snap_to_text);
                        self.state = BrushState::Idle;

                        PenProgress::Finished
                    }
                };

                EventResult {
                    handled,
                    propagate,
                    progress,
                }
            }
        };

        (event_result, widget_flags)
    }
}

impl DrawableOnDoc for Brush {
    fn bounds_on_doc(&self, engine_view: &EngineView) -> Option<Aabb> {
        let style = engine_view
            .config
            .pens_config
            .brush_config
            .style_for_current_options();

        match &self.state {
            BrushState::Idle => None,
            BrushState::Drawing {
                straight: Some(_), ..
            } => None,
            BrushState::Drawing { path_builder, .. } => {
                path_builder.bounds(&style, engine_view.camera.zoom())
            }
        }
    }

    fn draw_on_doc(
        &self,
        cx: &mut piet_cairo::CairoRenderContext,
        engine_view: &EngineView,
    ) -> anyhow::Result<()> {
        cx.save().map_err(|e| anyhow::anyhow!("{e:?}"))?;

        match &self.state {
            BrushState::Idle => {}
            // Vesper: a straight line is drawn as the stroke itself.
            BrushState::Drawing {
                straight: Some(_), ..
            } => {}
            BrushState::Drawing {
                path_builder,
                preview_style,
                ..
            } => {
                match engine_view.config.pens_config.brush_config.style {
                    BrushStyle::Marker => {
                        // Don't draw the marker, as the pen would render on top of other strokes, while the stroke itself would render underneath them.
                    }
                    BrushStyle::Solid | BrushStyle::Textured => {
                        path_builder.draw_styled(
                            cx,
                            preview_style,
                            engine_view.camera.total_zoom(),
                        );
                    }
                }
            }
        }

        cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(())
    }
}

impl Brush {
    const INPUT_OVERSHOOT: f64 = 30.0;

    fn get_preview_style(engine_view: &EngineView) -> Style {
        let mut style = engine_view
            .config
            .pens_config
            .brush_config
            .style_for_current_options();

        if let Some(mut stroke_color) = style.stroke_color() {
            stroke_color.a = 1.0;
            style.set_stroke_color(stroke_color);
        }

        style
    }
}

fn new_builder(
    builder_type: PenPathBuilderType,
    element: Element,
    now: Instant,
) -> Box<dyn Buildable<Emit = Segment> + Send> {
    match builder_type {
        PenPathBuilderType::Simple => Box::new(PenPathSimpleBuilder::start(element, now)),
        PenPathBuilderType::Curved => Box::new(PenPathCurvedBuilder::start(element, now)),
        PenPathBuilderType::Modeled => Box::new(PenPathModeledBuilder::start(element, now)),
    }
}

fn is_marker(engine_view: &EngineViewMut) -> bool {
    engine_view.config.pens_config.brush_config.style == BrushStyle::Marker
}

/// Vesper: whether a highlight finished with `event` snaps to PDF text:
/// unless Alt is held, or only while Shift is held (`TextSnap`).
fn snaps_to_text(engine_view: &EngineViewMut, event: &PenEvent) -> bool {
    is_marker(engine_view)
        && match engine_view.config.pens_config.brush_config.text_snap {
            TextSnap::Automatic => !alt_held(event),
            TextSnap::WithShift => shift_held(event),
        }
}

fn modifier_held(event: &PenEvent, key: ModifierKey) -> bool {
    match event {
        PenEvent::Down { modifier_keys, .. }
        | PenEvent::Up { modifier_keys, .. }
        | PenEvent::Proximity { modifier_keys, .. }
        | PenEvent::KeyPressed { modifier_keys, .. } => modifier_keys.contains(&key),
        PenEvent::Text { .. } | PenEvent::Cancel => false,
    }
}

/// Vesper: Shift draws a straight line.
fn shift_held(event: &PenEvent) -> bool {
    modifier_held(event, ModifierKey::KeyboardShift)
}

/// Vesper: Alt keeps a highlight freehand (no snapping to PDF text).
fn alt_held(event: &PenEvent) -> bool {
    modifier_held(event, ModifierKey::KeyboardAlt)
}

/// Vesper: where a straight line from `start` towards the pen `tip` ends.
/// Within [`STRAIGHT_SNAP`] of a multiple of 15° (level, upright, 45°, …)
/// it lies exactly on that angle; otherwise it goes straight to the tip.
fn straight_line_end(start: na::Vector2<f64>, tip: na::Vector2<f64>) -> na::Vector2<f64> {
    let d = tip - start;
    let length = d.norm();
    if length == 0.0 {
        return tip;
    }
    let angle = d.y.atan2(d.x);
    let step = 15f64.to_radians();
    let snapped = (angle / step).round() * step;
    if (angle - snapped).abs() <= STRAIGHT_SNAP.to_radians() {
        start + na::vector![snapped.cos(), snapped.sin()] * length
    } else {
        tip
    }
}

/// Vesper: how close (in degrees) a straight line must be to snap.
const STRAIGHT_SNAP: f64 = 3.0;

/// Finish the stroke being drawn: its final style and geometry, rendering,
/// one undo step. A highlight over PDF text becomes rectangles if
/// `snap_to_text`.
fn finish_stroke(
    engine_view: &mut EngineViewMut,
    key: StrokeKey,
    snap_to_text: bool,
) -> WidgetFlags {
    let mut widget_flags = WidgetFlags::default();
    if let Some(Stroke::BrushStroke(brushstroke)) = engine_view.store.get_stroke_mut(key) {
        brushstroke.style = engine_view
            .config
            .pens_config
            .brush_config
            .style_for_current_options();
    }

    engine_view.store.update_geometry_for_stroke(key);
    let mut finished = vec![key];
    if snap_to_text {
        let mark = engine_view.config.pens_config.brush_config.text_mark;
        let snapped = crate::pdftext::snap_highlight(engine_view.store, key, mark);
        if !snapped.is_empty() {
            finished = snapped;
        }
    }
    for key in finished {
        engine_view.store.regenerate_rendering_for_stroke_threaded(
            engine_view.tasks_tx.clone(),
            key,
            engine_view.camera.viewport(),
            engine_view.camera.image_scale(),
        );
    }
    widget_flags |= engine_view
        .document
        .resize_autoexpand(engine_view.store, engine_view.camera);
    widget_flags |= engine_view.store.record(Instant::now());
    widget_flags.store_modified = true;
    widget_flags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_lines_snap_near_15_degree_steps() {
        let start = na::vector![10.0, 10.0];
        // 2° off level: snaps to level, same length.
        let tip = start
            + na::vector![
                100.0 * 2f64.to_radians().cos(),
                100.0 * 2f64.to_radians().sin()
            ];
        let end = straight_line_end(start, tip);
        assert!((end.y - start.y).abs() < 1e-9);
        assert!(((end - start).norm() - 100.0).abs() < 1e-9);
        // 44° snaps to 45°.
        let a = 44f64.to_radians();
        let end = straight_line_end(start, start + na::vector![a.cos(), a.sin()] * 50.0);
        assert!(((end.y - start.y) - (end.x - start.x)).abs() < 1e-9);
        // 7° is between steps (0° and 15°): stays free.
        let a = 7f64.to_radians();
        let tip = start + na::vector![a.cos(), a.sin()] * 50.0;
        assert_eq!(straight_line_end(start, tip), tip);
        // Upright, pointing up.
        let end = straight_line_end(start, na::vector![11.0, -90.0]);
        assert!((end.x - start.x).abs() < 1e-9 && end.y < start.y);
        // No movement yet.
        assert_eq!(straight_line_end(start, start), start);
    }
}
