use super::*;
use gtk4::glib;
use serde_json::json;
use slotmap::{SecondaryMap, SlotMap};
use std::sync::Arc;
use vesper_compose::penpath::{Element, Segment};
use vesper_compose::shapes::{
    Arrow, CubicBezier, Ellipse, Line, Polygon, Polyline, QuadraticBezier, Rectangle,
};
use vesper_compose::style::PressureCurve;
use vesper_compose::style::rough::RoughOptions;
use vesper_compose::style::rough::roughoptions::FillStyle;
use vesper_compose::style::smooth::{LineCap, LineStyle, SmoothOptions};
use vesper_compose::style::textured::{TexturedDotsDistribution, TexturedOptions};
use vesper_compose::{Color, PenPath, Shape, Style, Transform};
use vesper_engine::document::background::PatternStyle;
use vesper_engine::document::{Document, Layout};
use vesper_engine::image::ImageMemoryFormat;
use vesper_engine::pdftext::TextLine;
use vesper_engine::store::ChronoComponent;
use vesper_engine::store::chrono_comp::StrokeLayer;
use vesper_engine::strokes::textstroke::{
    FontStyle, RangedTextAttribute, TextAlignment, TextAttribute, TextStyle,
};
use vesper_engine::strokes::{
    BitmapImage, BrushStroke, ShapeStroke, Stroke, TextStroke, VectorImage,
};
use vesper_engine::{Camera, Image};

/// Everything the engine knows about a note that a file has to keep, as
/// the engine itself writes it out (so nothing can be overlooked): page
/// setup, view, and each stroke with its layer, in drawing order.
fn everything(snapshot: &EngineSnapshot) -> serde_json::Value {
    let mut strokes: Vec<_> = snapshot
        .stroke_components
        .iter()
        .map(|(key, stroke)| {
            let chrono = &snapshot.chrono_components[key];
            (
                chrono.t(),
                json!({ "layer": chrono.layer, "stroke": stroke }),
            )
        })
        .collect();
    strokes.sort_by_key(|(t, _)| *t);
    json!({
        "document": snapshot.document,
        "offset": [snapshot.camera.offset()[0], snapshot.camera.offset()[1]],
        "zoom": snapshot.camera.zoom(),
        "strokes": strokes.into_iter().map(|(_, s)| s).collect::<Vec<_>>(),
    })
}

