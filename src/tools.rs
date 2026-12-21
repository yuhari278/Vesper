//! The tool bar: choose Pen / Highlighter / Eraser / Select / Shapes / Text,
//! and set the options of the chosen tool (like OneNote's "Draw" ribbon).
//!
//! All settings are written into the engine's shared config
//! (`Target::engine_config`, shared by the canvases of all open notes),
//! which the engine reads every time a stroke starts.
//! Pen and highlighter keep separate colors and widths: the pen uses the engine's
//! "solid" brush options, the highlighter uses its "marker" options.

use crate::canvas::InkCanvas;
use adw::prelude::*;
use gtk4::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use vesper_compose::Color;
use vesper_compose::builders::{PenPathBuilderType, ShapeBuilderType};
use vesper_compose::style::PressureCurve;
use vesper_engine::engine::EngineConfigShared;
use vesper_engine::pens::PenStyle;
use vesper_engine::pens::pensconfig::brushconfig::{BrushStyle, TextMark, TextSnap};
use vesper_engine::pens::pensconfig::eraserconfig::EraserStyle;
use vesper_engine::pens::pensconfig::selectorconfig::SelectorStyle;
use vesper_engine::pens::pensconfig::shaperconfig::ShaperStyle;
use vesper_engine::pens::pensconfig::toolsconfig::ToolStyle;
use vesper_engine::strokes::textstroke::{FontStyle, TextAttribute, TextStyle};

/// The tools in our tool bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Highlighter,
    Eraser,
    Select,
    Shapes,
    Text,
    /// One button for the tools used less often (see [`Extra`]).
    More,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Pen,
        Tool::Highlighter,
        Tool::Eraser,
        Tool::Select,
        Tool::Shapes,
        Tool::Text,
        Tool::More,
    ];

    /// Short id, used as the toggle name and stack page name.
    pub fn id(self) -> &'static str {
        match self {
            Tool::Pen => "pen",
            Tool::Highlighter => "highlighter",
            Tool::Eraser => "eraser",
            Tool::Select => "select",
            Tool::Shapes => "shapes",
            Tool::Text => "text",
            Tool::More => "more",
        }
    }

    fn from_id(id: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.id() == id)
    }

    fn icon(self) -> &'static str {
        match self {
            Tool::Pen => "pen-brush-symbolic",
            Tool::Highlighter => "pen-brush-style-marker-symbolic",
            Tool::Eraser => "pen-eraser-symbolic",
            Tool::Select => "pen-selector-symbolic",
            Tool::Shapes => "pen-shaper-symbolic",
            Tool::Text => "pen-typewriter-symbolic",
            // Shows the extra tool chosen last (set when building the bar).
            Tool::More => Extra::VerticalSpace.icon(),
        }
    }

    /// The tool's name (the window adds its shortcut to the tooltip).
    pub fn name(self) -> &'static str {
        match self {
            Tool::Pen => "Pen",
            Tool::Highlighter => "Highlighter",
            Tool::Eraser => "Eraser",
            Tool::Select => "Select",
            Tool::Shapes => "Shapes",
            Tool::Text => "Text",
            Tool::More => "More tools",
        }
    }
}

/// The tools behind the "More tools" button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    /// Drag down to make room between lines (or up to close it).
    VerticalSpace,
    /// A red pointer trail that fades, for showing things.
    Laser,
}

impl Extra {
    pub const ALL: [Extra; 2] = [Extra::VerticalSpace, Extra::Laser];

    /// Short id, remembered as "more.tool" and used in "win.tool::<id>".
    pub fn id(self) -> &'static str {
        match self {
            Extra::VerticalSpace => "verticalspace",
            Extra::Laser => "laser",
        }
    }

    pub fn from_id(id: &str) -> Option<Extra> {
        Extra::ALL.into_iter().find(|t| t.id() == id)
    }

    fn icon(self) -> &'static str {
        match self {
            Extra::VerticalSpace => "pen-tools-verticalspace-symbolic",
            Extra::Laser => "pen-tools-laser-symbolic",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Extra::VerticalSpace => "Vertical space",
            Extra::Laser => "Laser pointer",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Extra::VerticalSpace => {
                "Drag down to make room between lines (everything below moves), up to close it"
            }
            Extra::Laser => "Point at things: the red trail fades after a moment",
        }
    }

    fn style(self) -> ToolStyle {
        match self {
            Extra::VerticalSpace => ToolStyle::VerticalSpace,
            Extra::Laser => ToolStyle::Laser,
        }
    }
}

// --- Presets (change these to taste!) ----------------------------------------

/// Pen colors: black, blue, red, green, purple, orange, brown, gray.
const PEN_COLORS: [(f64, f64, f64); 8] = [
    (0.0, 0.0, 0.0),
    (0.13, 0.40, 0.85),
    (0.88, 0.11, 0.14),
    (0.15, 0.65, 0.35),
    (0.57, 0.25, 0.67),
    (1.0, 0.47, 0.0),
    (0.53, 0.37, 0.24),
    (0.47, 0.46, 0.48),
];
/// Highlighter colors like OneNote: yellow, green, turquoise, pink, orange.
const HIGHLIGHTER_COLORS: [(f64, f64, f64); 5] = [
    (1.0, 0.93, 0.0),
    (0.55, 0.93, 0.35),
    (0.35, 0.85, 1.0),
    (1.0, 0.55, 0.80),
    (1.0, 0.70, 0.25),
];
/// Underline / strike-through colors: red, blue, black, green.
const TEXT_LINE_COLORS: [(f64, f64, f64); 4] = [
    (0.88, 0.11, 0.14),
    (0.13, 0.40, 0.85),
    (0.0, 0.0, 0.0),
    (0.15, 0.65, 0.35),
];
/// Width of the line while drawing an underline or strike-through; it
/// becomes a line as thick as the text needs when you lift the pen.
const TEXT_LINE_DRAWING_WIDTH: f64 = 2.0;
/// Width choices of a tool, in px at 100 % zoom: four quick presets (the
/// second is used when nothing is remembered yet) and the range of the
/// slider and number box.
struct Widths {
    presets: [f64; 4],
    min: f64,
    max: f64,
}
const PEN_WIDTHS: Widths = Widths {
    presets: [1.0, 2.0, 4.0, 8.0],
    min: 0.5,
    max: 50.0,
};
const HIGHLIGHTER_WIDTHS: Widths = Widths {
    presets: [8.0, 14.0, 22.0, 32.0],
    min: 2.0,
    max: 100.0,
};
const ERASER_WIDTHS: Widths = Widths {
    presets: [6.0, 12.0, 24.0, 48.0],
    min: 2.0,
    max: 200.0,
};
/// Text size of new text boxes (px at 100 % zoom; 16 is like 12 pt).
const TEXT_SIZE: f64 = 16.0;
/// One entry of a drop-down list: id (remembered in the settings file, so
/// never change it), name, one-line explanation, engine value.
type Choice<T> = (&'static str, &'static str, &'static str, T);
/// How pen pressure changes the width (Rnote's pressure curves).
static PRESSURE_CURVES: [Choice<PressureCurve>; 6] = [
    (
        "off",
        "Constant",
        "Always the same width, pressure is ignored",
        PressureCurve::Const,
    ),
    (
        "normal",
        "Linear",
        "Width follows pressure evenly",
        PressureCurve::Linear,
    ),
    (
        "light",
        "Square root",
        "Thick lines with a light touch",
        PressureCurve::Sqrt,
    ),
    (
        "lighter",
        "Cubic root",
        "Thick lines with a very light touch",
        PressureCurve::Cbrt,
    ),
    (
        "firm",
        "Quadratic",
        "Press firmly for thick lines",
        PressureCurve::Pow2,
    ),
    (
        "firmer",
        "Cubic",
        "Press very firmly for thick lines",
        PressureCurve::Pow3,
    ),
];
/// Pressure curve when nothing is remembered yet.
const PRESSURE_DEFAULT: &str = "normal";
/// How the pen turns its movement into a line (Rnote's pen path builders).
static STROKE_MODELS: [Choice<PenPathBuilderType>; 3] = [
    (
        "exact",
        "Simple",
        "Exactly as drawn, no smoothing",
        PenPathBuilderType::Simple,
    ),
    (
        "smooth",
        "Curved",
        "Smooth curves through the points",
        PenPathBuilderType::Curved,
    ),
    (
        "steady",
        "Modeled",
        "Steadies shaky lines, best for most",
        PenPathBuilderType::Modeled,
    ),
];
/// Stroke model when nothing is remembered yet.
const STROKE_MODEL_DEFAULT: &str = "steady";
/// Pencil grain (dots density) when nothing is remembered yet.
const PENCIL_GRAIN: f64 = 5.0;
/// Shapes offered: (id, icon, tooltip, engine shape).
const SHAPES: [(&str, &str, &str, ShapeBuilderType); 10] = [
    (
        "line",
        "shapebuilder-line-symbolic",
        "Line",
        ShapeBuilderType::Line,
    ),
    (
        "arrow",
        "shapebuilder-arrow-symbolic",
        "Arrow",
        ShapeBuilderType::Arrow,
    ),
    (
        "rectangle",
        "shapebuilder-rectangle-symbolic",
        "Rectangle",
        ShapeBuilderType::Rectangle,
    ),
    (
        "ellipse",
        "shapebuilder-ellipse-symbolic",
        "Ellipse",
        ShapeBuilderType::Ellipse,
    ),
    (
        "polyline",
        "shapebuilder-polyline-symbolic",
        "Connected lines (click points, double-click to end)",
        ShapeBuilderType::Polyline,
    ),
    (
        "polygon",
        "shapebuilder-polygon-symbolic",
        "Polygon (click points, double-click to end)",
        ShapeBuilderType::Polygon,
    ),
    (
        "curve",
        "shapebuilder-quadbez-symbolic",
        "Curve",
        ShapeBuilderType::QuadBez,
    ),
    (
        "grid",
        "shapebuilder-grid-symbolic",
        "Grid",
        ShapeBuilderType::Grid,
    ),
    (
        "axes",
        "shapebuilder-coordsystem2d-symbolic",
        "Graph axes",
        ShapeBuilderType::CoordSystem2D,
    ),
    (
        "quadrants",
        "shapebuilder-quadrantcoordsystem2d-symbolic",
        "Graph axes, 4 quadrants",
        ShapeBuilderType::QuadrantCoordSystem2D,
    ),
];

// --- Remembered choices ------------------------------------------------------

/// The tool bar's choices (tool, colors, widths, pen settings, …), kept in
/// the settings file so Vesper starts the way you left it. Each choice is a
/// short text under a key like "pen.color".
#[derive(Clone, Default)]
pub struct Choices {
    map: Rc<RefCell<BTreeMap<String, String>>>,
    /// Called after a choice changed (the window saves the settings).
    on_change: Option<Rc<OnChange>>,
}

/// What `Choices` calls after a change, with all choices.
type OnChange = dyn Fn(&BTreeMap<String, String>);

impl Choices {
    pub fn new(
        map: BTreeMap<String, String>,
        on_change: impl Fn(&BTreeMap<String, String>) + 'static,
    ) -> Self {
        Self {
            map: Rc::new(RefCell::new(map)),
            on_change: Some(Rc::new(on_change)),
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.map.borrow().get(key).cloned()
    }

    /// Store a choice; `on_change` runs only if it really changed.
    pub fn set(&self, key: &str, value: &str) {
        let old = self
            .map
            .borrow_mut()
            .insert(key.to_string(), value.to_string());
        if old.as_deref() != Some(value)
            && let Some(on_change) = &self.on_change
        {
            on_change(&self.map.borrow());
        }
    }
}

/// Where a widget remembers its choice: the choices and the key.
/// `None`: not remembered.
type Memory<'a> = Option<(&'a Choices, &'a str)>;

/// Owned version of a `Memory`, for keeping in a closure.
fn own(memory: Memory) -> Option<(Choices, String)> {
    memory.map(|(choices, key)| (choices.clone(), key.to_string()))
}

/// Colors are remembered as "#rrggbbaa".
fn color_to_hex(c: Color) -> String {
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        byte(c.r),
        byte(c.g),
        byte(c.b),
        byte(c.a)
    )
}

fn color_from_hex(text: &str) -> Option<Color> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 8)?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    let channel = |shift: u32| f64::from((v >> shift) & 0xff) / 255.0;
    Some(Color::new(channel(24), channel(16), channel(8), channel(0)))
}

