//! The tool bar: choose Pen / Highlighter / Eraser / Select / Shapes / Text,
//! and set the options of the chosen tool (like OneNote's "Draw" ribbon).
//!
//! All settings are written into the engine's shared config
//! (`canvas.engine_config()`), which the engine reads every time a stroke starts.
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
use vesper_engine::pens::PenStyle;
use vesper_engine::pens::pensconfig::brushconfig::BrushStyle;
use vesper_engine::pens::pensconfig::eraserconfig::EraserStyle;
use vesper_engine::pens::pensconfig::selectorconfig::SelectorStyle;
use vesper_engine::pens::pensconfig::shaperconfig::ShaperStyle;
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
}

impl Tool {
    pub const ALL: [Tool; 6] = [
        Tool::Pen,
        Tool::Highlighter,
        Tool::Eraser,
        Tool::Select,
        Tool::Shapes,
        Tool::Text,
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
const PEN_WIDTHS: [f64; 4] = [1.0, 2.0, 4.0, 8.0];
const HIGHLIGHTER_WIDTHS: [f64; 4] = [8.0, 14.0, 22.0, 32.0];
const ERASER_WIDTHS: [f64; 4] = [6.0, 12.0, 24.0, 48.0];
/// Text size of new text boxes (px at 100 % zoom; 16 is like 12 pt).
const TEXT_SIZE: f64 = 16.0;
/// How pen pressure changes the width: (id, label, engine curve).
static PRESSURE_CURVES: [(&str, &str, PressureCurve); 6] = [
    ("normal", "Normal", PressureCurve::Linear),
    ("light", "Light touch", PressureCurve::Sqrt),
    ("lighter", "Very light touch", PressureCurve::Cbrt),
    ("firm", "Firm", PressureCurve::Pow2),
    ("firmer", "Very firm", PressureCurve::Pow3),
    ("off", "Off: always the same width", PressureCurve::Const),
];
/// How pen lines are smoothed: (id, label, engine path builder).
static SMOOTHING: [(&str, &str, PenPathBuilderType); 3] = [
    (
        "steady",
        "Steady (best for most)",
        PenPathBuilderType::Modeled,
    ),
    ("smooth", "Smooth curves", PenPathBuilderType::Curved),
    (
        "exact",
        "None: exactly as drawn",
        PenPathBuilderType::Simple,
    ),
];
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
}

pub fn build(canvas: &InkCanvas, choices: &Choices) -> Toolbar {
    // Per-tool settings, shown next to the tool buttons.
    let options = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .hhomogeneous(false)
        .build();
    options.add_named(&brush_options(canvas, choices, false), Some(Tool::Pen.id()));
    options.add_named(
        &brush_options(canvas, choices, true),
        Some(Tool::Highlighter.id()),
    );
    options.add_named(&eraser_options(canvas, choices), Some(Tool::Eraser.id()));
    options.add_named(&select_options(canvas, choices), Some(Tool::Select.id()));
    options.add_named(&shape_options(canvas, choices), Some(Tool::Shapes.id()));
    options.add_named(&text_options(canvas, choices), Some(Tool::Text.id()));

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
            #[weak]
            canvas,
            #[weak]
            options,
            move |id| {
                if let Some(tool) = Tool::from_id(id) {
                    options.set_visible_child_name(tool.id());
                    set_tool(&canvas, tool, &pen_choices);
                }
            }
        ),
    );
    tools.add_css_class("round");

    // Importing or pasting selects the new content and switches the engine
    // to its selector. Show that in the tool bar too.
    canvas.connect_ui_update(glib::clone!(
        #[weak]
        tools,
        move |canvas, flags| {
            if !flags.refresh_ui {
                return;
            }
            let selecting = matches!(
                canvas.engine_ref().current_pen_style_w_override(),
                PenStyle::Selector
            );
            if selecting && tools.active_name().as_deref() != Some(Tool::Select.id()) {
                tools.set_active_name(Some(Tool::Select.id()));
            }
        }
    ));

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

    Toolbar { widget: bar, tools }
}

