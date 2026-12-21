//! Converting between the engine's note (an `EngineSnapshot`) and the
//! `.vspr` layout in `schema.rs`.
//!
//! This is the only code that knows both sides. When the engine changes,
//! this file follows, and `schema.rs` (what is in users' files) stays.
//!
//! Numbers are rounded to 3 decimals exactly where the engine itself
//! rounds them when it copies a note (a thousandth of a pixel), and kept
//! as they are elsewhere, so saving and opening gives back the same note.

use super::schema as s;
use anyhow::{Context, bail};
use gtk4::glib;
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
use vesper_engine::document::{Background, Document, DocumentConfig, Format, Layout};
use vesper_engine::engine::EngineSnapshot;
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

/// A file that goes into the zip next to `note.json`.
pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
    /// Already compressed (PNG): store it as it is.
    pub compressed: bool,
}

// --- Engine → file --------------------------------------------------------

/// Describe the note in `snapshot` for saving. Pictures and SVG drawings
/// become separate files.
pub fn to_note(snapshot: &EngineSnapshot) -> anyhow::Result<(s::Note, Vec<File>)> {
    let doc = &snapshot.document;
    let config = &doc.config;
    let format = &config.format;
    let background = &config.background;
    let page = s::Page {
        layout: match config.layout {
            Layout::FixedSize => s::Layout::FixedPages,
            Layout::ContinuousVertical => s::Layout::Continuous,
            Layout::SemiInfinite => s::Layout::SemiInfinite,
            Layout::Infinite => s::Layout::Infinite,
        },
        size: [r(format.width()), r(format.height())],
        dpi: r(format.dpi()),
        border_color: rgba(format.border_color),
        show_borders: format.show_borders,
        show_origin: format.show_origin_indicator,
        background: s::Background {
            color: rgba(background.color),
            pattern: match background.pattern {
                PatternStyle::None => s::Pattern::None,
                PatternStyle::Lines => s::Pattern::Lines,
                PatternStyle::Grid => s::Pattern::Grid,
                PatternStyle::Dots => s::Pattern::Dots,
                PatternStyle::IsometricGrid => s::Pattern::IsometricGrid,
                PatternStyle::IsometricDots => s::Pattern::IsometricDots,
            },
            pattern_size: xy_r(background.pattern_size),
            pattern_color: rgba(background.pattern_color),
        },
    };

    // Strokes in drawing order (the order they were added).
    let mut strokes: Vec<_> = snapshot
        .stroke_components
        .iter()
        .filter_map(|(key, stroke)| Some((snapshot.chrono_components.get(key)?, stroke)))
        .collect();
    strokes.sort_by_key(|(chrono, _)| chrono.t());

    let mut files = Vec::new();
    let mut items = Vec::with_capacity(strokes.len());
    for (chrono, stroke) in strokes {
        let (layer, level) = match chrono.layer {
            StrokeLayer::UserLayer(level) => (s::Layer::Ink, level),
            StrokeLayer::Highlighter => (s::Layer::Highlight, 0),
            StrokeLayer::Image => (s::Layer::Picture, 0),
            StrokeLayer::Document => (s::Layer::Background, 0),
        };
        let kind = item_kind(stroke, &mut files)?;
        items.push(s::Item { layer, level, kind });
    }

    let note = s::Note {
        format: s::FORMAT.into(),
        version: s::VERSION,
        saved_by: format!("Vesper {}", env!("CARGO_PKG_VERSION")),
        page,
        bounds: s::Bounds {
            x: r(doc.x),
            y: r(doc.y),
            width: r(doc.width),
            height: r(doc.height),
        },
        view: Some(s::View {
            offset: xy(snapshot.camera.offset()),
            zoom: snapshot.camera.zoom(),
        }),
        items,
    };
    Ok((note, files))
}

