//! The OneNote-style highlighter (milestone M4b).
//!
//! **Even color, text stays readable.** Highlights are drawn by the engine
//! (patched, see `crates/ENGINE.md`) as one group combined with
//! *multiply* onto the paper and PDF below: yellow on white stays yellow,
//! black text stays black, and overlapping highlights don't get darker.
//! Pen ink is drawn on top. Exports (PDF, PNG) use the same rule.

#[cfg(test)]
mod tests {
    use crate::testutil::{block_on, draw_stroke, draw_stroke_holding, tiny_pdf};
    use gtk4::prelude::*;
    use gtk4::{gdk, glib, gsk};
    use std::time::Duration;
    use vesper_compose::Color;
    use vesper_compose::penevent::ModifierKey;
    use vesper_compose::shapes::Shapeable;
    use vesper_engine::Engine;
    use vesper_engine::engine::EngineConfigShared;
    use vesper_engine::engine::export::{DocPagesExportFormat, DocPagesExportPrefs};
    use vesper_engine::pens::PenStyle;
    use vesper_engine::pens::pensconfig::brushconfig::BrushStyle;
    use vesper_engine::strokes::Stroke;
    use vesper_engine::strokes::resize::ImageSizeOption;

    const YELLOW: (f64, f64, f64) = (1.0, 0.93, 0.0);

    /// The PDF note below with two overlapping yellow highlights over its
    /// first line, both running past the text (so they stay as drawn), and
    /// a black pen line crossing them at x = 500.
    fn note_with_highlights() -> Engine {
        let (mut engine, config) = note_with_pdf();
        use_highlighter(&mut engine, &config, true);
        draw_stroke(&mut engine, &[(120.0, 148.0), (400.0, 148.0)]);
        draw_stroke(&mut engine, &[(300.0, 148.0), (600.0, 148.0)]);
        use_highlighter(&mut engine, &config, false);
        draw_stroke(&mut engine, &[(500.0, 100.0), (500.0, 200.0)]);
        engine
    }

    /// A note made from a 1-page PDF with 5 text lines. Line 1 ("Page 1
    /// line 1") is at about x 136..290, y 132..161; each next line is 45
    /// lower.
    fn note_with_pdf() -> (Engine, EngineConfigShared) {
        let config = EngineConfigShared::default();
        {
            let mut c = config.write();
            let prefs = &mut c.import_prefs.pdf_import_prefs;
            prefs.page_width_perc = 100.0;
            prefs.adjust_document = true;
        }
        let mut engine = Engine::default();
        let _ = engine.install_config(&config);
        let receiver =
            engine.generate_pdf_pages_from_bytes(tiny_pdf(1), na::vector![0.0, 0.0], None, None);
        let pages = block_on(receiver).unwrap().unwrap();
        let _ = engine.import_generated_content(pages, true);
        (engine, config)
    }

    fn use_highlighter(engine: &mut Engine, config: &EngineConfigShared, highlighter: bool) {
        {
            let mut c = config.write();
            let brush = &mut c.pens_config.brush_config;
            if highlighter {
                brush.style = BrushStyle::Marker;
                brush.marker_options.stroke_color =
                    Some(Color::new(YELLOW.0, YELLOW.1, YELLOW.2, 1.0));
                brush.marker_options.stroke_width = 30.0;
            } else {
                brush.style = BrushStyle::Solid;
                brush.solid_options.stroke_color = Some(Color::BLACK);
                brush.solid_options.stroke_width = 4.0;
            }
        }
        let _ = engine.change_pen_style(PenStyle::Brush);
    }

    /// The pixels of a picture, and where a point of the note is on it.
    struct Picture {
        width: usize,
        rgba: Vec<u8>,
        to_pixel: Box<dyn Fn(f64, f64) -> (usize, usize)>,
    }

    impl Picture {
        fn new(texture: &gdk::Texture, to_pixel: Box<dyn Fn(f64, f64) -> (usize, usize)>) -> Self {
            let (width, height) = (texture.width() as usize, texture.height() as usize);
            let mut downloader = gdk::TextureDownloader::new(texture);
            downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
            let (bytes, stride) = downloader.download_bytes();
            let rgba = bytes
                .chunks(stride)
                .take(height)
                .flat_map(|row| row[..width * 4].to_vec())
                .collect();
            Self {
                width,
                rgba,
                to_pixel,
            }
        }

