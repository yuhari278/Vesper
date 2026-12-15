//! What `note.json` inside a `.vspr` file looks like (format version 1).
//!
//! These types are Vesper's own description of a note, written out field by
//! field. They don't come from the engine: the engine can change, and
//! `convert.rs` is the only place that has to follow. The full description
//! for people is in `docs/vspr-format.md`; keep the two in step.
//!
//! Rules that keep old notes opening:
//! - Never rename or remove a field, and never change what one means.
//! - A new field gets `#[serde(default)]`, so files without it still load.
//! - If a change can't follow these rules, raise [`VERSION`] and add an
//!   upgrade step for the old version in `mod.rs`.

use serde::{Deserialize, Serialize};

/// The value of the `format` field.
pub const FORMAT: &str = "vesper-note";
/// The newest format version this Vesper writes (and reads).
pub const VERSION: u32 = 1;

/// A colour: red, green, blue, alpha, each from 0 to 1.
pub type Rgba = [f64; 4];
/// A point or size: x, y (or width, height).
pub type Xy = [f64; 2];
/// A 2D transform as in SVG's `matrix(a, b, c, d, e, f)`:
/// x' = a·x + c·y + e, y' = b·x + d·y + f.
pub type Matrix = [f64; 6];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Always [`FORMAT`].
    pub format: String,
    /// See [`VERSION`].
    pub version: u32,
    /// Which program wrote the file, e.g. "Vesper 0.1.0" (just for people).
    #[serde(default)]
    pub saved_by: String,
    pub page: Page,
    /// The area the note covers (the pages; grows as you write).
    pub bounds: Bounds,
    /// Where the window looked when the note was saved.
    #[serde(default)]
    pub view: Option<View>,
    /// Everything on the note, from bottom to top within each layer.
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub layout: Layout,
    /// Page size in pixels at `dpi`.
    pub size: Xy,
    pub dpi: f64,
    pub border_color: Rgba,
    pub show_borders: bool,
    pub show_origin: bool,
    pub background: Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// A fixed number of pages.
    FixedPages,
    /// Pages are added below as you write.
    Continuous,
    /// Grows to the right and down.
    SemiInfinite,
    /// Grows in every direction.
    Infinite,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Background {
    pub color: Rgba,
    pub pattern: Pattern,
    pub pattern_size: Xy,
    pub pattern_color: Rgba,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    None,
    Lines,
    Grid,
    Dots,
    IsometricGrid,
    IsometricDots,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// The note position at the window's top left corner.
    pub offset: Xy,
    pub zoom: f64,
}

/// One thing on the note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub layer: Layer,
    /// Sub-layer for `ink` (0 = the normal one). Left out when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub level: u32,
    #[serde(flatten)]
    pub kind: Kind,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Drawing order, bottom to top: background, picture, highlight, ink.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// PDF pages and other things behind everything.
    Background,
    /// Inserted pictures.
    Picture,
    /// Highlighter strokes: drawn blended with what's below, under the ink.
    Highlight,
    /// Pen strokes, shapes and text.
    Ink,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    /// A pen stroke. `path[0]` is the start `[x, y, pressure]`; each next
    /// entry continues the line with 3 numbers `[x, y, pressure]` (straight),
    /// 5 `[cx, cy, x, y, pressure]` (quadratic curve) or 7
    /// `[c1x, c1y, c2x, c2y, x, y, pressure]` (cubic curve).
    Pen {
        style: Style,
        path: Vec<Vec<f64>>,
    },
    Shape {
        style: Style,
        shape: Shape,
    },
    Text {
        text: String,
        /// Its translation is the top left corner of the text box.
        transform: Matrix,
        style: TextStyle,
    },
    /// An SVG drawing (for example a PDF page), stored as a file in the zip.
    Svg {
        file: String,
        /// The drawing's own size.
        size: Xy,
        /// Where it is on the note.
        rect: Rect,
        /// Text lines of the PDF page, for the highlighter.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        text_lines: Vec<TextLine>,
    },
    /// A picture, stored as a PNG file in the zip. Its pixels have
    /// premultiplied alpha (colour already multiplied by alpha), the way
    /// Vesper keeps them in memory, so nothing is lost.
    Bitmap {
        file: String,
        pixel_size: [u32; 2],
        /// Where it is on the note.
        rect: Rect,
        /// The picture's own frame (normally the same as `rect`).
        image_rect: Rect,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        text_lines: Vec<TextLine>,
    },
}

/// A rectangle of `size`, centred on the origin, then moved/rotated/scaled
/// by `transform`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub size: Xy,
    pub transform: Matrix,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Style {
    /// The normal pen: a smooth line.
    Smooth {
        width: f64,
        color: Option<Rgba>,
        fill: Option<Rgba>,
        pressure: PressureCurve,
        line: LineStyle,
        cap: LineCap,
    },
    /// Hand-drawn look (shapes).
    Rough {
        width: f64,
        color: Option<Rgba>,
        fill: Option<Rgba>,
        fill_style: FillStyle,
        hachure_angle: f64,
        seed: Option<u64>,
    },
    /// A pencil-like line made of many small dots.
    Textured {
        width: f64,
        color: Option<Rgba>,
        density: f64,
        dots: DotsDistribution,
        pressure: PressureCurve,
        seed: Option<u64>,
    },
}

/// How pen pressure changes the width.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureCurve {
    Constant,
    Linear,
    SquareRoot,
    CubicRoot,
    Quadratic,
    Cubic,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    Solid,
    Dotted,
    DashedNarrow,
    DashedEquidistant,
    DashedWide,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineCap {
    Straight,
    Rounded,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillStyle {
    Solid,
    Hachure,
    ZigZag,
    ZigZagLine,
    Crosshatch,
    Dots,
    Dashed,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DotsDistribution {
    Uniform,
    Normal,
    Exponential,
    ReverseExponential,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    Line {
        start: Xy,
        end: Xy,
    },
    Arrow {
        start: Xy,
        tip: Xy,
    },
    Rect {
        rect: Rect,
    },
    Ellipse {
        radii: Xy,
        transform: Matrix,
    },
    QuadraticCurve {
        start: Xy,
        cp: Xy,
        end: Xy,
    },
    CubicCurve {
        start: Xy,
        cp1: Xy,
        cp2: Xy,
        end: Xy,
    },
    /// Connected lines through `points`.
    Polyline {
        points: Vec<Xy>,
    },
    /// Like a polyline, closed back to the first point.
    Polygon {
        points: Vec<Xy>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub font: String,
    /// In points.
    pub size: f64,
    /// 100 (thin) to 900 (black); 400 is normal, 700 bold.
    pub weight: u16,
    pub italic: bool,
    pub color: Rgba,
    /// Wrap the text at this width (none: one line per paragraph).
    pub max_width: Option<f64>,
    pub align: TextAlign,
    /// Formatting of parts of the text, applied in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<TextRange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Start,
    Center,
    End,
    Fill,
}

/// Formatting for the text from byte `start` up to (not including) byte
/// `end` of the UTF-8 text. Exactly one of the formatting keys is set,
/// e.g. `{"start": 0, "end": 5, "weight": 700}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
    #[serde(flatten)]
    pub set: TextFormat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextFormat {
    Font(String),
    Size(f64),
    Weight(u16),
    Color(Rgba),
    Italic(bool),
    Underline(bool),
    Strikethrough(bool),
}

/// One line of text on a PDF page (note coordinates): its top and bottom,
/// and the left/right edge of each letter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLine {
    pub top: f32,
    pub bottom: f32,
    pub glyphs: Vec<[f32; 2]>,
}