fn item_kind(stroke: &Stroke, files: &mut Vec<File>) -> anyhow::Result<s::Kind> {
    Ok(match stroke {
        Stroke::BrushStroke(brush) => s::Kind::Pen {
            style: style(&brush.style),
            path: pen_path(&brush.path),
        },
        Stroke::ShapeStroke(shape) => s::Kind::Shape {
            style: style(&shape.style),
            shape: shape_of(&shape.shape),
        },
        Stroke::TextStroke(text) => s::Kind::Text {
            text: text.text.clone(),
            transform: matrix(&text.transform),
            style: text_style(&text.text_style),
        },
        Stroke::VectorImage(image) => {
            let file = format!("images/{}.svg", files.len() + 1);
            files.push(File {
                name: file.clone(),
                bytes: image.svg_data.clone().into_bytes(),
                compressed: false,
            });
            s::Kind::Svg {
                file,
                size: xy_r(image.intrinsic_size),
                rect: rect(&image.rectangle),
                text_lines: text_lines(&image.text_lines),
            }
        }
        Stroke::BitmapImage(bitmap) => {
            let image = &bitmap.image;
            let (width, height) = (image.pixel_width, image.pixel_height);
            let file = format!("images/{}.png", files.len() + 1);
            files.push(File {
                name: file.clone(),
                bytes: encode_png(&image.data, width, height)?,
                compressed: true,
            });
            s::Kind::Bitmap {
                file,
                pixel_size: [width, height],
                rect: rect(&bitmap.rectangle),
                image_rect: rect(&image.rect),
                text_lines: text_lines(&bitmap.text_lines),
            }
        }
    })
}

fn pen_path(path: &PenPath) -> Vec<Vec<f64>> {
    let mut out = Vec::with_capacity(path.segments.len() + 1);
    let element = |e: &Element| [r(e.pos[0]), r(e.pos[1]), r(e.pressure)];
    out.push(element(&path.start).to_vec());
    for segment in &path.segments {
        out.push(match segment {
            Segment::LineTo { end } => element(end).to_vec(),
            Segment::QuadBezTo { cp, end } => [xy_r(*cp).as_slice(), &element(end)].concat(),
            Segment::CubBezTo { cp1, cp2, end } => {
                [xy_r(*cp1).as_slice(), &xy_r(*cp2), &element(end)].concat()
            }
        });
    }
    out
}

fn style(style: &Style) -> s::Style {
    match style {
        Style::Smooth(o) => s::Style::Smooth {
            width: r(o.stroke_width),
            color: o.stroke_color.map(rgba),
            fill: o.fill_color.map(rgba),
            pressure: pressure_curve(o.pressure_curve),
            line: match o.line_style {
                LineStyle::Solid => s::LineStyle::Solid,
                LineStyle::Dotted => s::LineStyle::Dotted,
                LineStyle::DashedNarrow => s::LineStyle::DashedNarrow,
                LineStyle::DashedEquidistant => s::LineStyle::DashedEquidistant,
                LineStyle::DashedWide => s::LineStyle::DashedWide,
            },
            cap: match o.line_cap {
                LineCap::Straight => s::LineCap::Straight,
                LineCap::Rounded => s::LineCap::Rounded,
            },
        },
        Style::Rough(o) => s::Style::Rough {
            width: r(o.stroke_width),
            color: o.stroke_color.map(rgba),
            fill: o.fill_color.map(rgba),
            fill_style: match o.fill_style {
                FillStyle::Solid => s::FillStyle::Solid,
                FillStyle::Hachure => s::FillStyle::Hachure,
                FillStyle::ZigZag => s::FillStyle::ZigZag,
                FillStyle::ZigZagLine => s::FillStyle::ZigZagLine,
                FillStyle::Crosshatch => s::FillStyle::Crosshatch,
                FillStyle::Dots => s::FillStyle::Dots,
                FillStyle::Dashed => s::FillStyle::Dashed,
            },
            hachure_angle: r(o.hachure_angle),
            seed: o.seed,
        },
        Style::Textured(o) => s::Style::Textured {
            width: r(o.stroke_width),
            color: o.stroke_color.map(rgba),
            density: r(o.density),
            dots: match o.distribution {
                TexturedDotsDistribution::Uniform => s::DotsDistribution::Uniform,
                TexturedDotsDistribution::Normal => s::DotsDistribution::Normal,
                TexturedDotsDistribution::Exponential => s::DotsDistribution::Exponential,
                TexturedDotsDistribution::ReverseExponential => {
                    s::DotsDistribution::ReverseExponential
                }
            },
            pressure: pressure_curve(o.pressure_curve),
            seed: o.seed,
        },
    }
}