/// Switch the engine to `tool`.
fn set_tool(canvas: &InkCanvas, tool: Tool, choices: &Choices) {
    let pen_style = match tool {
        Tool::Pen | Tool::Highlighter => {
            // Pen and highlighter are the same engine "brush" with a
            // different style; the brush reads the style at every stroke.
            let style = if tool == Tool::Highlighter {
                BrushStyle::Marker
            } else {
                pen_type(choices.get("pen.style").as_deref())
            };
            canvas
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
    };
    let flags = canvas.engine_mut().change_pen_style(pen_style);
    canvas.handle_widget_flags(flags);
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
fn change_brush(canvas: &InkCanvas, highlighter: bool, color: Option<Color>, width: Option<f64>) {
    let config = canvas.engine_config();
    let mut config = config.write();
    let brush = &mut config.pens_config.brush_config;
    if highlighter {
        if let Some(color) = color {
            brush.marker_options.stroke_color = Some(color);
        }
        if let Some(width) = width {
            brush.marker_options.stroke_width = width;
        }
    } else {
        if let Some(color) = color {
            brush.solid_options.stroke_color = Some(color);
            brush.textured_options.stroke_color = Some(color);
        }
        if let Some(width) = width {
            brush.solid_options.stroke_width = width;
            brush.textured_options.stroke_width = width;
        }
    }
}

/// Colors + custom color + widths for the pen or the highlighter, and the
/// pen's settings button.
fn brush_options(canvas: &InkCanvas, choices: &Choices, highlighter: bool) -> gtk4::Box {
    let (colors, widths, name): (&[_], &[_], _) = if highlighter {
        (&HIGHLIGHTER_COLORS, &HIGHLIGHTER_WIDTHS, "highlighter")
    } else {
        (&PEN_COLORS, &PEN_WIDTHS, "pen")
    };

    let row = options_row();
    row.append(&color_palette(
        colors,
        Some((choices, &format!("{name}.color"))),
        glib::clone!(
            #[weak]
            canvas,
            move |color| change_brush(&canvas, highlighter, Some(color), None)
        ),
    ));
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    row.append(&width_presets(
        widths,
        Some((choices, &format!("{name}.width"))),
        glib::clone!(
            #[weak]
            canvas,
            move |width| change_brush(&canvas, highlighter, None, Some(width))
        ),
    ));
    if highlighter {
        row.append(&hint(
            "Snaps to PDF text · hold Alt to draw freely, Shift for a straight line",
        ));
    } else {
        row.append(&pen_settings(canvas, choices));
        row.append(&hint("Hold Shift for a straight line"));
    }
    row
}

/// The pen's settings button: pen type, pressure, smoothing, pencil grain.
fn pen_settings(canvas: &InkCanvas, choices: &Choices) -> gtk4::MenuButton {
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
        #[weak]
        canvas,
        move |grain: &gtk4::SpinButton| {
            canvas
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
            #[weak]
            canvas,
            #[weak]
            grain,
            #[weak]
            grain_label,
            move |id| {
                grain.set_visible(id == "pencil");
                grain_label.set_visible(id == "pencil");
                let config = canvas.engine_config();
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

    let pressure = remembered_dropdown(
        &PRESSURE_CURVES,
        (choices, "pen.pressure"),
        glib::clone!(
            #[weak]
            canvas,
            move |curve| {
                let config = canvas.engine_config();
                let mut config = config.write();
                let brush = &mut config.pens_config.brush_config;
                brush.solid_options.pressure_curve = curve;
                brush.textured_options.pressure_curve = curve;
            }
        ),
    );
    pressure.set_tooltip_text(Some(
        "How pen pressure changes the line width. Light touch: lines get \
         thick with little pressure.",
    ));

    let smoothing = remembered_dropdown(
        &SMOOTHING,
        (choices, "pen.smoothing"),
        glib::clone!(
            #[weak]
            canvas,
            move |builder| {
                canvas
                    .engine_config()
                    .write()
                    .pens_config
                    .brush_config
                    .builder_type = builder;
            }
        ),
    );
    smoothing.set_tooltip_text(Some(
        "How lines are smoothed while you write (also for the highlighter)",
    ));

    let grid = gtk4::Grid::builder()
        .row_spacing(10)
        .column_spacing(12)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let rows: [(gtk4::Label, gtk4::Widget); 4] = [
        (settings_label("Pen type"), kind.upcast()),
        (settings_label("Pressure"), pressure.upcast()),
        (settings_label("Smoothing"), smoothing.upcast()),
        (grain_label, grain.upcast()),
    ];
    for (i, (label, widget)) in rows.into_iter().enumerate() {
        widget.set_halign(gtk4::Align::Start);
        grid.attach(&label, 0, i as i32, 1, 1);
        grid.attach(&widget, 1, i as i32, 1, 1);
    }
    gtk4::MenuButton::builder()
        .icon_name("settings-symbolic")
        .tooltip_text("Pen settings: type, pressure, smoothing")
        .popover(&gtk4::Popover::builder().child(&grid).build())
        .build()
}

fn eraser_options(canvas: &InkCanvas, choices: &Choices) -> gtk4::Box {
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
            #[weak]
            canvas,
            move |id| {
                canvas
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
    row.append(&width_presets(
        &ERASER_WIDTHS,
        Some((choices, "eraser.width")),
        glib::clone!(
            #[weak]
            canvas,
            move |width| canvas
                .engine_config()
                .write()
                .pens_config
                .eraser_config
                .width = width
        ),
    ));
    row
}

fn select_options(canvas: &InkCanvas, choices: &Choices) -> gtk4::Box {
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
            #[weak]
            canvas,
            move |id| {
                canvas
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

    // Recolor the selected strokes (plain buttons: each click applies a color).
    let recolor = gtk4::Label::new(Some("Recolor:"));
    recolor.add_css_class("dim-label");
    row.append(&recolor);
    row.append(&color_palette(
        &PEN_COLORS,
        None,
        glib::clone!(
            #[weak]
            canvas,
            move |color| {
                let flags = canvas.engine_mut().change_selection_stroke_colors(color);
                canvas.handle_widget_flags(flags);
            }
        ),
    ));

    row.append(&hint("Delete removes · Ctrl+C copies · Ctrl+V pastes"));
    row
}

fn shape_options(canvas: &InkCanvas, choices: &Choices) -> gtk4::Box {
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
            #[weak]
            canvas,
            #[weak]
            picker,
            move |id| {
                if let Some(&(_, icon, tooltip, shape)) = SHAPES.iter().find(|s| s.0 == id) {
                    canvas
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
            #[weak]
            canvas,
            move |id| {
                canvas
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
        #[weak]
        canvas,
        #[weak]
        fill,
        #[strong]
        color,
        move || {
            let outline = color.get();
            let filling = fill.is_active().then_some(Color { a: 0.25, ..outline });
            let config = canvas.engine_config();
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
    row.append(&width_presets(
        &PEN_WIDTHS,
        Some((choices, "shapes.width")),
        glib::clone!(
            #[weak]
            canvas,
            move |width| {
                let config = canvas.engine_config();
                let mut config = config.write();
                let shaper = &mut config.pens_config.shaper_config;
                shaper.smooth_options.stroke_width = width;
                shaper.rough_options.stroke_width = width;
            }
        ),
    ));
    row.append(&hint("Hold Ctrl for straight lines, squares and circles"));
    row
}

/// Change the style of new text boxes, and of the text box being edited.
fn change_text_style(canvas: &InkCanvas, f: impl Fn(&mut TextStyle)) {
    f(&mut canvas
        .engine_config()
        .write()
        .pens_config
        .typewriter_config
        .text_style);
    let flags = canvas.engine_mut().text_selection_change_style(f);
    canvas.handle_widget_flags(flags);
}

/// Bold, for `toggle_text_attribute`.
pub const BOLD: TextAttribute = TextAttribute::FontWeight(700);
/// Italic, for `toggle_text_attribute`.
pub const ITALIC: TextAttribute = TextAttribute::Style(FontStyle::Italic);

/// Bold or italic on/off for the selected text (or what's typed next).
pub fn toggle_text_attribute(canvas: &InkCanvas, attribute: TextAttribute) {
    let flags = canvas
        .engine_mut()
        .text_selection_toggle_attribute(attribute);
    canvas.handle_widget_flags(flags);
    canvas.grab_focus(); // keep typing
}

fn text_options(canvas: &InkCanvas, choices: &Choices) -> gtk4::Box {
    let row = options_row();

    // Our own fonts first (they look the same on every computer), then the
    // fonts installed here.
    let mut families: Vec<String> = crate::fonts::BUNDLED_FONTS.map(String::from).to_vec();
    let mut installed: Vec<String> = canvas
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
        #[weak]
        canvas,
        #[upgrade_or_default]
        move |font: &gtk4::DropDown| {
            let name = font
                .selected_item()
                .and_downcast::<gtk4::StringObject>()
                .map(|s| s.string().to_string());
            if let Some(name) = &name {
                change_text_style(&canvas, |style| style.font_family = name.clone());
            }
            name
        }
    );
    pick_font(&font);
    let memory = choices.clone();
    font.connect_selected_notify(glib::clone!(
        #[weak]
        canvas,
        move |font| {
            if let Some(name) = pick_font(font) {
                memory.set("text.font", &name);
            }
            canvas.grab_focus(); // keep typing in the text box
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
        #[weak]
        canvas,
        move |size: &gtk4::SpinButton| {
            let value = size.value();
            change_text_style(&canvas, |style| style.font_size = value);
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
            #[weak]
            canvas,
            move |_| toggle_text_attribute(&canvas, attribute.clone())
        ));
        row.append(&button);
    }
    row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
    row.append(&color_palette(
        &PEN_COLORS,
        Some((choices, "text.color")),
        glib::clone!(
            #[weak]
            canvas,
            move |color| {
                canvas
                    .engine_config()
                    .write()
                    .pens_config
                    .typewriter_config
                    .text_style
                    .color = color;
                let flags = canvas.engine_mut().text_change_color(color);
                canvas.handle_widget_flags(flags);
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

/// A drop-down list: `items` are (id, label, value). Starts with the
/// remembered item (or the first) and calls `on_change` for it right away.
fn remembered_dropdown<T: Copy + 'static>(
    items: &'static [(&'static str, &'static str, T)],
    (choices, key): (&Choices, &str),
    on_change: impl Fn(T) + 'static,
) -> gtk4::DropDown {
    let labels: Vec<&str> = items.iter().map(|item| item.1).collect();
    let dropdown = gtk4::DropDown::from_strings(&labels);
    let start = choices
        .get(key)
        .and_then(|id| items.iter().position(|item| item.0 == id))
        .unwrap_or(0);
    dropdown.set_selected(start as u32);
    on_change(items[start].2);
    let (choices, key) = (choices.clone(), key.to_string());
    dropdown.connect_selected_notify(move |dropdown| {
        if let Some(&(id, _, value)) = items.get(dropdown.selected() as usize) {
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
            let remember = remember.clone();
            swatch.connect_toggled(move |b| {
                if b.is_active() {
                    on_pick(rgb(c));
                    remember(rgb(c));
                }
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

/// Buttons for preset widths, drawn as dots of growing size. The remembered
/// width (or the second) starts selected and is applied right away.
fn width_presets(
    widths: &[f64],
    memory: Memory,
    on_pick: impl Fn(f64) + Clone + 'static,
) -> gtk4::Box {
    let start = memory
        .and_then(|(choices, key)| choices.get(key))
        .and_then(|w| w.parse::<f64>().ok())
        .and_then(|stored| widths.iter().position(|&w| (w - stored).abs() < 1e-6))
        .unwrap_or(1);
    let memory = own(memory);
    let ready = Rc::new(Cell::new(false));

    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    let mut buttons: Vec<gtk4::ToggleButton> = Vec::new();
    let max = widths.iter().copied().fold(0.0, f64::max);
    for &w in widths {
        // Dot size between 4 and 18 px, relative to the largest width.
        let size = 4.0 + 14.0 * (w / max).sqrt();
        let button = gtk4::ToggleButton::builder()
            .child(&dot(Color::new(0.25, 0.25, 0.25, 1.0), size))
            .css_classes(["flat"])
            .tooltip_text(format!("Width {w}"))
            .build();
        button.set_group(buttons.first());
        let (on_pick, memory, ready) = (on_pick.clone(), memory.clone(), ready.clone());
        button.connect_toggled(move |b| {
            if b.is_active() {
                on_pick(w);
                if let (true, Some((choices, key))) = (ready.get(), &memory) {
                    choices.set(key, &w.to_string());
                }
            }
        });
        row.append(&button);
        buttons.push(button);
    }
    buttons[start].set_active(true); // calls on_pick
    ready.set(true);
    row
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
            width_presets(&PEN_WIDTHS, None, move |x| *w.borrow_mut() = x);
            assert_eq!(*width.borrow(), PEN_WIDTHS[1]);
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
            let _toolbar = build(&canvas, &Choices::default());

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
            assert_eq!(shaper.smooth_options.stroke_width, PEN_WIDTHS[1]);
            let brush = &config.pens_config.brush_config;
            assert!(matches!(brush.style, BrushStyle::Solid));
            assert!(matches!(brush.builder_type, PenPathBuilderType::Modeled));
            assert!(matches!(
                brush.solid_options.pressure_curve,
                PressureCurve::Linear
            ));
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
            let toolbar = build(&canvas, &choices);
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