/// Equal as far as "#rrggbbaa" can tell.
fn same_color(a: Color, b: Color) -> bool {
    let close = |x: f64, y: f64| (x - y).abs() < 0.6 / 255.0;
    close(a.r, b.r) && close(a.g, b.g) && close(a.b, b.b) && close(a.a, b.a)
}

/// Result of `build`: the bar widget plus the tool selector, so the window
/// can switch tools from keyboard shortcuts.
pub struct Toolbar {
    pub widget: gtk4::Box,
    pub tools: adw::ToggleGroup,
    /// The choice behind "More tools" (vertical space, laser).
    pub extras: adw::ToggleGroup,
    /// The highlighter's tips that say how snapping works.
    snap_hints: SnapHints,
    target: Target,
    choices: Choices,
}

pub fn build(target: &Target, choices: &Choices) -> Toolbar {
    // Per-tool settings, shown next to the tool buttons.
    let options = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .hhomogeneous(false)
        .build();
    let snap_hints = SnapHints::default();
    options.add_named(
        &brush_options(target, choices, false, &snap_hints),
        Some(Tool::Pen.id()),
    );
    options.add_named(
        &brush_options(target, choices, true, &snap_hints),
        Some(Tool::Highlighter.id()),
    );
    options.add_named(&eraser_options(target, choices), Some(Tool::Eraser.id()));
    options.add_named(&select_options(target, choices), Some(Tool::Select.id()));
    options.add_named(&shape_options(target, choices), Some(Tool::Shapes.id()));
    options.add_named(&text_options(target, choices), Some(Tool::Text.id()));
    let (more, extras) = more_options(target, choices);
    options.add_named(&more, Some(Tool::More.id()));

    // The tool buttons. The tool you used last is chosen at start.
    let items: Vec<_> = Tool::ALL
        .iter()
        .map(|t| (t.id(), t.icon(), t.name()))
        .collect();
    let pen_choices = choices.clone();
    let tools = choice_group(
        &items,
        Some((choices, "tool")),
        glib::clone!(
            #[strong]
            target,
            #[weak]
            options,
            move |id| {
                if let Some(tool) = Tool::from_id(id) {
                    options.set_visible_child_name(tool.id());
                    set_tool(&target, tool, &pen_choices);
                }
            }
        ),
    );
    tools.add_css_class("round");
    // "More tools" shows the extra tool chosen in its options.
    let show_extra = glib::clone!(
        #[weak]
        tools,
        move |extras: &adw::ToggleGroup| {
            let extra = extras.active_name().as_deref().and_then(Extra::from_id);
            if let (Some(extra), Some(toggle)) = (extra, tools.toggle_by_name(Tool::More.id())) {
                toggle.set_icon_name(Some(extra.icon()));
            }
        }
    );
    show_extra(&extras);
    extras.connect_active_name_notify(show_extra);

    let bar = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(12)
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(4)
        .build();
    bar.append(&tools);
    bar.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    // If the window is too narrow for a tool's options, they scroll
    // sideways instead of making the window wider.
    bar.append(
        &gtk4::ScrolledWindow::builder()
            .child(&options)
            .hscrollbar_policy(gtk4::PolicyType::External)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_width(true)
            .hexpand(true)
            .build(),
    );

    Toolbar {
        widget: bar,
        tools,
        extras,
        snap_hints,
        target: target.clone(),
        choices: choices.clone(),
    }
}

/// The highlighter's tips on snapping: (label, for underline/strike).
type SnapHints = Rc<RefCell<Vec<(gtk4::Label, bool)>>>;

/// The tip for the highlighter (`line`: underline/strike-through).
fn snap_hint(snap: TextSnap, line: bool) -> &'static str {
    match (snap, line) {
        (TextSnap::Automatic, false) => {
            "Snaps to PDF text · hold Alt to draw freely, Shift for a straight line"
        }
        (TextSnap::Automatic, true) => "Draw along PDF text to mark it · hold Alt to draw freely",
        (TextSnap::WithShift, false) => "Hold Shift to snap to PDF text (and draw straight)",
        (TextSnap::WithShift, true) => "Hold Shift and draw along PDF text to mark it",
    }
}

impl Toolbar {
    /// When the highlighter snaps to PDF text (Preferences).
    pub fn set_text_snap(&self, snap: TextSnap) {
        self.target
            .engine_config()
            .write()
            .pens_config
            .brush_config
            .text_snap = snap;
        for (label, line) in self.snap_hints.borrow().iter() {
            label.set_label(snap_hint(snap, *line));
            label.set_tooltip_text(Some(snap_hint(snap, *line)));
        }
    }

    /// Work on `canvas` from now on (its tab was chosen), with the tool
    /// that is chosen in the bar.
    pub fn show_on(&self, canvas: &InkCanvas) {
        self.target.set_canvas(canvas);
        if let Some(tool) = self.tools.active_name().as_deref().and_then(Tool::from_id) {
            set_tool(&self.target, tool, &self.choices);
        }
        // The tool is stored in the shared pen settings, so this note's
        // engine may still hold the pen of the tool it had before.
        canvas.edit(|engine| engine.sync_pen_with_config());
    }

    /// Follow `canvas` (a new tab): when its engine changes tools by itself
    /// (pasting or importing selects the new content with the Select
    /// tool), show that tool in the bar too. Otherwise the bar shows one
    /// tool, the note uses another, and clicking the shown tool does
    /// nothing because it is already chosen.
    pub fn follow(&self, canvas: &InkCanvas) {
        let (tools, target) = (self.tools.downgrade(), self.target.clone());
        canvas.connect_ui_update(move |canvas, flags| {
            let Some(tools) = tools.upgrade() else { return };
            if !flags.refresh_ui || target.canvas().as_ref() != Some(canvas) {
                return;
            }
            let shown = tools.active_name().as_deref().and_then(Tool::from_id);
            // The chosen tool, not a temporary one (the stylus's eraser end).
            let engine = canvas.engine_ref();
            let marker = matches!(
                target.engine_config().read().pens_config.brush_config.style,
                BrushStyle::Marker
            );
            let used = tool_for(engine.current_pen_style(), marker, shown);
            drop(engine);
            if Some(used) != shown {
                tools.set_active_name(Some(used.id()));
            }
        });
    }
}

/// The tool bar tool for the engine's pen style (`marker`: the brush is the
/// highlighter). Pen and highlighter share the engine's brush, so while one
/// of them is `shown` the brush means that one.
fn tool_for(style: PenStyle, marker: bool, shown: Option<Tool>) -> Tool {
    match style {
        PenStyle::Brush => match shown {
            Some(tool @ (Tool::Pen | Tool::Highlighter)) => tool,
            _ if marker => Tool::Highlighter,
            _ => Tool::Pen,
        },
        PenStyle::Eraser => Tool::Eraser,
        PenStyle::Selector => Tool::Select,
        PenStyle::Shaper => Tool::Shapes,
        PenStyle::Typewriter => Tool::Text,
        PenStyle::Tools => Tool::More,
    }
}