fn pressure_curve(curve: PressureCurve) -> s::PressureCurve {
    match curve {
        PressureCurve::Const => s::PressureCurve::Constant,
        PressureCurve::Linear => s::PressureCurve::Linear,
        PressureCurve::Sqrt => s::PressureCurve::SquareRoot,
        PressureCurve::Cbrt => s::PressureCurve::CubicRoot,
        PressureCurve::Pow2 => s::PressureCurve::Quadratic,
        PressureCurve::Pow3 => s::PressureCurve::Cubic,
    }
}

fn shape_of(shape: &Shape) -> s::Shape {
    match shape {
        Shape::Line(l) => s::Shape::Line {
            start: xy_r(l.start),
            end: xy_r(l.end),
        },
        Shape::Arrow(a) => s::Shape::Arrow {
            start: xy(a.start),
            tip: xy(a.tip),
        },
        Shape::Rectangle(rectangle) => s::Shape::Rect {
            rect: rect(rectangle),
        },
        Shape::Ellipse(e) => s::Shape::Ellipse {
            radii: xy_r(e.radii),
            transform: matrix(&e.transform),
        },
        Shape::QuadraticBezier(q) => s::Shape::QuadraticCurve {
            start: xy_r(q.start),
            cp: xy_r(q.cp),
            end: xy_r(q.end),
        },
        Shape::CubicBezier(c) => s::Shape::CubicCurve {
            start: xy_r(c.start),
            cp1: xy_r(c.cp1),
            cp2: xy_r(c.cp2),
            end: xy_r(c.end),
        },
        Shape::Polyline(p) => s::Shape::Polyline {
            points: std::iter::once(&p.start)
                .chain(&p.path)
                .map(|v| xy(*v))
                .collect(),
        },
        Shape::Polygon(p) => s::Shape::Polygon {
            points: std::iter::once(&p.start)
                .chain(&p.path)
                .map(|v| xy(*v))
                .collect(),
        },
    }
}

fn text_style(style: &TextStyle) -> s::TextStyle {
    s::TextStyle {
        font: style.font_family.clone(),
        size: style.font_size,
        weight: style.font_weight,
        italic: matches!(style.font_style, FontStyle::Italic),
        color: rgba(style.color),
        max_width: style.max_width(),
        align: match style.alignment {
            TextAlignment::Start => s::TextAlign::Start,
            TextAlignment::Center => s::TextAlign::Center,
            TextAlignment::End => s::TextAlign::End,
            TextAlignment::Fill => s::TextAlign::Fill,
        },
        ranges: style
            .ranged_text_attributes
            .iter()
            .map(|ranged| s::TextRange {
                start: ranged.range.start,
                end: ranged.range.end,
                set: match &ranged.attribute {
                    TextAttribute::FontFamily(font) => s::TextFormat::Font(font.clone()),
                    TextAttribute::FontSize(size) => s::TextFormat::Size(*size),
                    TextAttribute::FontWeight(weight) => s::TextFormat::Weight(*weight),
                    TextAttribute::TextColor(color) => s::TextFormat::Color(rgba(*color)),
                    TextAttribute::Style(style) => {
                        s::TextFormat::Italic(matches!(style, FontStyle::Italic))
                    }
                    TextAttribute::Underline(on) => s::TextFormat::Underline(*on),
                    TextAttribute::Strikethrough(on) => s::TextFormat::Strikethrough(*on),
                },
            })
            .collect(),
    }
}