/// A note with every kind of thing in it, with "awkward" numbers (more
/// decimals than are kept, half-way values, rotations).
fn sample_note() -> EngineSnapshot {
    let color = |r, g, b, a| Color::new(r, g, b, a);
    let moved = |x: f64, y: f64, angle: f64| {
        Transform::new_w_isometry(na::Isometry2::new(na::vector![x, y], angle))
    };
    let rect = |w: f64, h: f64, x: f64, y: f64| Rectangle {
        cuboid: p2d::shape::Cuboid::new(na::vector![w / 2.0, h / 2.0]),
        transform: moved(x, y, 0.0),
    };
    let element = |x: f64, y: f64, p: f64| Element::new(na::vector![x, y], p);

    let mut smooth = SmoothOptions {
        stroke_width: 2.34567,
        stroke_color: Some(color(0.12345, 0.5, 1.0, 1.0)),
        fill_color: Some(color(0.0, 0.0, 0.0, 0.25)),
        pressure_curve: PressureCurve::Cbrt,
        line_style: LineStyle::DashedNarrow,
        line_cap: LineCap::Rounded,
        ..Default::default()
    };
    smooth.update_piet_stroke_style();
    let textured = TexturedOptions {
        seed: Some(42),
        stroke_width: 6.0005,
        stroke_color: Some(color(0.3, 0.2, 0.1, 0.9)),
        density: 5.5,
        distribution: TexturedDotsDistribution::ReverseExponential,
        pressure_curve: PressureCurve::Pow3,
    };
    let rough = RoughOptions {
        stroke_color: Some(color(1.0, 0.0, 0.0, 1.0)),
        stroke_width: 1.5,
        fill_color: None,
        fill_style: FillStyle::Crosshatch,
        hachure_angle: -0.7123456,
        seed: Some(u64::MAX),
    };

    let pen = |style: Style| {
        Stroke::BrushStroke(BrushStroke::from_penpath(
            PenPath {
                start: element(10.00049, 20.0, 0.5),
                segments: vec![
                    Segment::LineTo {
                        end: element(30.123456, 25.5, 0.75),
                    },
                    Segment::QuadBezTo {
                        cp: na::vector![40.0, 30.0],
                        end: element(50.0, 35.0, 1.0),
                    },
                    Segment::CubBezTo {
                        cp1: na::vector![60.0, 40.0],
                        cp2: na::vector![70.0, 45.0],
                        end: element(80.0, -50.25, 0.0),
                    },
                ],
            },
            style,
        ))
    };
    let shape = |shape: Shape, style: Style| Stroke::ShapeStroke(ShapeStroke::new(shape, style));

    let mut text_style = TextStyle::default();
    text_style.font_family = "serif".into();
    text_style.font_size = 17.123456;
    text_style.font_weight = 300;
    text_style.font_style = FontStyle::Italic;
    text_style.color = color(0.2, 0.4, 0.6, 1.0);
    text_style.alignment = TextAlignment::Center;
    text_style.ranged_text_attributes = vec![
        ranged(0..5, TextAttribute::FontFamily("Virgil".into())),
        ranged(1..2, TextAttribute::FontSize(30.5)),
        ranged(2..3, TextAttribute::FontWeight(700)),
        ranged(3..4, TextAttribute::TextColor(color(1.0, 0.5, 0.0, 1.0))),
        ranged(4..9, TextAttribute::Style(FontStyle::Regular)),
        ranged(5..6, TextAttribute::Underline(true)),
        ranged(6..12, TextAttribute::Strikethrough(false)),
    ];
    text_style.set_max_width(Some(300.123456));
    let text_lines = vec![TextLine {
        top: 101.5,
        bottom: 112.25,
        glyphs: vec![[10.0, 15.5], [15.5, 21.125]],
    }];

    let strokes = vec![
        (StrokeLayer::UserLayer(0), pen(Style::Smooth(smooth.clone()))),
        (StrokeLayer::UserLayer(0), pen(Style::Textured(textured))),
        (
            StrokeLayer::UserLayer(3),
            shape(
                Shape::Line(Line {
                    start: na::vector![0.0, 0.0],
                    end: na::vector![1.2345678, 9.0],
                }),
                Style::Smooth(smooth.clone()),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            shape(
                Shape::Arrow(Arrow {
                    start: na::vector![1.000001, 2.0],
                    tip: na::vector![3.333333333, 4.0],
                }),
                Style::Rough(rough.clone()),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            shape(
                Shape::Rectangle(Rectangle {
                    cuboid: p2d::shape::Cuboid::new(na::vector![0.0004, 10.0005]),
                    transform: moved(100.0, 50.0, 0.3),
                }),
                Style::Rough(rough.clone()),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            shape(
                Shape::Ellipse(Ellipse {
                    radii: na::vector![20.0, 10.5],
                    transform: moved(5.0, 6.0, 1.0),
                }),
                Style::Smooth(smooth.clone()),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            shape(
                Shape::QuadraticBezier(QuadraticBezier {
                    start: na::vector![0.0, 0.0],
                    cp: na::vector![5.0, 10.0],
                    end: na::vector![10.0, 0.0],
                }),
                Style::Smooth(smooth.clone()),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            shape(
                Shape::CubicBezier(CubicBezier {
                    start: na::vector![0.0, 0.0],
                    cp1: na::vector![1.0, 5.0],
                    cp2: na::vector![9.0, 5.0],
                    end: na::vector![10.0, 0.0],
                }),
                Style::Smooth(smooth.clone()),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            shape(
                Shape::Polyline(Polyline {
                    start: na::vector![0.0, 0.0],
                    path: vec![na::vector![1.5, 2.25], na::vector![3.0, 0.1234567]],
                }),
                Style::Smooth(smooth.clone()),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            shape(
                Shape::Polygon(Polygon {
                    start: na::vector![0.0, 0.0],
                    path: vec![na::vector![4.0, 0.0], na::vector![2.0, 3.0]],
                }),
                Style::Rough(rough),
            ),
        ),
        (
            StrokeLayer::UserLayer(0),
            Stroke::TextStroke(TextStroke {
                text: "Hellö wörld ✓\nnext line".into(),
                transform: moved(12.34567, 89.0, 0.0),
                text_style,
            }),
        ),
        (StrokeLayer::Highlighter, pen(Style::Smooth(smooth))),
        (
            StrokeLayer::Document,
            Stroke::VectorImage(VectorImage {
                svg_data: r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="5" height="5"/></svg>"#.into(),
                intrinsic_size: na::vector![595.2756, 841.8898],
                rectangle: rect(595.2756, 841.8898, 300.0, 420.0),
                text_lines: text_lines.clone(),
            }),
        ),
        (
            StrokeLayer::Image,
            Stroke::BitmapImage(BitmapImage {
                image: Image {
                    // 2×2 pixels, premultiplied, one see-through
                    data: glib::Bytes::from_owned(vec![
                        255, 0, 0, 255, 0, 128, 0, 128, 0, 0, 255, 255, 0, 0, 0, 0,
                    ]),
                    rect: rect(20.0, 20.0, 10.0, 10.0),
                    pixel_width: 2,
                    pixel_height: 2,
                    memory_format: ImageMemoryFormat::R8g8b8a8Premultiplied,
                },
                rectangle: rect(20.0, 20.0, 10.0, 10.0),
                text_lines,
            }),
        ),
    ];

    let mut stroke_components = SlotMap::with_key();
    let mut chrono_components = SecondaryMap::new();
    for (i, (layer, stroke)) in strokes.into_iter().enumerate() {
        let key = stroke_components.insert(Arc::new(stroke));
        // Not 1, 2, 3...: only the order matters.
        chrono_components.insert(
            key,
            Arc::new(ChronoComponent::new(10 + 3 * i as u32, layer)),
        );
    }

    let mut document = Document::default();
    document.config.layout = Layout::FixedSize;
    document.config.format.set_width(793.7007);
    document.config.format.set_height(1122.5197);
    document.config.format.set_dpi(96.0);
    document.config.format.show_borders = false;
    document.config.background.pattern = PatternStyle::IsometricDots;
    document.config.background.pattern_size = na::vector![32.0, 32.0];
    document.config.background.color = color(1.0, 0.98, 0.9, 1.0);
    document.height = 2245.0394;

    EngineSnapshot {
        document,
        camera: Camera::default()
            .with_offset(na::vector![-12.345678, 300.25])
            .with_zoom(1.75),
        stroke_components: Arc::new(stroke_components),
        chrono_components: Arc::new(chrono_components),
        chrono_counter: 100,
    }
}

fn ranged(range: std::ops::Range<usize>, attribute: TextAttribute) -> RangedTextAttribute {
    RangedTextAttribute { range, attribute }
}

#[test]
fn saving_and_opening_keeps_everything() {
    let note = sample_note();
    let bytes = to_bytes(&note).unwrap();
    let opened = from_bytes(&bytes).unwrap();
    assert_eq!(everything(&opened), everything(&note));
    // And again: a note that was opened and saved stays the same.
    let again = from_bytes(&to_bytes(&opened).unwrap()).unwrap();
    assert_eq!(everything(&again), everything(&note));
}

#[test]
fn the_file_is_a_zip_with_the_note_and_its_pictures() {
    let bytes = to_bytes(&sample_note()).unwrap();
    // `mimetype` comes first, uncompressed, so its text sits at byte 38
    // (like OpenDocument files): programs can recognise the file.
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(&bytes[38..38 + MIME_TYPE.len()], MIME_TYPE.as_bytes());
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let names: Vec<_> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    assert_eq!(
        names,
        ["mimetype", "note.json", "images/1.svg", "images/2.png"]
    );
    let svg = read_file(&mut zip, "images/1.svg").unwrap();
    assert!(svg.starts_with(b"<svg"));
    let json: serde_json::Value =
        serde_json::from_slice(&read_file(&mut zip, "note.json").unwrap()).unwrap();
    assert_eq!(json["format"], "vesper-note");
    assert_eq!(json["version"], 1);
    assert_eq!(json["items"].as_array().unwrap().len(), 14);
}

/// The exact JSON of a small note. If this test fails, the file layout
/// changed: old notes may no longer open. Only add fields (with a default),
/// and update docs/vspr-format.md.
#[test]
fn the_layout_stays_the_same() {
    let mut note = sample_note();
    let first = note
        .stroke_components
        .iter()
        .min_by_key(|(k, _)| note.chrono_components[*k].t());
    let (key, _) = first.unwrap();
    // Keep only the first pen stroke.
    let strokes = Arc::make_mut(&mut note.stroke_components);
    strokes.retain(|k, _| k == key);
    let (note_json, _) = convert::to_note(&note).unwrap();
    let mut value = serde_json::to_value(&note_json).unwrap();
    value["saved_by"] = json!("Vesper");
    assert_eq!(
        value,
        json!({
            "format": "vesper-note",
            "version": 1,
            "saved_by": "Vesper",
            "page": {
                "layout": "fixed_pages",
                "size": [793.701, 1122.52],
                "dpi": 96.0,
                "border_color": note_json.page.border_color,
                "show_borders": false,
                "show_origin": note_json.page.show_origin,
                "background": {
                    "color": [1.0, 0.98, 0.9, 1.0],
                    "pattern": "isometric_dots",
                    "pattern_size": [32.0, 32.0],
                    "pattern_color": note_json.page.background.pattern_color,
                },
            },
            "bounds": {"x": 0.0, "y": 0.0, "width": note_json.bounds.width, "height": 2245.039},
            "view": {"offset": [-12.345678, 300.25], "zoom": 1.75},
            "items": [{
                "layer": "ink",
                "type": "pen",
                "style": {
                    "kind": "smooth",
                    "width": 2.346,
                    "color": [0.123, 0.5, 1.0, 1.0],
                    "fill": [0.0, 0.0, 0.0, 0.25],
                    "pressure": "cubic_root",
                    "line": "dashed_narrow",
                    "cap": "rounded",
                },
                "path": [
                    [10.0, 20.0, 0.5],
                    [30.123, 25.5, 0.75],
                    [40.0, 30.0, 50.0, 35.0, 1.0],
                    [60.0, 40.0, 70.0, 45.0, 80.0, -50.25, 0.0],
                ],
            }],
        })
    );
}

#[test]
fn a_note_from_a_newer_vesper_is_refused_clearly() {
    let bytes = to_bytes(&EngineSnapshot::default()).unwrap();
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let mut json: serde_json::Value =
        serde_json::from_slice(&read_file(&mut zip, "note.json").unwrap()).unwrap();
    json["version"] = json!(2);
    json["something_new"] = json!({"a": 1});
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    out.start_file("mimetype", SimpleFileOptions::default())
        .unwrap();
    out.write_all(MIME_TYPE.as_bytes()).unwrap();
    out.start_file("note.json", SimpleFileOptions::default())
        .unwrap();
    out.write_all(&serde_json::to_vec(&json).unwrap()).unwrap();
    let bytes = out.finish().unwrap().into_inner();

    let error = from_bytes(&bytes).unwrap_err().to_string();
    assert!(error.contains("newer version of Vesper"), "{error}");
}

#[test]
fn other_files_are_refused() {
    for bytes in [&b"hello"[..], b"", b"PK\x03\x04 broken"] {
        let error = from_bytes(bytes).unwrap_err().to_string();
        assert_eq!(error, "it is not a Vesper note");
    }
    // A zip, but not a note.
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    out.start_file("note.json", SimpleFileOptions::default())
        .unwrap();
    out.write_all(br#"{"format": "something-else", "version": 1}"#)
        .unwrap();
    let error = from_bytes(&out.finish().unwrap().into_inner())
        .unwrap_err()
        .to_string();
    assert_eq!(error, "it is not a Vesper note");
}

#[test]
fn a_missing_picture_is_reported() {
    let bytes = to_bytes(&sample_note()).unwrap();
    // Copy the zip without images/2.png.
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for name in ["mimetype", "note.json", "images/1.svg"] {
        out.start_file(name, SimpleFileOptions::default()).unwrap();
        out.write_all(&read_file(&mut zip, name).unwrap()).unwrap();
    }
    let error = format!(
        "{:#}",
        from_bytes(&out.finish().unwrap().into_inner()).unwrap_err()
    );
    assert!(error.contains("images/2.png is missing"), "{error}");
}

/// An Rnote note imports with everything in it, and then saves as `.vspr`
/// without losing anything.
#[test]
fn rnote_notes_import_completely() {
    let note = sample_note();
    let mut engine = vesper_engine::Engine::default();
    let _ = engine.load_snapshot(note);
    let rnote = crate::testutil::block_on(engine.save_as_rnote_bytes("t.rnote".into()))
        .unwrap()
        .unwrap();
    let imported = crate::testutil::block_on(import_rnote(rnote)).unwrap();
    let opened = from_bytes(&to_bytes(&imported).unwrap()).unwrap();
    assert_eq!(everything(&opened), everything(&imported));
    assert_eq!(
        everything(&opened)["strokes"],
        everything(&sample_note())["strokes"]
    );
}

/// Check real Rnote notes (read only, nothing is written there):
/// `VESPER_CHECK_RNOTE=/path/to/folder cargo test real_rnote -- --ignored --nocapture`
#[test]
#[ignore]
fn real_rnote_notes_convert_completely() {
    let dir = std::env::var("VESPER_CHECK_RNOTE").expect("set VESPER_CHECK_RNOTE to a folder");
    let mut checked = 0;
    for entry in walk(std::path::Path::new(&dir)) {
        let rnote = std::fs::read(&entry).unwrap();
        let started = std::time::Instant::now();
        let imported = crate::testutil::block_on(import_rnote(rnote.clone()))
            .unwrap_or_else(|e| panic!("{}: {e:#}", entry.display()));
        let read = started.elapsed();
        let started = std::time::Instant::now();
        let vspr = to_bytes(&imported).unwrap();
        let saved = started.elapsed();
        let started = std::time::Instant::now();
        let opened = from_bytes(&vspr).unwrap();
        let opened_in = started.elapsed();
        assert_eq!(
            everything(&opened),
            everything(&imported),
            "{}",
            entry.display()
        );
        println!(
            "ok {:>4} items  rnote {:>9} B  vspr {:>9} B  import {:>4} ms  save {:>4} ms  open {:>4} ms  {}",
            imported.stroke_components.len(),
            rnote.len(),
            vspr.len(),
            read.as_millis(),
            saved.as_millis(),
            opened_in.as_millis(),
            entry.display()
        );
        checked += 1;
    }
    println!("{checked} notes checked");
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else if is_rnote(&path) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// The note as it appears in a window of `size` (at its saved view),
/// drawn offscreen: RGBA pixels.
fn render(snapshot: EngineSnapshot, size: (f64, f64)) -> (gtk4::gdk::Texture, Vec<u8>) {
    use gtk4::{gdk, gsk, prelude::*};
    use std::time::Duration;
    let mut engine = vesper_engine::Engine::default();
    let _ = engine.install_config(&vesper_engine::engine::EngineConfigShared::default());
    let mut tasks = engine.take_engine_tasks_rx().unwrap();
    // Load, then get the window's size, like the canvas does: drawings
    // started for the file's view must still end up complete.
    let _ = engine.load_snapshot(snapshot);
    let _ = engine.camera.set_size(na::vector![size.0, size.1]);
    // Strokes are drawn from pictures made in the background: wait for all.
    let _ = engine.clear_rendering();
    let _ = engine.update_rendering_current_viewport();
    while let Ok(Some(task)) = crate::testutil::block_on(glib::future_with_timeout(
        Duration::from_millis(500),
        tasks.recv(),
    )) {
        let _ = engine.handle_engine_task(task);
    }
    let snapshot = gtk4::Snapshot::new();
    let bounds = p2d::bounding_volume::Aabb::new(na::point![0.0, 0.0], na::point![size.0, size.1]);
    engine.draw_to_gtk_snapshot(&snapshot, bounds).unwrap();
    let node = snapshot.to_node().unwrap();
    let renderer = gsk::GLRenderer::new();
    renderer
        .realize_for_display(&gdk::Display::default().unwrap())
        .unwrap();
    let viewport = gtk4::graphene::Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
    let texture = renderer.render_texture(node, Some(&viewport));
    renderer.unrealize();
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, _stride) = downloader.download_bytes();
    (texture, bytes.to_vec())
}

/// Pixels that are not white-ish paper: to make sure a render shows
/// something.
fn inked(pixels: &[u8]) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] < 200 || p[1] < 200 || p[2] < 200)
        .count()
}

#[test]
fn a_saved_and_opened_note_looks_exactly_the_same() {
    gtk4::test_synced(|| {
        let (_, before) = render(sample_note(), (800.0, 600.0));
        let opened = from_bytes(&to_bytes(&sample_note()).unwrap()).unwrap();
        let (_, after) = render(opened, (800.0, 600.0));
        assert!(
            inked(&before) > 1000,
            "the sample note should show something"
        );
        assert!(before == after, "the pictures differ");
    });
}

/// Like `real_rnote_notes_convert_completely`, but compares how the notes
/// look. `VESPER_RENDER_OUT=/some/folder` also saves the pictures there.
#[test]
#[ignore]
fn real_rnote_notes_look_exactly_the_same() {
    let dir = std::env::var("VESPER_CHECK_RNOTE").expect("set VESPER_CHECK_RNOTE to a folder");
    let out = std::env::var("VESPER_RENDER_OUT").ok();
    gtk4::test_synced(move || {
        for path in walk(std::path::Path::new(&dir)) {
            let rnote = std::fs::read(&path).unwrap();
            let imported = crate::testutil::block_on(import_rnote(rnote)).unwrap();
            let opened = from_bytes(&to_bytes(&imported).unwrap()).unwrap();
            let (texture, before) = render(imported, (1200.0, 1600.0));
            let (_, after) = render(opened, (1200.0, 1600.0));
            if let Some(out) = &out {
                use gtk4::prelude::TextureExt;
                let name = path.file_stem().unwrap().to_string_lossy();
                texture.save_to_png(format!("{out}/{name}.png")).unwrap();
            }
            println!(
                "{} {} inked pixels  {}",
                if before == after { "same" } else { "DIFFERENT" },
                inked(&before),
                path.display()
            );
            assert!(before == after, "{} looks different", path.display());
        }
    });
}