/// What the tool bar works on: the pen settings that all open notes share,
/// and the canvas of the note you're looking at (it changes with the tabs).
#[derive(Clone)]
pub struct Target {
    config: EngineConfigShared,
    canvas: Rc<glib::WeakRef<InkCanvas>>,
}

impl Target {
    pub fn new(config: EngineConfigShared) -> Self {
        Self {
            config,
            canvas: Rc::default(),
        }
    }

    /// The shared pen settings; every engine reads them at each stroke.
    pub fn engine_config(&self) -> EngineConfigShared {
        self.config.clone()
    }

    /// The note you're looking at (`None` before the first tab exists).
    pub fn canvas(&self) -> Option<InkCanvas> {
        self.canvas.upgrade()
    }

    pub fn set_canvas(&self, canvas: &InkCanvas) {
        self.canvas.set(Some(canvas));
    }
}

/// Switch the engine to `tool`.
fn set_tool(target: &Target, tool: Tool, choices: &Choices) {
    let pen_style = match tool {
        Tool::Pen | Tool::Highlighter => {
            // Pen and highlighter are the same engine "brush" with a
            // different style; the brush reads the style at every stroke.
            let style = if tool == Tool::Highlighter {
                BrushStyle::Marker
            } else {
                pen_type(choices.get("pen.style").as_deref())
            };
            target
                .engine_config()
                .write()
                .pens_config
                .brush_config
                .style = style;
            PenStyle::Brush
        }
        Tool::Eraser => PenStyle::Eraser,
        Tool::Select => PenStyle::Selector,
        Tool::Shapes => PenStyle::Shaper,
        Tool::Text => PenStyle::Typewriter,
        Tool::More => {
            let extra = choices
                .get("more.tool")
                .as_deref()
                .and_then(Extra::from_id)
                .unwrap_or(Extra::VerticalSpace);
            target
                .engine_config()
                .write()
                .pens_config
                .tools_config
                .style = extra.style();
            PenStyle::Tools
        }
    };
    if let Some(canvas) = target.canvas() {
        canvas.edit(|engine| engine.change_pen_style(pen_style));
    }
}

/// The engine brush style for the pen type "ballpoint" or "pencil".
fn pen_type(id: Option<&str>) -> BrushStyle {
    if id == Some("pencil") {
        BrushStyle::Textured
    } else {
        BrushStyle::Solid
    }
}

/// Change the color and/or width of the pen (`highlighter == false`, both
/// its types) or of the highlighter.
fn change_brush(target: &Target, highlighter: bool, color: Option<Color>, width: Option<f64>) {
    let config = target.engine_config();
    let mut config = config.write();
    let brush = &mut config.pens_config.brush_config;
    if highlighter {
        if let Some(color) = color {
            brush.marker_options.stroke_color = Some(color);
        }
        if let Some(width) = width {
            brush.marker_options.stroke_width = width;
            brush.marker_options.update_piet_stroke_style();
        }
    } else {
        if let Some(color) = color {
            brush.solid_options.stroke_color = Some(color);
            brush.textured_options.stroke_color = Some(color);
        }
        if let Some(width) = width {
            brush.solid_options.stroke_width = width;
            brush.solid_options.update_piet_stroke_style();
            brush.textured_options.stroke_width = width;
        }
    }
}

/// Colors + custom color + width for the pen or the highlighter; for the
/// pen also its stroke model, pressure curve and settings button.
fn brush_options(
    target: &Target,
    choices: &Choices,
    highlighter: bool,
    snap_hints: &SnapHints,
) -> gtk4::Box {
    let (colors, widths, name): (&[_], _, _) = if highlighter {
        (&HIGHLIGHTER_COLORS, &HIGHLIGHTER_WIDTHS, "highlighter")
    } else {
        (&PEN_COLORS, &PEN_WIDTHS, "pen")
    };

    let row = options_row();
    // The highlighter's colors and width are only used while it
    // highlights (not while it underlines or strikes through).
    let highlighting = glib::clone!(
        #[strong]
        target,
        move || {
            !highlighter
                || target
                    .engine_config()
                    .read()
                    .pens_config
                    .brush_config
                    .text_mark
                    == TextMark::Highlight
        }
    );
    let highlight_row = options_row();
    let mode = highlighter.then(|| text_mark_choice(target, choices, snap_hints));
    if let Some((mode, lines)) = &mode {
        row.append(mode);
        row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
        let pages = gtk4::Stack::builder().hhomogeneous(false).build();
        pages.add_named(&highlight_row, Some("highlight"));
        pages.add_named(lines, Some("line"));
        let show = glib::clone!(
            #[weak]
            pages,
            move |mode: &adw::ToggleGroup| {
                let highlight = mode.active_name().as_deref() == Some("highlight");
                pages.set_visible_child_name(if highlight { "highlight" } else { "line" });
            }
        );
        show(mode);
        mode.connect_active_name_notify(show);
        row.append(&pages);
    }
    let row_for_highlight = if highlighter { &highlight_row } else { &row };
    row_for_highlight.append(&color_palette(
        colors,
        Some((choices, &format!("{name}.color"))),
        glib::clone!(
            #[strong]
            target,
            #[strong]
            highlighting,
            move |color| {
                if highlighting() {
                    change_brush(&target, highlighter, Some(color), None);
                }
            }
        ),
    ));
    row_for_highlight.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    row_for_highlight.append(&width_control(
        widths,
        Some((choices, &format!("{name}.width"))),
        glib::clone!(
            #[strong]
            target,
            move |width| {
                if highlighting() {
                    change_brush(&target, highlighter, None, Some(width));
                }
            }
        ),
    ));
    if highlighter {
        let tip = hint(snap_hint(TextSnap::Automatic, false));
        snap_hints.borrow_mut().push((tip.clone(), false));
        highlight_row.append(&tip);
    } else {
        row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
        row.append(&stroke_model(target, choices));
        row.append(&pressure_curve(target, choices));
        row.append(&pen_settings(target, choices));
        row.append(&hint("Hold Shift for a straight line"));
    }
    row
}

/// The highlighter's Highlight / Underline / Strike-through choice, and
/// the options shown while underlining or striking through (their own
/// colors). Underlines and strike-throughs snap to PDF text like
/// highlights, and become solid lines on top of it.
fn text_mark_choice(
    target: &Target,
    choices: &Choices,
    snap_hints: &SnapHints,
) -> (adw::ToggleGroup, gtk4::Box) {
    // Highlight color and width as remembered (or the defaults).
    let remembered = glib::clone!(
        #[strong]
        choices,
        move |key: &str, default: f64| {
            choices
                .get(key)
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        }
    );
    let mode = choice_group(
        &[
            (
                "highlight",
                "pen-brush-style-marker-symbolic",
                "Highlight: color behind the text",
            ),
            (
                "underline",
                "text-mark-underline-symbolic",
                "Underline: a line under the text",
            ),
            (
                "strikethrough",
                "text-mark-strikethrough-symbolic",
                "Strike-through: a line through the text",
            ),
        ],
        Some((choices, "highlighter.mark")),
        glib::clone!(
            #[strong]
            target,
            #[strong]
            choices,
            move |id| {
                let mark = match id {
                    "underline" => TextMark::Underline,
                    "strikethrough" => TextMark::StrikeThrough,
                    _ => TextMark::Highlight,
                };
                let (color, width) = if mark == TextMark::Highlight {
                    (
                        choices.get("highlighter.color"),
                        remembered("highlighter.width", HIGHLIGHTER_WIDTHS.presets[1]),
                    )
                } else {
                    (choices.get("textline.color"), TEXT_LINE_DRAWING_WIDTH)
                };
                let default = if mark == TextMark::Highlight {
                    HIGHLIGHTER_COLORS[0]
                } else {
                    TEXT_LINE_COLORS[0]
                };
                let color = color
                    .as_deref()
                    .and_then(color_from_hex)
                    .unwrap_or(rgb(default));
                target
                    .engine_config()
                    .write()
                    .pens_config
                    .brush_config
                    .text_mark = mark;
                change_brush(&target, true, Some(color), Some(width));
            }
        ),
    );
    mode.add_css_class("round");

    let lines = options_row();
    lines.append(&color_palette(
        &TEXT_LINE_COLORS,
        Some((choices, "textline.color")),
        glib::clone!(
            #[strong]
            target,
            move |color| {
                let mark = target
                    .engine_config()
                    .read()
                    .pens_config
                    .brush_config
                    .text_mark;
                if mark != TextMark::Highlight {
                    change_brush(&target, true, Some(color), None);
                }
            }
        ),
    ));
    let tip = hint(snap_hint(TextSnap::Automatic, true));
    snap_hints.borrow_mut().push((tip.clone(), true));
    lines.append(&tip);
    (mode, lines)
}

/// The options of "More tools": which tool it is (vertical space, laser),
/// with a word on how to use it.
fn more_options(target: &Target, choices: &Choices) -> (gtk4::Box, adw::ToggleGroup) {
    let row = options_row();
    let about = hint("");
    let items: Vec<_> = Extra::ALL
        .iter()
        .map(|t| (t.id(), t.icon(), t.name()))
        .collect();
    let extras = choice_group(
        &items,
        Some((choices, "more.tool")),
        glib::clone!(
            #[strong]
            target,
            #[weak]
            about,
            move |id| {
                let Some(extra) = Extra::from_id(id) else {
                    return;
                };
                about.set_label(extra.about());
                about.set_tooltip_text(Some(extra.about()));
                // The engine reads this at every pen event, so it applies
                // at once when "More tools" is the tool in use.
                target
                    .engine_config()
                    .write()
                    .pens_config
                    .tools_config
                    .style = extra.style();
            }
        ),
    );
    extras.add_css_class("round");
    row.append(&extras);
    row.append(&about);
    (row, extras)
}