fn text_lines(lines: &[TextLine]) -> Vec<s::TextLine> {
    lines
        .iter()
        .map(|line| s::TextLine {
            top: line.top,
            bottom: line.bottom,
            glyphs: line.glyphs.clone(),
        })
        .collect()
}

/// Rounded like the engine rounds (3 decimals).
fn r(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn xy(v: na::Vector2<f64>) -> s::Xy {
    [v[0], v[1]]
}

fn xy_r(v: na::Vector2<f64>) -> s::Xy {
    [r(v[0]), r(v[1])]
}

fn rgba(c: Color) -> s::Rgba {
    [r(c.r), r(c.g), r(c.b), r(c.a)]
}

fn matrix(t: &Transform) -> s::Matrix {
    let m = t.affine.matrix();
    [
        r(m[(0, 0)]),
        r(m[(1, 0)]),
        r(m[(0, 1)]),
        r(m[(1, 1)]),
        r(m[(0, 2)]),
        r(m[(1, 2)]),
    ]
}

fn rect(rectangle: &Rectangle) -> s::Rect {
    // The engine keeps half the size (rounded); doubling is exact, so
    // halving it again on loading gives back the same number.
    let half = rectangle.cuboid.half_extents;
    s::Rect {
        size: [2.0 * r(half[0]), 2.0 * r(half[1])],
        transform: matrix(&rectangle.transform),
    }
}

/// PNG of the pixels as they are (premultiplied RGBA), quick to make.
fn encode_png(pixels: &[u8], width: u32, height: u32) -> anyhow::Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive)
        .write_image(pixels, width, height, image::ExtendedColorType::Rgba8)
        .context("making a PNG of a picture failed")?;
    Ok(png)
}

// --- File → engine --------------------------------------------------------

/// Build the engine's note from a `.vspr` note. `read_file` gives the bytes
/// of a file in the zip (pictures and SVG drawings).
pub fn from_note(
    note: &s::Note,
    mut read_file: impl FnMut(&str) -> anyhow::Result<Vec<u8>>,
) -> anyhow::Result<EngineSnapshot> {
    let page = &note.page;
    let mut format = Format::default();
    format.set_width(page.size[0]);
    format.set_height(page.size[1]);
    format.set_dpi(page.dpi);
    format.border_color = color(page.border_color);
    format.show_borders = page.show_borders;
    format.show_origin_indicator = page.show_origin;
    let background = &page.background;
    let config = DocumentConfig {
        format,
        background: Background {
            color: color(background.color),
            pattern: match background.pattern {
                s::Pattern::None => PatternStyle::None,
                s::Pattern::Lines => PatternStyle::Lines,
                s::Pattern::Grid => PatternStyle::Grid,
                s::Pattern::Dots => PatternStyle::Dots,
                s::Pattern::IsometricGrid => PatternStyle::IsometricGrid,
                s::Pattern::IsometricDots => PatternStyle::IsometricDots,
            },
            pattern_size: vector(background.pattern_size),
            pattern_color: color(background.pattern_color),
        },
        layout: match page.layout {
            s::Layout::FixedPages => Layout::FixedSize,
            s::Layout::Continuous => Layout::ContinuousVertical,
            s::Layout::SemiInfinite => Layout::SemiInfinite,
            s::Layout::Infinite => Layout::Infinite,
        },
    };
    let document = Document {
        config,
        x: note.bounds.x,
        y: note.bounds.y,
        width: note.bounds.width,
        height: note.bounds.height,
    };
    let camera = match &note.view {
        Some(view) => Camera::default()
            .with_offset(vector(view.offset))
            .with_zoom(view.zoom),
        None => Camera::default(),
    };

    let mut strokes = SlotMap::with_key();
    let mut chrono = SecondaryMap::new();
    let mut t = 0;
    for (i, item) in note.items.iter().enumerate() {
        let stroke = stroke_of(&item.kind, &mut read_file)
            .with_context(|| format!("item {} of the note is damaged", i + 1))?;
        let layer = match item.layer {
            s::Layer::Ink => StrokeLayer::UserLayer(item.level),
            s::Layer::Highlight => StrokeLayer::Highlighter,
            s::Layer::Picture => StrokeLayer::Image,
            s::Layer::Background => StrokeLayer::Document,
        };
        t += 1;
        let key = strokes.insert(Arc::new(stroke));
        chrono.insert(key, Arc::new(ChronoComponent::new(t, layer)));
    }

    Ok(EngineSnapshot {
        document,
        camera,
        stroke_components: Arc::new(strokes),
        chrono_components: Arc::new(chrono),
        chrono_counter: t,
        geometry_ready: false,
    })
}

