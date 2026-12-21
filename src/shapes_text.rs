//! Tests for milestone M5: the Shapes and Text tools work end to end with
//! the settings the tool bar gives them. (The tools themselves are the
//! engine's shaper and typewriter; the tool bar is in `tools.rs`.)

#[cfg(test)]
mod tests {
    use crate::testutil::draw_stroke;
    use std::time::Instant;
    use vesper_compose::Color;
    use vesper_compose::builders::ShapeBuilderType;
    use vesper_compose::penevent::PenEvent;
    use vesper_compose::shapes::Shapeable;
    use vesper_engine::Engine;
    use vesper_engine::engine::EngineConfigShared;
    use vesper_engine::pens::PenStyle;
    use vesper_engine::strokes::Stroke;

    fn engine_with(config: &EngineConfigShared, pen: PenStyle) -> Engine {
        let mut engine = Engine::default();
        let _ = engine.install_config(config);
        let _ = engine.change_pen_style(pen);
        engine
    }

    fn strokes(engine: &Engine) -> Vec<Stroke> {
        engine
            .extract_document_content()
            .strokes
            .iter()
            .map(|s| (**s).clone())
            .collect()
    }

    /// Holding Shift with the pen draws a straight line from the start to
    /// the tip, whatever the pen did in between; near-level snaps level.
    #[test]
    fn shift_makes_the_pen_draw_straight_lines() {
        use crate::testutil::draw_stroke_holding;
        use vesper_compose::penevent::ModifierKey;
        let config = EngineConfigShared::default();
        let mut engine = engine_with(&config, PenStyle::Brush);
        let wobbly = [
            (100.0, 100.0),
            (150.0, 160.0),
            (220.0, 70.0),
            (300.0, 104.0),
        ];
        draw_stroke_holding(&mut engine, &wobbly, &[ModifierKey::KeyboardShift]);
        // And a freehand one without Shift, to compare.
        draw_stroke(&mut engine, &wobbly);
        let drawn = strokes(&engine);
        assert_eq!(drawn.len(), 2);
        let Stroke::BrushStroke(straight) = &drawn[0] else {
            panic!("not a pen stroke")
        };
        assert_eq!(straight.path.segments.len(), 1, "one straight piece");
        let start = straight.path.start.pos;
        let end = straight.path.segments[0].end().pos;
        assert_eq!(start, na::vector![100.0, 100.0]);
        // 300,104 is 1.1° off level: snapped onto it, same length.
        assert!((end.y - 100.0).abs() < 1e-9, "{end:?}");
        assert!((end.x - (100.0 + (200f64.powi(2) + 16.0).sqrt())).abs() < 1e-9);
        let Stroke::BrushStroke(freehand) = &drawn[1] else {
            panic!("not a pen stroke")
        };
        assert!(freehand.path.segments.len() > 10);
        // Each stroke is one undo step.
        let _ = engine.undo(Instant::now());
        let _ = engine.undo(Instant::now());
        assert!(strokes(&engine).is_empty());
    }

    #[test]
    fn rectangle_tool_draws_a_rectangle() {
        let config = EngineConfigShared::default();
        {
            let mut c = config.write();
            let shaper = &mut c.pens_config.shaper_config;
            shaper.builder_type = ShapeBuilderType::Rectangle;
            shaper.smooth_options.stroke_color = Some(Color::new(0.13, 0.40, 0.85, 1.0));
            shaper.smooth_options.stroke_width = 2.0;
        }
        let mut engine = engine_with(&config, PenStyle::Shaper);
        // Drag corner to corner, rest there, lift.
        draw_stroke(
            &mut engine,
            &[(100.0, 100.0), (300.0, 250.0), (300.0, 250.0)],
        );

        let strokes = strokes(&engine);
        assert_eq!(strokes.len(), 1);
        let Stroke::ShapeStroke(shape) = &strokes[0] else {
            panic!("expected a shape, got {:?}", strokes[0]);
        };
        let b = shape.bounds();
        // corner to corner, plus half the line width around it
        assert!(
            (b.mins.x - 99.0).abs() < 1.5 && (b.maxs.y - 251.0).abs() < 1.5,
            "{b:?}"
        );
    }

    #[test]
    fn typing_makes_a_text_box_in_our_font() {
        let config = EngineConfigShared::default();
        {
            let mut c = config.write();
            let style = &mut c.pens_config.typewriter_config.text_style;
            style.font_family = crate::fonts::DEFAULT_FONT.into();
            style.font_size = 16.0;
        }
        let mut engine = engine_with(&config, PenStyle::Typewriter);

        // A click starts a text box and asks for text input.
        draw_stroke(&mut engine, &[(200.0, 300.0), (200.0, 300.0)]);
        let _ = engine.handle_pen_event(
            PenEvent::Text {
                text: "Find the speed".into(),
            },
            None,
            Instant::now(),
        );
        let strokes = strokes(&engine);
        let Some(Stroke::TextStroke(text)) = strokes.first() else {
            panic!("expected a text box, got {strokes:?}");
        };
        assert_eq!(text.text, "Find the speed");
        assert_eq!(text.text_style.font_family, "Noto Sans");
        assert_eq!(text.text_style.font_size, 16.0);
    }

    #[test]
    fn pasted_text_becomes_a_text_box() {
        let config = EngineConfigShared::default();
        config
            .write()
            .pens_config
            .typewriter_config
            .text_style
            .font_family = crate::fonts::DEFAULT_FONT.into();
        let mut engine = engine_with(&config, PenStyle::Brush);
        let _ = engine.insert_text("Question 1".into(), Some(na::vector![50.0, 60.0]));
        // Pasting with the pen keeps the pen (see `Engine::insert_text`).
        assert_eq!(engine.current_pen_style(), PenStyle::Brush);
        let strokes = strokes(&engine);
        let Some(Stroke::TextStroke(text)) = strokes.first() else {
            panic!("expected a text box, got {strokes:?}");
        };
        assert_eq!(text.text, "Question 1");
    }
}
