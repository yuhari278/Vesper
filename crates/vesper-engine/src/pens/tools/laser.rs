// Imports
use super::ToolsState;
use crate::engine::{EngineView, EngineViewMut};
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::Aabb;
use p2d::bounding_volume::BoundingVolume;
use piet::RenderContext;
use std::time::Duration;
use std::time::Instant;
use vesper_compose::Constraints;
use vesper_compose::PenPath;
use vesper_compose::builders::PenPathCurvedBuilder;
use vesper_compose::builders::buildable::Buildable;
use vesper_compose::builders::buildable::BuilderCreator;
use vesper_compose::builders::buildable::BuilderProgress;
use vesper_compose::color;
use vesper_compose::eventresult::{EventPropagation, EventResult};
use vesper_compose::ext::AabbExt;
use vesper_compose::penevent::{PenEvent, PenProgress};
use vesper_compose::penpath::Element;
use vesper_compose::penpath::Segment;
use vesper_compose::shapes::Shapeable;

/// One laser trail. Vesper: each trail fades on its own, from when the pen
/// lifted (Rnote faded all trails together and restarted the fade of the
/// old ones when you drew a new one).
#[derive(Debug)]
struct Trail {
    path: PenPath,
    /// When the pen lifted; `None` while it's being drawn.
    fade_start: Option<Instant>,
}

impl Trail {
    /// How far it has faded at `now`: 0 (not yet) to 1 (gone).
    fn faded(&self, now: Instant) -> f64 {
        self.fade_start.map_or(0.0, |start| {
            now.saturating_duration_since(start)
                .div_duration_f64(LaserTool::FULL_FADE_DURATION)
                .clamp(0.0, 1.0)
        })
    }
}

#[derive(Debug)]
pub struct LaserTool {
    state: ToolsState,
    path_builder: Option<Box<dyn Buildable<Emit = Segment> + Send>>,
    trails: Vec<Trail>,
}

impl Default for LaserTool {
    fn default() -> Self {
        Self {
            state: ToolsState::default(),
            path_builder: None,
            trails: Vec::new(),
        }
    }
}

impl LaserTool {
    const FULL_FADE_DURATION: Duration = Duration::from_secs(1);

    const OUTER_STROKE_WIDTH: f64 = 6.0;
    const INNER_STROKE_WIDTH: f64 = 1.0;

    const INNER_STROKE_COLOR: piet::Color = color::GNOME_BRIGHTS[1];
    const OUTER_STROKE_COLOR: piet::Color = color::GNOME_REDS[1];

    const STYLE: piet::StrokeStyle = piet::StrokeStyle::new()
        .line_join(piet::LineJoin::Round)
        .line_cap(piet::LineCap::Round);

    fn add_new_stroke(&mut self, element: Element) {
        self.trails.push(Trail {
            path: PenPath::new(element),
            fade_start: None,
        });
    }

    fn extend_last_stroke(&mut self, progress: BuilderProgress<Segment>) {
        if let Some(last) = self.trails.last_mut() {
            match progress {
                BuilderProgress::InProgress => {}
                BuilderProgress::EmitContinue(segments) | BuilderProgress::Finished(segments) => {
                    last.path.extend(segments);
                }
            };
        }
    }

    /// The trail being drawn starts fading.
    fn start_fade(&mut self, now: Instant) {
        if let Some(last) = self.trails.last_mut() {
            last.fade_start.get_or_insert(now);
        }
    }

