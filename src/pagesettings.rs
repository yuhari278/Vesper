//! The "Page" popover: layout (infinite / pages), page size, orientation,
//! background pattern and paper color of the current note.
//!
//! Changes go through `on_change`, which edits the engine's `DocumentConfig`
//! (see `window::apply_page_settings`). When a note is opened, `refresh`
//! updates the controls to match it.

use adw::prelude::*;
use gtk4::glib;
use std::cell::Cell;
use std::rc::Rc;
use vesper_compose::Color;
use vesper_engine::document::background::PatternStyle;
use vesper_engine::document::format::{MeasureUnit, Orientation, PredefinedFormat};
use vesper_engine::document::{DocumentConfig, Layout};

const LAYOUTS: [(Layout, &str); 3] = [
    (Layout::ContinuousVertical, "Pages, added as you write"),
    (Layout::FixedSize, "Fixed number of pages"),
    (Layout::Infinite, "Infinite canvas"),
];
const SIZES: [(PredefinedFormat, &str); 5] = [
    (PredefinedFormat::A4, "A4"),
    (PredefinedFormat::A5, "A5"),
    (PredefinedFormat::A3, "A3"),
    (PredefinedFormat::UsLetter, "US Letter"),
    (PredefinedFormat::UsLegal, "US Legal"),
];
/// Shown when the note's page size is none of the above.
const CUSTOM_SIZE: &str = "Custom";
const PATTERNS: [(PatternStyle, &str); 4] = [
    (PatternStyle::None, "Plain"),
    (PatternStyle::Lines, "Lines"),
    (PatternStyle::Grid, "Grid"),
    (PatternStyle::Dots, "Dots"),
];
/// Paper colors: white, cream, light gray.
const PAPER_COLORS: [(f64, f64, f64); 3] =
    [(1.0, 1.0, 1.0), (0.99, 0.97, 0.90), (0.94, 0.94, 0.94)];

/// A change to the page settings, applied by the window.
pub type ChangeFn = Rc<dyn Fn(&dyn Fn(&mut DocumentConfig))>;

pub struct PageSettings {
    pub button: gtk4::MenuButton,
    layout: gtk4::DropDown,
    size: gtk4::DropDown,
    landscape: gtk4::Switch,
    pattern: gtk4::DropDown,
    /// "Add Page After This One" and "Edit Pages…": only for notes with pages.
    pages_row: gtk4::Box,
    /// True while `refresh` sets the controls, so they don't apply changes back.
    updating: Rc<Cell<bool>>,
}

impl PageSettings {
    pub fn new(on_change: ChangeFn) -> Self {
        let updating = Rc::new(Cell::new(false));

        let layout = dropdown(LAYOUTS.iter().map(|(_, n)| *n));
        let size = dropdown(SIZES.iter().map(|(_, n)| *n).chain([CUSTOM_SIZE]));
        let landscape = gtk4::Switch::builder().valign(gtk4::Align::Center).build();
        let pattern = dropdown(PATTERNS.iter().map(|(_, n)| *n));

        // Apply a change unless `refresh` is the one changing the controls.
        let apply = {
            let updating = updating.clone();
            move |f: &dyn Fn(&mut DocumentConfig)| {
                if !updating.get() {
                    on_change(f);
                }
            }
        };

        layout.connect_selected_notify(glib::clone!(
            #[strong]
            apply,
            move |dd| {
                let layout = LAYOUTS[dd.selected() as usize].0;
                apply(&|c| c.layout = layout);
            }
        ));
        size.connect_selected_notify(glib::clone!(
            #[strong]
            apply,
            #[weak]
            landscape,
            move |dd| {
                if let Some(&(format, _)) = SIZES.get(dd.selected() as usize) {
                    let wide = landscape.is_active();
                    apply(&|c| set_page_size(c, format, wide));
                }
            }
        ));
        landscape.connect_active_notify(glib::clone!(
            #[strong]
            apply,
            #[weak]
            size,
            move |switch| {
                let wide = switch.is_active();
                match SIZES.get(size.selected() as usize) {
                    Some(&(format, _)) => apply(&|c| set_page_size(c, format, wide)),
                    // Custom size: just swap width and height if needed.
                    None => apply(&|c| {
                        let (w, h) = (c.format.width(), c.format.height());
                        if (w > h) != wide {
                            c.format.set_width(h);
                            c.format.set_height(w);
                        }
                    }),
                }
            }
        ));
        pattern.connect_selected_notify(glib::clone!(
            #[strong]
            apply,
            move |dd| {
                let pattern = PATTERNS[dd.selected() as usize].0;
                apply(&|c| c.background.pattern = pattern);
            }
        ));

        let paper = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
        for (r, g, b) in PAPER_COLORS {
            let button = gtk4::Button::builder()
                .child(&crate::tools::dot(Color::new(r, g, b, 1.0), 18.0))
                .css_classes(["flat", "circular"])
                .build();
            let apply = apply.clone();
            button.connect_clicked(move |_| {
                apply(&|c| c.background.color = Color::new(r, g, b, 1.0))
            });
            paper.append(&button);
        }

        // Only for notes with pages (see `refresh`).
        let pages_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let popover = gtk4::Popover::new();
        for (label, action, tip) in [
            (
                "Add Page After This One",
                "win.add-page",
                "A blank page after the page in the middle of the view",
            ),
            (
                "Edit Pages…",
                "win.edit-pages",
                "Move, copy, delete and insert pages",
            ),
        ] {
            let button = gtk4::Button::builder()
                .label(label)
                .action_name(action)
                .tooltip_text(tip)
                .build();
            let popover = popover.clone();
            button.connect_clicked(move |_| popover.popdown());
            pages_row.append(&button);
        }

        let grid = gtk4::Grid::builder()
            .row_spacing(8)
            .column_spacing(12)
            .margin_start(6)
            .margin_end(6)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        for (row, (label, widget)) in [
            ("Layout", layout.upcast_ref::<gtk4::Widget>()),
            ("Page size", size.upcast_ref()),
            ("Landscape", landscape.upcast_ref()),
            ("Background", pattern.upcast_ref()),
            ("Paper color", paper.upcast_ref()),
        ]
        .into_iter()
        .enumerate()
        {
            let label = gtk4::Label::builder().label(label).xalign(0.0).build();
            grid.attach(&label, 0, row as i32, 1, 1);
            widget.set_halign(gtk4::Align::Start);
            grid.attach(widget, 1, row as i32, 1, 1);
        }
        grid.attach(&pages_row, 0, 5, 2, 1);
        let hint = gtk4::Label::builder()
            .label("New notes use these settings too.")
            .css_classes(["dim-label", "caption"])
            .xalign(0.0)
            .build();
        grid.attach(&hint, 0, 6, 2, 1);

        popover.set_child(Some(&grid));
        let button = gtk4::MenuButton::builder()
            .icon_name("document-page-setup-symbolic")
            .tooltip_text("Page settings")
            .popover(&popover)
            .build();

        Self {
            button,
            layout,
            size,
            landscape,
            pattern,
            pages_row,
            updating,
        }
    }