/// "Modeled ▾": how the pen turns its movement into a line. The
/// highlighter uses it too (the engine has one setting for both).
fn stroke_model(target: &Target, choices: &Choices) -> gtk4::DropDown {
    let models = remembered_dropdown(
        &STROKE_MODELS,
        (choices, "pen.smoothing"),
        STROKE_MODEL_DEFAULT,
        glib::clone!(
            #[strong]
            target,
            move |builder| {
                target
                    .engine_config()
                    .write()
                    .pens_config
                    .brush_config
                    .builder_type = builder;
            }
        ),
    );
    models.set_tooltip_text(Some(
        "Stroke model: how lines are built from the pen's movement \
         (also for the highlighter)",
    ));
    models
}

/// "Linear ▾": how pen pressure changes the width.
fn pressure_curve(target: &Target, choices: &Choices) -> gtk4::DropDown {
    let curves = remembered_dropdown(
        &PRESSURE_CURVES,
        (choices, "pen.pressure"),
        PRESSURE_DEFAULT,
        glib::clone!(
            #[strong]
            target,
            move |curve| {
                let config = target.engine_config();
                let mut config = config.write();
                let brush = &mut config.pens_config.brush_config;
                brush.solid_options.pressure_curve = curve;
                brush.textured_options.pressure_curve = curve;
            }
        ),
    );
    curves.set_tooltip_text(Some(
        "Pressure curve: how pen pressure changes the line width",
    ));
    curves
}

/// The pen's settings button: pen type and pencil grain.
fn pen_settings(target: &Target, choices: &Choices) -> gtk4::MenuButton {
    // Pencil grain: how densely the pencil lays down its dots.
    let grain_label = settings_label("Pencil grain");
    let grain = gtk4::SpinButton::with_range(1.0, 30.0, 1.0);
    grain.set_tooltip_text(Some("More grain: denser, darker pencil lines"));
    grain.set_value(
        choices
            .get("pen.grain")
            .and_then(|g| g.parse().ok())
            .unwrap_or(PENCIL_GRAIN),
    );
    let apply_grain = glib::clone!(
        #[strong]
        target,
        move |grain: &gtk4::SpinButton| {
            target
                .engine_config()
                .write()
                .pens_config
                .brush_config
                .textured_options
                .density = grain.value();
        }
    );
    apply_grain(&grain);
    let memory = choices.clone();
    grain.connect_value_changed(move |grain| {
        apply_grain(grain);
        memory.set("pen.grain", &grain.value().to_string());
    });

    let kind = choice_group(
        &[
            (
                "ballpoint",
                "pen-brush-style-solid-symbolic",
                "Ballpoint: smooth, even ink",
            ),
            (
                "pencil",
                "pen-brush-style-textured-symbolic",
                "Pencil: grainy, like graphite",
            ),
        ],
        Some((choices, "pen.style")),
        glib::clone!(
            #[strong]
            target,
            #[weak]
            grain,
            #[weak]
            grain_label,
            move |id| {
                grain.set_visible(id == "pencil");
                grain_label.set_visible(id == "pencil");
                let config = target.engine_config();
                let mut config = config.write();
                let brush = &mut config.pens_config.brush_config;
                // Only if the brush is the pen right now (not the
                // highlighter); otherwise choosing the pen applies it.
                if !matches!(brush.style, BrushStyle::Marker) {
                    brush.style = pen_type(Some(id));
                }
            }
        ),
    );

    let grid = gtk4::Grid::builder()
        .row_spacing(10)
        .column_spacing(12)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let rows: [(gtk4::Label, gtk4::Widget); 2] = [
        (settings_label("Pen type"), kind.upcast()),
        (grain_label, grain.upcast()),
    ];
    for (i, (label, widget)) in rows.into_iter().enumerate() {
        widget.set_halign(gtk4::Align::Start);
        grid.attach(&label, 0, i as i32, 1, 1);
        grid.attach(&widget, 1, i as i32, 1, 1);
    }
    gtk4::MenuButton::builder()
        .icon_name("settings-symbolic")
        .tooltip_text("Pen type: ballpoint or pencil")
        .popover(&gtk4::Popover::builder().child(&grid).build())
        .build()
}

fn eraser_options(target: &Target, choices: &Choices) -> gtk4::Box {
    let row = options_row();
    row.append(&choice_group(
        &[
            (
                "whole",
                "pen-eraser-trash-colliding-strokes-symbolic",
                "Erase whole strokes",
            ),
            (
                "split",
                "pen-eraser-split-colliding-strokes-symbolic",
                "Erase only where you touch",
            ),
        ],
        Some((choices, "eraser.style")),
        glib::clone!(
            #[strong]
            target,
            move |id| {
                target
                    .engine_config()
                    .write()
                    .pens_config
                    .eraser_config
                    .style = match id {
                    "split" => EraserStyle::SplitCollidingStrokes,
                    _ => EraserStyle::TrashCollidingStrokes,
                };
            }
        ),
    ));
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    row.append(&width_control(
        &ERASER_WIDTHS,
        Some((choices, "eraser.width")),
        glib::clone!(
            #[strong]
            target,
            move |width| target
                .engine_config()
                .write()
                .pens_config
                .eraser_config
                .width = width
        ),
    ));
    row
}

fn select_options(target: &Target, choices: &Choices) -> gtk4::Box {
    let row = options_row();
    row.append(&choice_group(
        &[
            (
                "polygon",
                "pen-selector-polygon-symbolic",
                "Lasso: draw a loop around strokes",
            ),
            (
                "rectangle",
                "pen-selector-rectangle-symbolic",
                "Rectangle: drag a box",
            ),
            (
                "single",
                "pen-selector-single-symbolic",
                "Single: tap one stroke",
            ),
            (
                "path",
                "pen-selector-intersectingpath-symbolic",
                "Line: select strokes your line crosses",
            ),
        ],
        Some((choices, "select.style")),
        glib::clone!(
            #[strong]
            target,
            move |id| {
                target
                    .engine_config()
                    .write()
                    .pens_config
                    .selector_config
                    .style = match id {
                    "rectangle" => SelectorStyle::Rectangle,
                    "single" => SelectorStyle::Single,
                    "path" => SelectorStyle::IntersectingPath,
                    _ => SelectorStyle::Polygon,
                };
            }
        ),
    ));
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));

    // Recolor the selected strokes: one button, its colors in a popup
    // (plain buttons: each click applies a color).
    let popover = gtk4::Popover::new();
    let colors = color_palette(
        &PEN_COLORS,
        None,
        glib::clone!(
            #[strong]
            target,
            #[weak]
            popover,
            move |color| {
                if let Some(canvas) = target.canvas() {
                    canvas.edit(|engine| engine.change_selection_stroke_colors(color));
                }
                popover.popdown();
            }
        ),
    );
    popover.set_child(Some(&colors));
    row.append(
        &gtk4::MenuButton::builder()
            .icon_name("color-select-symbolic")
            .tooltip_text("Recolor the selected strokes")
            .popover(&popover)
            .css_classes(["flat"])
            .build(),
    );

    row.append(&hint("Delete removes · Ctrl+C copies · Ctrl+V pastes"));
    row
}

fn shape_options(target: &Target, choices: &Choices) -> gtk4::Box {
    let row = options_row();
    // The shapes are in a small gallery behind one button, which shows the
    // chosen shape (10 buttons in the bar would be too wide).
    let picker = gtk4::MenuButton::builder()
        .tooltip_text("Shape")
        .always_show_arrow(true)
        .build();
    let items: Vec<_> = SHAPES
        .iter()
        .map(|&(id, icon, tip, _)| (id, icon, tip))
        .collect();
    let gallery = choice_group(
        &items,
        Some((choices, "shapes.shape")),
        glib::clone!(
            #[strong]
            target,
            #[weak]
            picker,
            move |id| {
                if let Some(&(_, icon, tooltip, shape)) = SHAPES.iter().find(|s| s.0 == id) {
                    target
                        .engine_config()
                        .write()
                        .pens_config
                        .shaper_config
                        .builder_type = shape;
                    picker.set_icon_name(icon);
                    picker.set_tooltip_text(Some(tooltip));
                    picker.popdown();
                }
            }
        ),
    );
    picker.set_popover(Some(&gtk4::Popover::builder().child(&gallery).build()));
    row.append(&picker);
    row.append(&choice_group(
        &[
            ("smooth", "pen-shaper-style-smooth-symbolic", "Neat lines"),
            (
                "rough",
                "pen-shaper-style-rough-symbolic",
                "Hand-drawn look",
            ),
        ],
        Some((choices, "shapes.style")),
        glib::clone!(
            #[strong]
            target,
            move |id| {
                target
                    .engine_config()
                    .write()
                    .pens_config
                    .shaper_config
                    .style = if id == "rough" {
                    ShaperStyle::Rough
                } else {
                    ShaperStyle::Smooth
                };
            }
        ),
    ));
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));

    // Outline color, and optionally the same color, light, as fill.
    let color = Rc::new(Cell::new(rgb(PEN_COLORS[0])));
    let fill = gtk4::ToggleButton::builder()
        .icon_name("fill-color-symbolic")
        .tooltip_text("Fill shapes")
        .css_classes(["flat"])
        .active(choices.get("shapes.fill").as_deref() == Some("true"))
        .build();
    let apply = Rc::new(glib::clone!(
        #[strong]
        target,
        #[weak]
        fill,
        #[strong]
        color,
        move || {
            let outline = color.get();
            let filling = fill.is_active().then_some(Color { a: 0.25, ..outline });
            let config = target.engine_config();
            let mut config = config.write();
            let shaper = &mut config.pens_config.shaper_config;
            shaper.smooth_options.stroke_color = Some(outline);
            shaper.smooth_options.fill_color = filling;
            shaper.rough_options.stroke_color = Some(outline);
            shaper.rough_options.fill_color = filling;
        }
    ));
    row.append(&color_palette(
        &PEN_COLORS,
        Some((choices, "shapes.color")),
        {
            let (apply, color) = (apply.clone(), color.clone());
            move |c| {
                color.set(c);
                apply();
            }
        },
    ));
    let memory = choices.clone();
    fill.connect_toggled(move |fill| {
        apply();
        memory.set("shapes.fill", &fill.is_active().to_string());
    });
    row.append(&fill);
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    row.append(&width_control(
        &PEN_WIDTHS,
        Some((choices, "shapes.width")),
        glib::clone!(
            #[strong]
            target,
            move |width| {
                let config = target.engine_config();
                let mut config = config.write();
                let shaper = &mut config.pens_config.shaper_config;
                shaper.smooth_options.stroke_width = width;
                shaper.smooth_options.update_piet_stroke_style();
                shaper.rough_options.stroke_width = width;
            }
        ),
    ));
    row.append(&hint("Hold Ctrl for straight lines, squares and circles"));
    row
}