        /// The color at a point of the note.
        fn at(&self, x: f64, y: f64) -> [u8; 3] {
            let (px, py) = (self.to_pixel)(x, y);
            let i = (py * self.width + px) * 4;
            [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
        }
    }

    fn close(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 6)
    }

    fn check_highlights(picture: &Picture) {
        let yellow = [255, (YELLOW.1 * 255.0).round() as u8, 0];

        // 1. Text under a highlight stays dark (it would be yellow if the
        //    highlight were painted over it).
        let darkest = (130..360)
            .flat_map(|x| (138..158).map(move |y| (x as f64, y as f64)))
            .map(|(x, y)| picture.at(x, y).iter().map(|&c| c as u32).sum::<u32>())
            .min()
            .unwrap();
        assert!(
            darkest < 150,
            "text under the highlight is hidden (darkest sum {darkest})"
        );

        // 2. A highlight alone (no text there) and where the two overlap:
        //    the same yellow.
        let single = picture.at(590.0, 160.0);
        let overlap = picture.at(350.0, 160.0);
        assert!(close(single, yellow), "highlight is yellow, got {single:?}");
        assert!(
            close(overlap, single),
            "overlap {overlap:?} is darker than {single:?}"
        );

        // 3. Pen ink on top of the highlight stays black.
        let ink = picture.at(500.0, 160.0);
        assert!(ink.iter().all(|&c| c < 60), "ink stays black, got {ink:?}");
    }

    /// Page 1 exported as a picture at 100 %.
    fn export_first_page(engine: &Engine) -> Picture {
        let prefs = DocPagesExportPrefs {
            export_format: DocPagesExportFormat::Png,
            bitmap_scalefactor: 1.0,
            ..Default::default()
        };
        let pages = block_on(engine.export_doc_pages(Some(prefs)))
            .unwrap()
            .unwrap();
        let texture = gdk::Texture::from_bytes(&glib::Bytes::from(&pages[0])).unwrap();
        // The page starts at the note's origin (page exports have no margin).
        Picture::new(&texture, Box::new(|x, y| (x as usize, y as usize)))
    }

    #[test]
    fn exported_highlights_keep_text_readable_and_even() {
        check_highlights(&export_first_page(&note_with_highlights()));
    }

    /// Copy & paste (and the clipboard's JSON) must keep highlights as
    /// highlights, else pasted ones would cover the text again.
    #[test]
    fn pasted_highlights_stay_highlights() {
        let content = note_with_highlights().extract_document_content();
        assert_eq!(content.highlighters.iter().filter(|&&h| h).count(), 2);
        let json = serde_json::to_string(&content).unwrap();

        let mut engine = Engine::default();
        let _ = engine.insert_stroke_content(
            serde_json::from_str(&json).unwrap(),
            na::vector![0.0, 0.0],
            ImageSizeOption::RespectOriginalSize,
        );
        check_highlights(&export_first_page(&engine));
    }

    /// The same, drawn the way the canvas draws on screen (GTK render nodes
    /// with a multiply blend), rendered offscreen.
    #[test]
    fn highlights_on_screen_keep_text_readable_and_even() {
        gtk4::test_synced(|| {
            let mut engine = note_with_highlights();
            let (w, h) = (900.0, 400.0);
            let _ = engine.camera.set_size(na::vector![w, h]);

            // Strokes are drawn from pictures made in the background: start
            // over for this view size, then wait until they are all made.
            let mut tasks = engine.take_engine_tasks_rx().unwrap();
            let _ = engine.clear_rendering();
            let _ = engine.update_rendering_current_viewport();
            while let Ok(Some(task)) = block_on(glib::future_with_timeout(
                Duration::from_millis(500),
                tasks.recv(),
            )) {
                let _ = engine.handle_engine_task(task);
            }

            let snapshot = gtk4::Snapshot::new();
            let bounds = p2d::bounding_volume::Aabb::new(na::point![0.0, 0.0], na::point![w, h]);
            engine.draw_to_gtk_snapshot(&snapshot, bounds).unwrap();
            let node = snapshot.to_node().unwrap();
            let renderer = gsk::GLRenderer::new();
            renderer
                .realize_for_display(&gdk::Display::default().unwrap())
                .unwrap();
            let viewport = gtk4::graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
            let texture = renderer.render_texture(node, Some(&viewport));
            renderer.unrealize();

            let transform = engine.camera.transform();
            let to_pixel = Box::new(move |x: f64, y: f64| {
                let p = transform.transform_point(&na::point![x, y]);
                (p.x.round() as usize, p.y.round() as usize)
            });
            check_highlights(&Picture::new(&texture, to_pixel));
        });
    }