fn stroke_of(
    kind: &s::Kind,
    read_file: &mut impl FnMut(&str) -> anyhow::Result<Vec<u8>>,
) -> anyhow::Result<Stroke> {
    Ok(match kind {
        s::Kind::Pen { style, path } => Stroke::BrushStroke(BrushStroke::from_penpath(
            pen_path_of(path)?,
            style_of(style),
        )),
        s::Kind::Shape { style, shape } => {
            Stroke::ShapeStroke(ShapeStroke::new(shape_from(shape)?, style_of(style)))
        }
        s::Kind::Text {
            text,
            transform,
            style,
        } => Stroke::TextStroke(TextStroke {
            text: text.clone(),
            transform: transform_of(transform),
            text_style: text_style_of(style),
        }),
        s::Kind::Svg {
            file,
            size,
            rect,
            text_lines,
        } => Stroke::VectorImage(VectorImage {
            svg_data: String::from_utf8(read_file(file)?)
                .with_context(|| format!("{file} is not text"))?,
            intrinsic_size: vector(*size),
            rectangle: rectangle_of(rect),
            text_lines: text_lines_of(text_lines),
        }),
        s::Kind::Bitmap {
            file,
            pixel_size: [width, height],
            rect,
            image_rect,
            text_lines,
        } => {
            let pixels =
                image::load_from_memory_with_format(&read_file(file)?, image::ImageFormat::Png)
                    .with_context(|| format!("{file} is not a readable PNG picture"))?
                    .into_rgba8();
            if pixels.dimensions() != (*width, *height) {
                bail!("{file} has another size than the note says");
            }
            Stroke::BitmapImage(BitmapImage {
                image: Image {
                    data: glib::Bytes::from_owned(pixels.into_raw()),
                    rect: rectangle_of(image_rect),
                    pixel_width: *width,
                    pixel_height: *height,
                    memory_format: ImageMemoryFormat::R8g8b8a8Premultiplied,
                },
                rectangle: rectangle_of(rect),
                text_lines: text_lines_of(text_lines),
            })
        }
    })
}

fn pen_path_of(path: &[Vec<f64>]) -> anyhow::Result<PenPath> {
    let element = |n: &[f64]| Element::new(na::vector![n[0], n[1]], n[2]);
    let Some(start) = path.first() else {
        bail!("a pen stroke without points");
    };
    if start.len() != 3 {
        bail!(
            "a pen stroke's start needs 3 numbers, it has {}",
            start.len()
        );
    }
    let segments = path[1..]
        .iter()
        .map(|n| match n.len() {
            3 => Ok(Segment::LineTo { end: element(n) }),
            5 => Ok(Segment::QuadBezTo {
                cp: na::vector![n[0], n[1]],
                end: element(&n[2..]),
            }),
            7 => Ok(Segment::CubBezTo {
                cp1: na::vector![n[0], n[1]],
                cp2: na::vector![n[2], n[3]],
                end: element(&n[4..]),
            }),
            other => Err(anyhow::anyhow!(
                "a pen stroke point needs 3, 5 or 7 numbers, it has {other}"
            )),
        })
        .collect::<anyhow::Result<_>>()?;
    Ok(PenPath {
        start: element(start),
        segments,
    })
}