    pub fn handle_event(
        &mut self,
        event: PenEvent,
        now: Instant,
        engine_view: &mut EngineViewMut,
    ) -> (EventResult<PenProgress>, WidgetFlags) {
        let widget_flags = WidgetFlags::default();

        let event_result = match (&mut self.state, &event) {
            (ToolsState::Idle, PenEvent::Down { element, .. }) => {
                self.add_new_stroke(*element);

                self.path_builder = Some(Box::new(PenPathCurvedBuilder::start(*element, now)));
                self.state = ToolsState::Active;

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::InProgress,
                }
            }
            (ToolsState::Idle, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::Idle,
            },
            (ToolsState::Active, PenEvent::Down { .. }) => {
                if let Some(builder) = &mut self.path_builder {
                    let builder_result = builder.handle_event(event, now, Constraints::default());

                    self.extend_last_stroke(builder_result.progress);
                }

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::InProgress,
                }
            }
            (ToolsState::Active, PenEvent::Up { .. }) => {
                if let Some(builder) = &mut self.path_builder {
                    let builder_result = builder.handle_event(event, now, Constraints::default());

                    self.extend_last_stroke(builder_result.progress);
                    self.start_fade(now);

                    engine_view.animation.claim_frame();
                }

                self.reset(false);

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::Finished,
                }
            }
            (ToolsState::Active, PenEvent::Proximity { .. }) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::InProgress,
            },
            (ToolsState::Active, PenEvent::KeyPressed { .. }) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::InProgress,
            },
            (ToolsState::Active, PenEvent::Cancel) => {
                self.reset(true);

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::Finished,
                }
            }
            (ToolsState::Active, PenEvent::Text { .. }) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::InProgress,
            },
        };

        (event_result, widget_flags)
    }

    pub fn handle_animation_frame(&mut self, engine_view: &mut EngineViewMut) {
        // Faded trails go; keep animating while others are fading.
        let now = Instant::now();
        self.trails.retain(|t| t.faded(now) < 1.0);
        if self.trails.iter().any(|t| t.fade_start.is_some()) {
            engine_view.animation.claim_frame();
        }
    }

    fn reset(&mut self, clear: bool) {
        self.state = ToolsState::Idle;
        self.path_builder = None;

        if clear {
            self.trails.clear();
        }
    }

    /// How opaque a trail is drawn (e-paper screens: no fading steps).
    fn opacity(trail: &Trail, now: Instant, optimize_epd: bool) -> u8 {
        if optimize_epd {
            u8::MAX
        } else {
            ((1.0 - trail.faded(now)) * 255.0) as u8
        }
    }
}

impl DrawableOnDoc for LaserTool {
    fn bounds_on_doc(&self, engine_view: &EngineView) -> Option<Aabb> {
        let now = Instant::now();
        let strokes = self.trails.iter().filter(|t| t.faded(now) < 1.0);

        strokes
            .fold(None, |acc: Option<Aabb>, trail| {
                let bounds = trail.path.bounds();

                match acc {
                    Some(acc) => Some(acc.merged(&bounds)),
                    None => Some(bounds),
                }
            })
            .map(|bounds| {
                bounds.extend_by(na::Vector2::repeat(
                    Self::OUTER_STROKE_WIDTH / engine_view.camera.total_zoom(),
                ))
            })
    }

    fn draw_on_doc(
        &self,
        cx: &mut piet_cairo::CairoRenderContext,
        engine_view: &EngineView,
    ) -> anyhow::Result<()> {
        cx.save().map_err(|e| anyhow::anyhow!("{e:?}"))?;

        let total_zoom = engine_view.camera.total_zoom();

        let now = Instant::now();
        for trail in &self.trails {
            let opacity = Self::opacity(trail, now, engine_view.config.optimize_epd);
            if opacity == 0 {
                continue;
            }
            let bez_path = trail.path.to_kurbo_flattened(0.5);

            cx.stroke_styled(
                &bez_path,
                &Self::OUTER_STROKE_COLOR.with_a8(opacity),
                Self::OUTER_STROKE_WIDTH / total_zoom,
                &LaserTool::STYLE,
            );

            cx.stroke_styled(
                &bez_path,
                &Self::INNER_STROKE_COLOR.with_a8(opacity),
                Self::INNER_STROKE_WIDTH / total_zoom,
                &LaserTool::STYLE,
            );
        }

        cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_trail_fades_on_its_own() {
        let start = Instant::now();
        let trail = |fade_start| Trail {
            path: PenPath::new(Element::new(na::vector![0.0, 0.0], 0.5)),
            fade_start,
        };
        let mut laser = LaserTool::default();
        laser.trails.push(trail(Some(start)));
        // A new trail is drawn 0.6 s later.
        let later = start + Duration::from_millis(600);
        laser.trails.push(trail(None));
        // The first keeps fading; the new one is fully there.
        let o = |t: &Trail, now| LaserTool::opacity(t, now, false);
        assert!(o(&laser.trails[0], later) < 110);
        assert_eq!(o(&laser.trails[1], later), 255);
        // After its second, the first is gone, the second still there.
        let after = start + Duration::from_millis(1100);
        assert_eq!(o(&laser.trails[0], after), 0);
        assert_eq!(o(&laser.trails[1], after), 255);
        // Lifting the pen starts only the new trail's fade.
        laser.start_fade(after);
        assert_eq!(laser.trails[0].fade_start, Some(start));
        assert_eq!(laser.trails[1].fade_start, Some(after));
    }
}