    /// What the highlighter left on the note: (snapped rectangles,
    /// freehand strokes).
    fn highlights(engine: &Engine) -> (Vec<p2d::bounding_volume::Aabb>, usize) {
        let strokes = engine.extract_document_content().strokes;
        let rects = strokes
            .iter()
            .filter(|s| matches!(***s, Stroke::ShapeStroke(_)))
            .map(|s| s.bounds())
            .collect();
        let freehand = strokes
            .iter()
            .filter(|s| matches!(***s, Stroke::BrushStroke(_)))
            .count();
        (rects, freehand)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 6.0
    }

    #[test]
    fn pdf_import_reads_the_text_lines() {
        let (engine, _) = note_with_pdf();
        let strokes = engine.extract_document_content().strokes;
        let Some(Stroke::VectorImage(page)) = strokes.first().map(|s| &**s) else {
            panic!("the PDF page is the first stroke");
        };
        assert_eq!(page.text_lines.len(), 5);
        // "Page 1 line 1" has 10 letters (spaces don't count).
        assert_eq!(page.text_lines[0].glyphs.len(), 10);
    }

    #[test]
    fn highlight_over_text_snaps_to_it() {
        let (mut engine, config) = note_with_pdf();
        use_highlighter(&mut engine, &config, true);

        // A wobbly line over "1 line" of the first line.
        draw_stroke(
            &mut engine,
            &[(185.0, 152.0), (230.0, 141.0), (265.0, 150.0)],
        );
        let (rects, freehand) = highlights(&engine);
        assert_eq!(freehand, 0);
        assert_eq!(rects.len(), 1);
        let r = rects[0];
        assert!(near(r.mins.y, 132.0) && near(r.maxs.y, 161.0), "{r:?}");
        assert!(
            r.mins.x > 140.0 && r.maxs.x < 285.0,
            "only part of the line: {r:?}"
        );

        // From the middle of line 2 down into line 3: two rectangles.
        draw_stroke(&mut engine, &[(220.0, 195.0), (180.0, 240.0)]);
        let (rects, freehand) = highlights(&engine);
        assert_eq!((rects.len(), freehand), (3, 0));
        // Line 2 is covered to its end, line 3 from its start.
        assert!(near(rects[1].maxs.x, 290.0) && near(rects[1].mins.y, 177.0));
        assert!(near(rects[2].mins.x, 136.0) && near(rects[2].mins.y, 222.0));
    }