    /// Make the controls show `config` (e.g. after opening a note).
    pub fn refresh(&self, config: &DocumentConfig) {
        self.updating.set(true);
        if let Some(i) = LAYOUTS.iter().position(|(l, _)| *l == config.layout) {
            self.layout.set_selected(i as u32);
        }
        let wide = config.format.width() > config.format.height();
        self.landscape.set_active(wide);
        let size_index = SIZES
            .iter()
            .position(|&(format, _)| {
                page_size_px(config, format, wide).is_some_and(|s| {
                    (s.x - config.format.width()).abs() < 2.0
                        && (s.y - config.format.height()).abs() < 2.0
                })
            })
            .unwrap_or(SIZES.len()); // "Custom"
        self.size.set_selected(size_index as u32);
        if let Some(i) = PATTERNS
            .iter()
            .position(|(p, _)| *p == config.background.pattern)
        {
            self.pattern.set_selected(i as u32);
        }
        self.pages_row.set_visible(config.layout.is_fixed_width());
        self.updating.set(false);
    }
}

fn dropdown<'a>(items: impl Iterator<Item = &'a str>) -> gtk4::DropDown {
    let items: Vec<&str> = items.collect();
    gtk4::DropDown::from_strings(&items)
}

/// Page size of `format` in pixels at the note's resolution (DPI).
fn page_size_px(
    config: &DocumentConfig,
    format: PredefinedFormat,
    landscape: bool,
) -> Option<na::Vector2<f64>> {
    let orientation = if landscape {
        Orientation::Landscape
    } else {
        Orientation::Portrait
    };
    let dpi = config.format.dpi();
    format.size_mm(orientation).map(|mm| {
        mm.map(|v| MeasureUnit::convert_measurement(v, MeasureUnit::Mm, dpi, MeasureUnit::Px, dpi))
    })
}

fn set_page_size(config: &mut DocumentConfig, format: PredefinedFormat, landscape: bool) {
    if let Some(size) = page_size_px(config, format, landscape) {
        config.format.set_width(size.x);
        config.format.set_height(size.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_portrait_and_landscape() {
        let mut config = DocumentConfig::default();
        set_page_size(&mut config, PredefinedFormat::A4, false);
        // A4 = 210 x 297 mm; at 96 DPI that is about 794 x 1123 px.
        assert!((config.format.width() - 793.7).abs() < 1.0);
        assert!((config.format.height() - 1122.5).abs() < 1.0);
        set_page_size(&mut config, PredefinedFormat::A4, true);
        assert!(config.format.width() > config.format.height());
    }
}