fn style_of(style: &s::Style) -> Style {
    match style {
        s::Style::Smooth {
            width,
            color: stroke,
            fill,
            pressure,
            line,
            cap,
        } => {
            let mut o = SmoothOptions {
                stroke_width: *width,
                stroke_color: stroke.map(color),
                fill_color: fill.map(color),
                pressure_curve: pressure_curve_of(*pressure),
                line_style: match line {
                    s::LineStyle::Solid => LineStyle::Solid,
                    s::LineStyle::Dotted => LineStyle::Dotted,
                    s::LineStyle::DashedNarrow => LineStyle::DashedNarrow,
                    s::LineStyle::DashedEquidistant => LineStyle::DashedEquidistant,
                    s::LineStyle::DashedWide => LineStyle::DashedWide,
                },
                line_cap: match cap {
                    s::LineCap::Straight => LineCap::Straight,
                    s::LineCap::Rounded => LineCap::Rounded,
                },
                ..Default::default()
            };
            o.update_piet_stroke_style(); // dashes etc. follow width and line style
            Style::Smooth(o)
        }
        s::Style::Rough {
            width,
            color: stroke,
            fill,
            fill_style,
            hachure_angle,
            seed,
        } => Style::Rough(RoughOptions {
            stroke_color: stroke.map(color),
            stroke_width: *width,
            fill_color: fill.map(color),
            fill_style: match fill_style {
                s::FillStyle::Solid => FillStyle::Solid,
                s::FillStyle::Hachure => FillStyle::Hachure,
                s::FillStyle::ZigZag => FillStyle::ZigZag,
                s::FillStyle::ZigZagLine => FillStyle::ZigZagLine,
                s::FillStyle::Crosshatch => FillStyle::Crosshatch,
                s::FillStyle::Dots => FillStyle::Dots,
                s::FillStyle::Dashed => FillStyle::Dashed,
            },
            hachure_angle: *hachure_angle,
            seed: *seed,
        }),
        s::Style::Textured {
            width,
            color: stroke,
            density,
            dots,
            pressure,
            seed,
        } => Style::Textured(TexturedOptions {
            seed: *seed,
            stroke_width: *width,
            stroke_color: stroke.map(color),
            density: *density,
            distribution: match dots {
                s::DotsDistribution::Uniform => TexturedDotsDistribution::Uniform,
                s::DotsDistribution::Normal => TexturedDotsDistribution::Normal,
                s::DotsDistribution::Exponential => TexturedDotsDistribution::Exponential,
                s::DotsDistribution::ReverseExponential => {
                    TexturedDotsDistribution::ReverseExponential
                }
            },
            pressure_curve: pressure_curve_of(*pressure),
        }),
    }
}

fn pressure_curve_of(curve: s::PressureCurve) -> PressureCurve {
    match curve {
        s::PressureCurve::Constant => PressureCurve::Const,
        s::PressureCurve::Linear => PressureCurve::Linear,
        s::PressureCurve::SquareRoot => PressureCurve::Sqrt,
        s::PressureCurve::CubicRoot => PressureCurve::Cbrt,
        s::PressureCurve::Quadratic => PressureCurve::Pow2,
        s::PressureCurve::Cubic => PressureCurve::Pow3,
    }
}