    #[test]
    fn underline_and_strike_through_snap_to_the_text_as_ink() {
        use vesper_engine::pens::pensconfig::brushconfig::TextMark;
        let (mut engine, config) = note_with_pdf();
        use_highlighter(&mut engine, &config, true);
        let red = Color::new(0.88, 0.11, 0.14, 1.0);
        let mark = |engine: &mut Engine, mark: TextMark, points: &[(f64, f64)]| {
            {
                let mut c = config.write();
                let brush = &mut c.pens_config.brush_config;
                brush.text_mark = mark;
                brush.marker_options.stroke_color = Some(red);
                brush.marker_options.stroke_width = 2.0;
            }
            draw_stroke(engine, points);
        };

        // Line 1 (y 132..161): letters from 0.22 em below the baseline to
        // 0.88 em above it, so the baseline is at about y 155.
        mark(
            &mut engine,
            TextMark::Underline,
            &[(185.0, 156.0), (265.0, 158.0)],
        );
        // Line 2 (y 177..206), through its middle.
        mark(
            &mut engine,
            TextMark::StrikeThrough,
            &[(150.0, 192.0), (280.0, 190.0)],
        );

        let content = engine.extract_document_content();
        let lines: Vec<_> = content
            .strokes
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(***s, Stroke::ShapeStroke(_)))
            .collect();
        assert_eq!(lines.len(), 2, "one line each");
        assert_eq!(highlights(&engine).1, 0, "the drawn strokes are gone");
        for (i, stroke) in &lines {
            // Ink, not highlights: drawn on top, not blended.
            assert!(!content.highlighters.get(*i).copied().unwrap_or(false));
            let Stroke::ShapeStroke(shape) = &***stroke else {
                unreachable!()
            };
            let vesper_compose::Style::Smooth(style) = &shape.style else {
                panic!("solid")
            };
            assert_eq!(style.fill_color, Some(red));
        }
        let under = lines[0].1.bounds();
        let thickness = under.maxs.y - under.mins.y;
        assert!((1.0..3.0).contains(&thickness), "thin: {under:?}");
        assert!(
            near((under.mins.y + under.maxs.y) / 2.0, 158.0),
            "{under:?}"
        );
        assert!(under.mins.x > 140.0 && under.maxs.x < 285.0, "{under:?}");
        let strike = lines[1].1.bounds();
        assert!(
            near((strike.mins.y + strike.maxs.y) / 2.0, 193.0),
            "{strike:?}"
        );
        // The letters it went over (from x 150 to 280).
        assert!(strike.mins.x > 145.0 && strike.maxs.x < 285.0, "{strike:?}");

        // One undo removes an underline again.
        let _ = engine.undo(std::time::Instant::now());
        assert_eq!(highlights(&engine).0.len(), 1);
    }

    #[test]
    fn with_the_shift_setting_only_shift_snaps() {
        use vesper_engine::pens::pensconfig::brushconfig::TextSnap;
        let (mut engine, config) = note_with_pdf();
        use_highlighter(&mut engine, &config, true);
        config.write().pens_config.brush_config.text_snap = TextSnap::WithShift;
        // Without Shift: as drawn.
        draw_stroke(&mut engine, &[(185.0, 152.0), (265.0, 150.0)]);
        assert_eq!(highlights(&engine), (vec![], 1));
        // With Shift: straight, then snapped onto line 2.
        draw_stroke_holding(
            &mut engine,
            &[(150.0, 195.0), (200.0, 185.0), (280.0, 192.0)],
            &[ModifierKey::KeyboardShift],
        );
        let (rects, freehand) = highlights(&engine);
        assert_eq!((rects.len(), freehand), (1, 1));
        assert!(near(rects[0].mins.y, 177.0), "{:?}", rects[0]);
    }

    #[test]
    fn alt_or_no_text_keeps_the_highlight_freehand() {
        let (mut engine, config) = note_with_pdf();
        use_highlighter(&mut engine, &config, true);
        draw_stroke_holding(
            &mut engine,
            &[(185.0, 152.0), (265.0, 150.0)],
            &[ModifierKey::KeyboardAlt],
        );
        draw_stroke(&mut engine, &[(185.0, 600.0), (265.0, 600.0)]);
        assert_eq!(highlights(&engine), (vec![], 2));
    }

    #[test]
    fn snapping_still_works_after_saving_and_opening() {
        let (engine, _) = note_with_pdf();
        let bytes = crate::notefile::to_bytes(&engine.take_snapshot()).unwrap();
        let snapshot = crate::notefile::from_bytes(&bytes).unwrap();
        let mut engine = Engine::default();
        let config = EngineConfigShared::default();
        let _ = engine.install_config(&config);
        let _ = engine.load_snapshot(snapshot);

        use_highlighter(&mut engine, &config, true);
        draw_stroke(&mut engine, &[(185.0, 152.0), (265.0, 150.0)]);
        assert_eq!(highlights(&engine).0.len(), 1);
    }
}