/// Change the style of new text boxes, and of the text box being edited.
fn change_text_style(target: &Target, f: impl Fn(&mut TextStyle)) {
    f(&mut target
        .engine_config()
        .write()
        .pens_config
        .typewriter_config
        .text_style);
    if let Some(canvas) = target.canvas() {
        canvas.edit(|engine| engine.text_selection_change_style(f));
    }
}

/// Bold, for `toggle_text_attribute`.
pub const BOLD: TextAttribute = TextAttribute::FontWeight(700);
/// Italic, for `toggle_text_attribute`.
pub const ITALIC: TextAttribute = TextAttribute::Style(FontStyle::Italic);

/// Bold or italic on/off for the selected text (or what's typed next).
pub fn toggle_text_attribute(canvas: &InkCanvas, attribute: TextAttribute) {
    canvas.edit(|engine| engine.text_selection_toggle_attribute(attribute));
    canvas.grab_focus(); // keep typing
}

fn text_options(target: &Target, choices: &Choices) -> gtk4::Box {
    let row = options_row();

    // Our own fonts first (they look the same on every computer), then the
    // fonts installed here.
    let mut families: Vec<String> = crate::fonts::BUNDLED_FONTS.map(String::from).to_vec();
    let mut installed: Vec<String> = row
        .pango_context()
        .list_families()
        .iter()
        .map(|f| f.name().to_string())
        .filter(|name| !families.contains(name))
        .collect();
    installed.sort_by_key(|name| name.to_lowercase());
    families.extend(installed);
    let names: Vec<&str> = families.iter().map(String::as_str).collect();
    let font = gtk4::DropDown::from_strings(&names);
    font.set_enable_search(true);
    font.set_expression(Some(gtk4::PropertyExpression::new(
        gtk4::StringObject::static_type(),
        None::<&gtk4::Expression>,
        "string",
    )));
    font.set_tooltip_text(Some(
        "Font. Noto Sans and Noto Serif come with Vesper and look the same on \
         every computer; other fonts may look different elsewhere.",
    ));
    // The font you used last, if this computer has it; else our default.
    if let Some(i) = choices
        .get("text.font")
        .and_then(|stored| families.iter().position(|f| *f == stored))
    {
        font.set_selected(i as u32);
    }
    let pick_font = glib::clone!(
        #[strong]
        target,
        move |font: &gtk4::DropDown| {
            let name = font
                .selected_item()
                .and_downcast::<gtk4::StringObject>()
                .map(|s| s.string().to_string());
            if let Some(name) = &name {
                change_text_style(&target, |style| style.font_family = name.clone());
            }
            name
        }
    );
    pick_font(&font);
    let memory = choices.clone();
    font.connect_selected_notify(glib::clone!(
        #[strong]
        target,
        move |font| {
            if let Some(name) = pick_font(font) {
                memory.set("text.font", &name);
            }
            if let Some(canvas) = target.canvas() {
                canvas.grab_focus(); // keep typing in the text box
            }
        }
    ));
    row.append(&font);

    let size = gtk4::SpinButton::with_range(TextStyle::FONT_SIZE_MIN, 200.0, 1.0);
    size.set_tooltip_text(Some("Text size"));
    size.set_value(
        choices
            .get("text.size")
            .and_then(|s| s.parse().ok())
            .unwrap_or(TEXT_SIZE),
    );
    let pick_size = glib::clone!(
        #[strong]
        target,
        move |size: &gtk4::SpinButton| {
            let value = size.value();
            change_text_style(&target, |style| style.font_size = value);
        }
    );
    pick_size(&size);
    let memory = choices.clone();
    size.connect_value_changed(move |size| {
        pick_size(size);
        memory.set("text.size", &size.value().to_string());
    });
    row.append(&size);

    // Bold / italic for the selected text (or what's typed next).
    for (icon, tooltip, attribute) in [
        ("text-bold-symbolic", "Bold", BOLD),
        ("text-italic-symbolic", "Italic", ITALIC),
    ] {
        let button = gtk4::Button::builder()
            .icon_name(icon)
            .tooltip_text(tooltip)
            .css_classes(["flat"])
            .build();
        button.connect_clicked(glib::clone!(
            #[strong]
            target,
            move |_| {
                if let Some(canvas) = target.canvas() {
                    toggle_text_attribute(&canvas, attribute.clone());
                }
            }
        ));
        row.append(&button);
    }
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    row.append(&color_palette(
        &PEN_COLORS,
        Some((choices, "text.color")),
        glib::clone!(
            #[strong]
            target,
            move |color| {
                target
                    .engine_config()
                    .write()
                    .pens_config
                    .typewriter_config
                    .text_style
                    .color = color;
                if let Some(canvas) = target.canvas() {
                    canvas.edit(|engine| engine.text_change_color(color));
                }
            }
        ),
    ));
    row.append(&hint(
        "Click to add a text box · drag its edge to change the width",
    ));
    row
}

// --- Small reusable widgets --------------------------------------------------

/// A small grey tip at the end of a tool's options.
fn hint(text: &str) -> gtk4::Label {
    gtk4::Label::builder()
        .label(text)
        .tooltip_text(text)
        // shrinks to "…" first when the window is narrow
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .css_classes(["dim-label", "caption"])
        .build()
}

fn options_row() -> gtk4::Box {
    gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .valign(gtk4::Align::Center)
        .build()
}

fn rgb((r, g, b): (f64, f64, f64)) -> Color {
    Color::new(r, g, b, 1.0)
}

/// A label in a settings popover.
fn settings_label(text: &str) -> gtk4::Label {
    gtk4::Label::builder().label(text).xalign(0.0).build()
}

/// A drop-down list of `items`. The button shows the chosen name; the open
/// list also explains each choice. Starts with the remembered item (or
/// `default`) and calls `on_change` for it right away.
fn remembered_dropdown<T: Copy + 'static>(
    items: &'static [Choice<T>],
    (choices, key): (&Choices, &str),
    default: &str,
    on_change: impl Fn(T) + 'static,
) -> gtk4::DropDown {
    let names: Vec<&str> = items.iter().map(|item| item.1).collect();
    let dropdown = gtk4::DropDown::from_strings(&names);

    // In the open list: the name, and under it a grey explanation.
    let list = gtk4::SignalListItemFactory::new();
    list.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let lines = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        lines.append(&gtk4::Label::builder().xalign(0.0).build());
        lines.append(
            &gtk4::Label::builder()
                .xalign(0.0)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
        item.set_child(Some(&lines));
    });
    list.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let (Some(&(_, name, about, _)), Some(lines)) = (
            items.get(item.position() as usize),
            item.child().and_downcast::<gtk4::Box>(),
        ) else {
            return;
        };
        let name_label = lines.first_child().and_downcast::<gtk4::Label>();
        let about_label = lines.last_child().and_downcast::<gtk4::Label>();
        if let (Some(name_label), Some(about_label)) = (name_label, about_label) {
            name_label.set_label(name);
            about_label.set_label(about);
        }
    });
    dropdown.set_list_factory(Some(&list));

    let position = |id: &str| items.iter().position(|item| item.0 == id);
    let start = choices
        .get(key)
        .and_then(|id| position(&id))
        .or_else(|| position(default))
        .unwrap_or(0);
    dropdown.set_selected(start as u32);
    on_change(items[start].3);
    let (choices, key) = (choices.clone(), key.to_string());
    dropdown.connect_selected_notify(move |dropdown| {
        if let Some(&(id, _, _, value)) = items.get(dropdown.selected() as usize) {
            on_change(value);
            choices.set(&key, id);
        }
    });
    dropdown
}