fn shape_from(shape: &s::Shape) -> anyhow::Result<Shape> {
    let points = |points: &[s::Xy]| -> anyhow::Result<(na::Vector2<f64>, Vec<na::Vector2<f64>>)> {
        let (first, rest) = points.split_first().context("a shape without points")?;
        Ok((vector(*first), rest.iter().map(|p| vector(*p)).collect()))
    };
    Ok(match shape {
        s::Shape::Line { start, end } => Shape::Line(Line {
            start: vector(*start),
            end: vector(*end),
        }),
        s::Shape::Arrow { start, tip } => Shape::Arrow(Arrow {
            start: vector(*start),
            tip: vector(*tip),
        }),
        s::Shape::Rect { rect } => Shape::Rectangle(rectangle_of(rect)),
        s::Shape::Ellipse { radii, transform } => Shape::Ellipse(Ellipse {
            radii: vector(*radii),
            transform: transform_of(transform),
        }),
        s::Shape::QuadraticCurve { start, cp, end } => Shape::QuadraticBezier(QuadraticBezier {
            start: vector(*start),
            cp: vector(*cp),
            end: vector(*end),
        }),
        s::Shape::CubicCurve {
            start,
            cp1,
            cp2,
            end,
        } => Shape::CubicBezier(CubicBezier {
            start: vector(*start),
            cp1: vector(*cp1),
            cp2: vector(*cp2),
            end: vector(*end),
        }),
        s::Shape::Polyline { points: p } => {
            let (start, path) = points(p)?;
            Shape::Polyline(Polyline { start, path })
        }
        s::Shape::Polygon { points: p } => {
            let (start, path) = points(p)?;
            Shape::Polygon(Polygon { start, path })
        }
    })
}

fn text_style_of(style: &s::TextStyle) -> TextStyle {
    let mut out = TextStyle::default();
    out.font_family = style.font.clone();
    out.font_size = style.size;
    out.font_weight = style.weight;
    out.font_style = font_style(style.italic);
    out.color = color(style.color);
    out.set_max_width(style.max_width);
    out.alignment = match style.align {
        s::TextAlign::Start => TextAlignment::Start,
        s::TextAlign::Center => TextAlignment::Center,
        s::TextAlign::End => TextAlignment::End,
        s::TextAlign::Fill => TextAlignment::Fill,
    };
    out.ranged_text_attributes = style
        .ranges
        .iter()
        .map(|range| RangedTextAttribute {
            range: range.start..range.end,
            attribute: match &range.set {
                s::TextFormat::Font(font) => TextAttribute::FontFamily(font.clone()),
                s::TextFormat::Size(size) => TextAttribute::FontSize(*size),
                s::TextFormat::Weight(weight) => TextAttribute::FontWeight(*weight),
                s::TextFormat::Color(c) => TextAttribute::TextColor(color(*c)),
                s::TextFormat::Italic(on) => TextAttribute::Style(font_style(*on)),
                s::TextFormat::Underline(on) => TextAttribute::Underline(*on),
                s::TextFormat::Strikethrough(on) => TextAttribute::Strikethrough(*on),
            },
        })
        .collect();
    out
}

fn font_style(italic: bool) -> FontStyle {
    if italic {
        FontStyle::Italic
    } else {
        FontStyle::Regular
    }
}

fn text_lines_of(lines: &[s::TextLine]) -> Vec<TextLine> {
    lines
        .iter()
        .map(|line| TextLine {
            top: line.top,
            bottom: line.bottom,
            glyphs: line.glyphs.clone(),
        })
        .collect()
}

fn vector(v: s::Xy) -> na::Vector2<f64> {
    na::vector![v[0], v[1]]
}

fn color(c: s::Rgba) -> Color {
    Color::new(c[0], c[1], c[2], c[3])
}

fn transform_of(m: &s::Matrix) -> Transform {
    let [a, b, c, d, e, f] = *m;
    Transform {
        affine: na::Affine2::from_matrix_unchecked(na::matrix![
            a, c, e;
            b, d, f;
            0.0, 0.0, 1.0
        ]),
    }
}

fn rectangle_of(rect: &s::Rect) -> Rectangle {
    Rectangle {
        cuboid: p2d::shape::Cuboid::new(vector(rect.size) / 2.0),
        transform: transform_of(&rect.transform),
    }
}