/// Icon buttons where exactly one is chosen: `items` are (id, icon, tooltip).
/// The remembered item (or the first) starts selected, and `on_change(id)`
/// is called for it right away, so the engine always matches what the
/// buttons show.
fn choice_group(
    items: &[(&str, &str, &str)],
    memory: Memory,
    on_change: impl Fn(&str) + 'static,
) -> adw::ToggleGroup {
    let group = adw::ToggleGroup::new();
    for &(id, icon, tooltip) in items {
        group.add(
            adw::Toggle::builder()
                .name(id)
                .icon_name(icon)
                .tooltip(tooltip)
                .build(),
        );
    }
    let start = memory
        .and_then(|(choices, key)| choices.get(key))
        .filter(|id| items.iter().any(|item| item.0 == id))
        .unwrap_or_else(|| items[0].0.to_string());
    group.set_active_name(Some(&start));
    on_change(&start);
    let memory = own(memory);
    group.connect_active_name_notify(move |group| {
        if let Some(id) = group.active_name() {
            on_change(&id);
            if let Some((choices, key)) = &memory {
                choices.set(key, &id);
            }
        }
    });
    group
}

/// A row of round color buttons plus a "custom color" button.
///
/// With `memory`: the chosen color stays highlighted, and the remembered
/// color (or the first) is applied right away (pen, highlighter, text color).
/// Without: plain buttons, each click calls `on_pick` (recolor).
fn color_palette(
    colors: &[(f64, f64, f64)],
    memory: Memory,
    on_pick: impl Fn(Color) + Clone + 'static,
) -> gtk4::Box {
    let selectable = memory.is_some();
    let stored = memory
        .and_then(|(choices, key)| choices.get(key))
        .and_then(|hex| color_from_hex(&hex));
    let memory = own(memory);
    // Don't store anything while setting up (that is no change).
    let ready = Rc::new(Cell::new(false));
    let remember = {
        let ready = ready.clone();
        move |color: Color| {
            if let (true, Some((choices, key))) = (ready.get(), &memory) {
                choices.set(key, &color_to_hex(color));
            }
        }
    };

    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    let mut swatches: Vec<gtk4::ToggleButton> = Vec::new();
    for &c in colors {
        let on_pick = on_pick.clone();
        if selectable {
            let swatch = gtk4::ToggleButton::builder()
                .child(&dot(rgb(c), 18.0))
                .css_classes(["flat", "circular"])
                .build();
            swatch.set_group(swatches.first());
            // The remembered color is applied when it is highlighted at
            // start; after that, every click applies its color, also a click
            // on the color that is highlighted already (e.g. to color
            // selected text in that color).
            let starting = {
                let (ready, on_pick) = (ready.clone(), on_pick.clone());
                move |b: &gtk4::ToggleButton| {
                    if b.is_active() && !ready.get() {
                        on_pick(rgb(c));
                    }
                }
            };
            swatch.connect_toggled(starting);
            let remember = remember.clone();
            swatch.connect_clicked(move |_| {
                on_pick(rgb(c));
                remember(rgb(c));
            });
            row.append(&swatch);
            swatches.push(swatch);
        } else {
            let button = gtk4::Button::builder()
                .child(&dot(rgb(c), 18.0))
                .css_classes(["flat", "circular"])
                .build();
            button.connect_clicked(move |_| on_pick(rgb(c)));
            row.append(&button);
        }
    }

    // Any other color, from the system color chooser.
    let (r, g, b) = colors[0];
    let custom = gtk4::ColorDialogButton::new(Some(gtk4::ColorDialog::new()));
    custom.set_tooltip_text(Some("Custom color"));
    custom.set_rgba(&gdk::RGBA::new(r as f32, g as f32, b as f32, 1.0));
    {
        let (swatches, on_pick) = (swatches.clone(), on_pick.clone());
        custom.connect_rgba_notify(move |button| {
            // A custom color is not one of the swatches: un-highlight them,
            // so a click on any swatch applies it again.
            for swatch in &swatches {
                swatch.set_active(false);
            }
            let c = button.rgba();
            let color = Color::new(
                c.red().into(),
                c.green().into(),
                c.blue().into(),
                c.alpha().into(),
            );
            on_pick(color);
            remember(color);
        });
    }
    row.append(&custom);

    // Start with the remembered color: a swatch, or else the custom color.
    if selectable {
        match stored.and_then(|s| colors.iter().position(|&c| same_color(rgb(c), s))) {
            Some(i) => swatches[i].set_active(true),
            None => match stored {
                Some(s) => custom.set_rgba(&gdk::RGBA::new(
                    s.r as f32, s.g as f32, s.b as f32, s.a as f32,
                )),
                None => swatches[0].set_active(true),
            },
        }
    }
    ready.set(true);
    row
}

/// A tool's width: preset dots of growing size, a slider and a number box,
/// all kept in step. The slider moves on a log scale, so thin widths are as
/// easy to set as thick ones. The remembered width (or the second preset)
/// is applied right away.
fn width_control(widths: &Widths, memory: Memory, on_pick: impl Fn(f64) + 'static) -> gtk4::Box {
    let (min, max) = (widths.min, widths.max);
    let start = memory
        .and_then(|(choices, key)| choices.get(key))
        .and_then(|w| w.parse::<f64>().ok())
        .filter(|w| w.is_finite())
        .map_or(widths.presets[1], |w| w.clamp(min, max));
    let memory = own(memory);
    let ready = Rc::new(Cell::new(false));
    let ready_now = ready.clone();

    let number = gtk4::SpinButton::with_range(min, max, 0.5);
    number.set_digits(1);
    number.set_numeric(true);
    number.set_width_chars(4);
    number.set_tooltip_text(Some("Width in px at 100 % zoom: type any size"));
    number.set_value(start);
    // The slider does the stepping: hide the box's own − and + buttons so
    // the tool bar stays narrow (arrow keys and the mouse wheel still step).
    let mut part = number.first_child();
    while let Some(widget) = part {
        part = widget.next_sibling();
        if widget.is::<gtk4::Button>() {
            widget.set_visible(false);
        }
    }

    let slider = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, min.ln(), max.ln(), 0.01);
    slider.set_draw_value(false);
    slider.set_width_request(90);
    slider.set_tooltip_text(Some("Width"));
    slider.set_value(start.ln());

    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    let mut presets: Vec<(f64, gtk4::ToggleButton)> = Vec::new();
    for &w in &widths.presets {
        // Dot size between 4 and 18 px, relative to the largest preset.
        let size = 4.0 + 14.0 * (w / widths.presets[3]).sqrt();
        let button = gtk4::ToggleButton::builder()
            .child(&dot(Color::new(0.25, 0.25, 0.25, 1.0), size))
            .css_classes(["flat", "circular"])
            .tooltip_text(format!("Width {w}"))
            .build();
        button.set_group(presets.first().map(|(_, b)| b));
        button.connect_toggled(glib::clone!(
            #[weak]
            number,
            move |b| {
                if b.is_active() {
                    number.set_value(w);
                }
            }
        ));
        row.append(&button);
        presets.push((w, button));
    }

    // Every change ends here: tell the engine, light up the matching
    // preset (none for other widths) and remember it.
    let apply = move |w: f64| {
        on_pick(w);
        for (preset, button) in &presets {
            button.set_active(same_width(w, *preset));
        }
        if let (true, Some((choices, key))) = (ready.get(), &memory) {
            choices.set(key, &w.to_string());
        }
    };
    apply(start);

    // The number box leads; the slider follows it. `syncing`: the slider
    // is being moved to match the number (or the other way round), so
    // don't move the other one back.
    let syncing = Rc::new(Cell::new(false));
    number.connect_value_changed(glib::clone!(
        #[weak]
        slider,
        #[strong]
        syncing,
        move |number| {
            let w = number.value();
            apply(w);
            if !syncing.replace(true) {
                slider.set_value(w.ln());
                syncing.set(false);
            }
        }
    ));
    slider.connect_value_changed(glib::clone!(
        #[weak]
        number,
        move |slider| {
            if syncing.replace(true) {
                return;
            }
            // 0.1 px steps are fine enough for any pen.
            number.set_value((slider.value().exp() * 10.0).round() / 10.0);
            syncing.set(false);
        }
    ));
    ready_now.set(true);

    row.append(&slider);
    row.append(&number);
    row
}

/// Equal widths, as far as the tool bar can tell.
fn same_width(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A filled circle of `size` px, drawn with cairo.
pub(crate) fn dot(color: Color, size: f64) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::builder()
        .content_width(20)
        .content_height(20)
        .build();
    area.set_draw_func(move |_, cr, w, h| {
        cr.arc(
            w as f64 / 2.0,
            h as f64 / 2.0,
            size / 2.0,
            0.0,
            std::f64::consts::TAU,
        );
        cr.set_source_rgba(color.r, color.g, color.b, color.a);
        let _ = cr.fill_preserve();
        // Thin outline so white/yellow dots stay visible.
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    });
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The buttons must apply their starting value to the engine settings
    /// right away; otherwise the tool bar shows one thing and the engine
    /// does another (this happened with the Select tool: Lasso shown,
    /// Rectangle used).
    ///
    /// GTK may only be used from one thread: `test_synced` runs this on
    /// the one thread all GTK tests share.
    #[test]
    fn widgets_apply_their_starting_value() {
        gtk4::test_synced(|| {
            let picked = Rc::new(RefCell::new(Vec::<String>::new()));
            let p = picked.clone();
            let group = choice_group(&[("a", "", ""), ("b", "", "")], None, move |id| {
                p.borrow_mut().push(id.to_string())
            });
            assert_eq!(*picked.borrow(), ["a"]);
            group.set_active_name(Some("b"));
            assert_eq!(*picked.borrow(), ["a", "b"]);

            let color = Rc::new(RefCell::new(None));
            let c = color.clone();
            color_palette(
                &HIGHLIGHTER_COLORS,
                Some((&Choices::default(), "c")),
                move |col| *c.borrow_mut() = Some(col),
            );
            assert_eq!(*color.borrow(), Some(rgb(HIGHLIGHTER_COLORS[0])));

            // Recolor buttons must NOT apply anything until clicked.
            let recolored = Rc::new(RefCell::new(None));
            let r = recolored.clone();
            color_palette(&PEN_COLORS, None, move |col| *r.borrow_mut() = Some(col));
            assert_eq!(*recolored.borrow(), None);

            let width = Rc::new(RefCell::new(0.0));
            let w = width.clone();
            width_control(&PEN_WIDTHS, None, move |x| *w.borrow_mut() = x);
            assert_eq!(*width.borrow(), PEN_WIDTHS.presets[1]);
        });
    }

    /// Any width can be slid or typed, not only the presets, and the
    /// presets, slider and number box always show the same width.
    #[test]
    fn widths_can_be_any_size() {
        gtk4::test_synced(|| {
            let stored = [("w".to_string(), "3.5".to_string())].into();
            let choices = Choices::new(stored, |_| {});
            let picked = Rc::new(Cell::new(0.0));
            let p = picked.clone();
            let row = width_control(&PEN_WIDTHS, Some((&choices, "w")), move |w| p.set(w));

            let (mut presets, mut slider, mut number) = (Vec::new(), None, None);
            let mut child = row.first_child();
            while let Some(widget) = child {
                child = widget.next_sibling();
                if let Some(b) = widget.downcast_ref::<gtk4::ToggleButton>() {
                    presets.push(b.clone());
                } else if let Some(s) = widget.downcast_ref::<gtk4::Scale>() {
                    slider = Some(s.clone());
                } else if let Some(n) = widget.downcast_ref::<gtk4::SpinButton>() {
                    number = Some(n.clone());
                }
            }
            let (slider, number) = (slider.unwrap(), number.unwrap());
            let shows = |w: f64| {
                assert_eq!(picked.get(), w);
                assert_eq!(number.value(), w);
                assert!((slider.value() - w.ln()).abs() < 1e-9, "slider at {w}");
                let lit: Vec<_> = presets.iter().map(|b| b.is_active()).collect();
                let expected: Vec<_> = PEN_WIDTHS.presets.iter().map(|&p| p == w).collect();
                assert_eq!(lit, expected, "presets at {w}");
            };

            // The remembered width is not a preset: none is lit.
            shows(3.5);
            presets[3].set_active(true);
            shows(8.0);
            assert_eq!(choices.get("w").as_deref(), Some("8"));
            // The slider gives round 0.1 px steps.
            slider.set_value(20.0_f64.ln());
            shows(20.0);
            assert_eq!(choices.get("w").as_deref(), Some("20"));
            number.set_value(2.0);
            shows(2.0);
            // Out of range: the nearest allowed width.
            number.set_value(1000.0);
            shows(PEN_WIDTHS.max);
        });
    }

    #[test]
    fn colors_survive_the_settings_file() {
        for c in PEN_COLORS.iter().chain(&HIGHLIGHTER_COLORS) {
            let back = color_from_hex(&color_to_hex(rgb(*c))).unwrap();
            assert!(same_color(back, rgb(*c)), "{c:?}");
        }
        assert_eq!(color_to_hex(Color::new(0.2, 0.4, 0.6, 1.0)), "#336699ff");
        assert!(color_from_hex("336699ff").is_none());
        assert!(color_from_hex("#zz6699ff").is_none());
    }

    /// The whole tool bar on a real canvas: the Shapes and Text tools start
    /// with what they show (first shape, our font, size 16, first color).
    #[test]
    fn new_tools_apply_their_starting_settings() {
        gtk4::test_synced(|| {
            crate::fonts::register(&crate::data_dir().join("fonts"));
            let canvas = InkCanvas::new();
            let toolbar = build(&Target::new(canvas.engine_config()), &Choices::default());
            toolbar.show_on(&canvas);

            let config = canvas.engine_config();
            let config = config.read();
            let text = &config.pens_config.typewriter_config.text_style;
            assert_eq!(text.font_family, crate::fonts::DEFAULT_FONT);
            assert_eq!(text.font_size, TEXT_SIZE);
            assert_eq!(text.color, rgb(PEN_COLORS[0]));
            let shaper = &config.pens_config.shaper_config;
            assert!(matches!(shaper.builder_type, ShapeBuilderType::Line));
            assert!(matches!(shaper.style, ShaperStyle::Smooth));
            assert_eq!(shaper.smooth_options.stroke_color, Some(rgb(PEN_COLORS[0])));
            assert_eq!(shaper.smooth_options.fill_color, None);
            assert_eq!(shaper.smooth_options.stroke_width, PEN_WIDTHS.presets[1]);
            let brush = &config.pens_config.brush_config;
            assert!(matches!(brush.style, BrushStyle::Solid));
            assert!(matches!(brush.builder_type, PenPathBuilderType::Modeled));
            assert!(matches!(
                brush.solid_options.pressure_curve,
                PressureCurve::Linear
            ));
        });
    }

    /// Every `T` inside `widget`, in order.
    fn all<T: IsA<gtk4::Widget>>(widget: &gtk4::Widget) -> Vec<T> {
        let mut found = Vec::new();
        if let Some(w) = widget.downcast_ref::<T>() {
            found.push(w.clone());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            found.extend(all::<T>(&c));
            child = c.next_sibling();
        }
        found
    }

    /// The colors given to parts of the (only) text box.
    fn text_colors(canvas: &InkCanvas) -> Vec<(std::ops::Range<usize>, Color)> {
        let content = canvas.engine_ref().extract_document_content();
        let Some(vesper_engine::strokes::Stroke::TextStroke(text)) =
            content.strokes.first().map(|s| &**s)
        else {
            panic!("no text box");
        };
        text.text_style
            .ranged_text_attributes
            .iter()
            .filter_map(|a| match a.attribute {
                TextAttribute::TextColor(c) => Some((a.range.clone(), c)),
                _ => None,
            })
            .collect()
    }

    /// Select a word in a text box, click a color in the Text tool's bar:
    /// that word gets the color. Also for the color that is already
    /// highlighted in the bar (clicking it used to do nothing).
    #[test]
    fn selected_text_takes_the_clicked_color() {
        gtk4::test_synced(|| {
            let canvas = InkCanvas::new();
            let toolbar = build(&Target::new(canvas.engine_config()), &Choices::default());
            toolbar.show_on(&canvas);
            toolbar.tools.set_active_name(Some(Tool::Text.id()));
            canvas.edit(|engine| engine.insert_text("hello world".into(), None));
            canvas.engine_mut().text_select_closest_word();
            assert!(text_colors(&canvas).is_empty());

            let stack = all::<gtk4::Stack>(toolbar.widget.upcast_ref())
                .into_iter()
                .find(|s| s.child_by_name(Tool::Text.id()).is_some())
                .unwrap();
            // The color buttons (not the font list's own button).
            let swatches =
                all::<gtk4::ToggleButton>(&stack.child_by_name(Tool::Text.id()).unwrap())
                    .into_iter()
                    .filter(|t| t.ancestor(gtk4::DropDown::static_type()).is_none())
                    .collect::<Vec<_>>();
            assert_eq!(swatches.len(), PEN_COLORS.len());
            assert!(swatches[0].is_active(), "black starts highlighted");

            // The highlighted color (black).
            swatches[0].emit_clicked();
            assert_eq!(text_colors(&canvas), vec![(6..11, rgb(PEN_COLORS[0]))]);
            // Another color.
            swatches[2].emit_clicked();
            assert_eq!(text_colors(&canvas), vec![(6..11, rgb(PEN_COLORS[2]))]);
        });
    }

    /// Pasting text with another tool makes a text box and keeps the tool;
    /// with the Text tool it goes into the text box. When the note switches
    /// tools by itself (pasting strokes selects them), the bar follows.
    #[test]
    fn paste_keeps_the_tool_bar_and_the_note_in_step() {
        use vesper_engine::engine::StrokeContent;
        use vesper_engine::strokes::resize::ImageSizeOption;
        gtk4::test_synced(|| {
            let canvas = InkCanvas::new();
            let toolbar = build(&Target::new(canvas.engine_config()), &Choices::default());
            toolbar.show_on(&canvas);
            toolbar.follow(&canvas);
            let shown = || toolbar.tools.active_name().map(|n| n.to_string());
            let strokes = || canvas.engine_ref().extract_document_content().strokes.len();

            // Pen: a text box, and still the pen.
            toolbar.tools.set_active_name(Some(Tool::Pen.id()));
            canvas.edit(|engine| engine.insert_text("pasted".into(), None));
            assert_eq!(strokes(), 1);
            assert_eq!(canvas.engine_ref().current_pen_style(), PenStyle::Brush);
            assert_eq!(shown().as_deref(), Some(Tool::Pen.id()));

            // Text tool, editing a box: the text goes into that box.
            toolbar.tools.set_active_name(Some(Tool::Text.id()));
            canvas.edit(|engine| engine.insert_text("one".into(), None));
            canvas.edit(|engine| engine.insert_text(" two".into(), None));
            assert_eq!(strokes(), 2);
            assert_eq!(shown().as_deref(), Some(Tool::Text.id()));

            // Pasted strokes are selected with the Select tool: the bar shows it.
            toolbar.tools.set_active_name(Some(Tool::Pen.id()));
            let content = canvas.engine_ref().extract_document_content();
            canvas.edit(|engine| {
                engine.insert_stroke_content(
                    StrokeContent::default().with_strokes(content.strokes.clone()),
                    na::vector![10.0, 10.0],
                    ImageSizeOption::RespectOriginalSize,
                )
            });
            assert_eq!(canvas.engine_ref().current_pen_style(), PenStyle::Selector);
            assert_eq!(shown().as_deref(), Some(Tool::Select.id()));
            // And choosing the pen again works.
            toolbar.tools.set_active_name(Some(Tool::Pen.id()));
            assert_eq!(canvas.engine_ref().current_pen_style(), PenStyle::Brush);
        });
    }

    #[test]
    fn engine_tools_map_to_bar_tools() {
        use PenStyle::*;
        assert_eq!(
            tool_for(Brush, false, Some(Tool::Highlighter)),
            Tool::Highlighter
        );
        assert_eq!(tool_for(Brush, false, Some(Tool::Text)), Tool::Pen);
        assert_eq!(tool_for(Brush, true, Some(Tool::Select)), Tool::Highlighter);
        assert_eq!(tool_for(Selector, false, Some(Tool::Pen)), Tool::Select);
        assert_eq!(tool_for(Typewriter, false, None), Tool::Text);
        assert_eq!(tool_for(Eraser, false, None), Tool::Eraser);
        assert_eq!(tool_for(Shaper, false, None), Tool::Shapes);
        assert_eq!(tool_for(Tools, false, None), Tool::More);
    }

    /// The toggle group (anywhere in `widget`) that has a toggle `name`.
    fn group_with(widget: &gtk4::Widget, name: &str) -> Option<adw::ToggleGroup> {
        if let Some(group) = widget.downcast_ref::<adw::ToggleGroup>()
            && group.toggle_by_name(name).is_some()
        {
            return Some(group.clone());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            if let Some(found) = group_with(&c, name) {
                return Some(found);
            }
            child = c.next_sibling();
        }
        None
    }

    #[test]
    fn more_tools_and_underlining() {
        gtk4::test_synced(|| {
            crate::fonts::register(&crate::data_dir().join("fonts"));
            let blue = color_to_hex(rgb(TEXT_LINE_COLORS[1]));
            let stored: BTreeMap<String, String> = [
                ("more.tool", "laser"),
                ("highlighter.mark", "underline"),
                ("textline.color", blue.as_str()),
                ("highlighter.color", "#336699ff"),
                ("highlighter.width", "22"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
            let choices = Choices::new(stored, |_| {});
            let canvas = InkCanvas::new();
            let toolbar = build(&Target::new(canvas.engine_config()), &choices);
            toolbar.show_on(&canvas);
            let brush = || {
                canvas
                    .engine_config()
                    .read()
                    .pens_config
                    .brush_config
                    .clone()
            };
            let tool_style = || canvas.engine_config().read().pens_config.tools_config.style;

            // Underlining: its own color, a thin line while drawing.
            assert_eq!(brush().text_mark, TextMark::Underline);
            let marker = brush().marker_options;
            assert!(same_color(
                marker.stroke_color.unwrap(),
                rgb(TEXT_LINE_COLORS[1])
            ));
            assert_eq!(marker.stroke_width, TEXT_LINE_DRAWING_WIDTH);
            // Back to highlighting: the highlight color and width return.
            let mode = group_with(toolbar.widget.upcast_ref(), "strikethrough").unwrap();
            mode.set_active_name(Some("highlight"));
            assert_eq!(brush().text_mark, TextMark::Highlight);
            let marker = brush().marker_options;
            assert!(same_color(
                marker.stroke_color.unwrap(),
                Color::new(0.2, 0.4, 0.6, 1.0)
            ));
            assert_eq!(marker.stroke_width, 22.0);
            assert_eq!(
                choices.get("highlighter.mark").as_deref(),
                Some("highlight")
            );

            // "More tools" is the remembered laser, and shows its icon.
            assert_eq!(tool_style(), ToolStyle::Laser);
            let more = toolbar.tools.toggle_by_name("more").unwrap();
            assert_eq!(more.icon_name().as_deref(), Some(Extra::Laser.icon()));
            toolbar.tools.set_active_name(Some("more"));
            assert!(matches!(
                canvas.engine_ref().current_pen_style_w_override(),
                PenStyle::Tools
            ));
            toolbar.extras.set_active_name(Some("verticalspace"));
            assert_eq!(tool_style(), ToolStyle::VerticalSpace);
            assert_eq!(
                more.icon_name().as_deref(),
                Some(Extra::VerticalSpace.icon())
            );
            assert_eq!(choices.get("more.tool").as_deref(), Some("verticalspace"));
        });
    }

    #[test]
    fn vertical_space_moves_the_writing_below_and_the_laser_leaves_nothing() {
        use crate::testutil::draw_stroke;
        gtk4::test_synced(|| {
            let canvas = InkCanvas::new();
            let toolbar = build(&Target::new(canvas.engine_config()), &Choices::default());
            toolbar.show_on(&canvas);
            let mut engine = canvas.engine_mut();
            draw_stroke(&mut engine, &[(100.0, 100.0), (300.0, 100.0)]);
            draw_stroke(&mut engine, &[(100.0, 400.0), (300.0, 400.0)]);
            let tops = |engine: &vesper_engine::Engine| -> Vec<f64> {
                let mut tops: Vec<f64> = engine
                    .extract_document_content()
                    .strokes
                    .iter()
                    .map(|s| vesper_compose::shapes::Shapeable::bounds(&**s).mins.y)
                    .collect();
                tops.sort_by(f64::total_cmp);
                tops
            };
            let before = tops(&engine);
            drop(engine);

            // Drag down 100 from between the two lines.
            toolbar.tools.set_active_name(Some("more"));
            toolbar.extras.set_active_name(Some("verticalspace"));
            let mut engine = canvas.engine_mut();
            draw_stroke(&mut engine, &[(200.0, 250.0), (200.0, 350.0)]);
            let after = tops(&engine);
            assert_eq!(after.len(), 2);
            assert!((after[0] - before[0]).abs() < 0.5, "above stays: {after:?}");
            // (The test's last step is the pen lifting, which doesn't move.)
            let moved = after[1] - before[1];
            assert!((90.0..=100.5).contains(&moved), "below moves: {after:?}");
            drop(engine);

            toolbar.extras.set_active_name(Some("laser"));
            let mut engine = canvas.engine_mut();
            draw_stroke(&mut engine, &[(100.0, 600.0), (300.0, 650.0)]);
            assert_eq!(
                tops(&engine).len(),
                2,
                "the laser draws nothing into the note"
            );
        });
    }

    /// Vesper starts the way you left it: remembered choices are shown and
    /// applied without saving anything, and a change is stored right away.
    #[test]
    fn choices_are_restored_and_remembered() {
        gtk4::test_synced(|| {
            crate::fonts::register(&crate::data_dir().join("fonts"));
            let saves = Rc::new(Cell::new(0));
            let red = color_to_hex(rgb(PEN_COLORS[2]));
            let stored: BTreeMap<String, String> = [
                ("tool", "highlighter"),
                ("pen.color", red.as_str()),
                ("pen.width", "4"),
                ("pen.style", "pencil"),
                ("pen.pressure", "off"),
                ("pen.smoothing", "exact"),
                ("pen.grain", "12"),
                ("highlighter.color", "#336699ff"),
                ("eraser.style", "split"),
                ("shapes.shape", "ellipse"),
                ("shapes.fill", "true"),
                ("text.font", "Noto Serif"),
                ("text.size", "20"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
            let s = saves.clone();
            let choices = Choices::new(stored, move |_| s.set(s.get() + 1));
            let canvas = InkCanvas::new();
            let toolbar = build(&Target::new(canvas.engine_config()), &choices);
            toolbar.show_on(&canvas);
            assert_eq!(saves.get(), 0, "starting up must not change choices");
            assert_eq!(toolbar.tools.active_name().as_deref(), Some("highlighter"));

            {
                let config = canvas.engine_config();
                let config = config.read();
                let pens = &config.pens_config;
                let brush = &pens.brush_config;
                assert!(matches!(brush.style, BrushStyle::Marker));
                assert_eq!(brush.solid_options.stroke_color, Some(rgb(PEN_COLORS[2])));
                assert_eq!(brush.textured_options.stroke_width, 4.0);
                assert_eq!(brush.textured_options.density, 12.0);
                assert!(matches!(
                    brush.textured_options.pressure_curve,
                    PressureCurve::Const
                ));
                assert!(matches!(brush.builder_type, PenPathBuilderType::Simple));
                let marker = brush.marker_options.stroke_color.unwrap();
                assert!(same_color(marker, Color::new(0.2, 0.4, 0.6, 1.0)));
                assert!(matches!(
                    pens.eraser_config.style,
                    EraserStyle::SplitCollidingStrokes
                ));
                assert!(matches!(
                    pens.shaper_config.builder_type,
                    ShapeBuilderType::Ellipse
                ));
                assert!(pens.shaper_config.smooth_options.fill_color.is_some());
                assert_eq!(pens.typewriter_config.text_style.font_family, "Noto Serif");
                assert_eq!(pens.typewriter_config.text_style.font_size, 20.0);
            }

            // Choosing the pen uses the remembered pencil, and is remembered.
            toolbar.tools.set_active_name(Some(Tool::Pen.id()));
            assert!(matches!(
                canvas.engine_config().read().pens_config.brush_config.style,
                BrushStyle::Textured
            ));
            assert_eq!(choices.get("tool").as_deref(), Some("pen"));
            assert_eq!(saves.get(), 1);
        });
    }
}
