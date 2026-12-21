//! Choosing which pages of a PDF to import: the dialog that asks for a
//! page range (and, for "Import PDF", whether the note gets pages or is an
//! infinite canvas), and the import settings for PDF pages that go into a
//! note that already has pages.

use crate::canvas::InkCanvas;
use crate::window::State;
use adw::prelude::*;
use gtk4::glib;
use std::ops::Range;
use vesper_engine::engine::import::{PdfImportPageSpacing, PdfImportPagesType};
use vesper_engine::engine::pages::PdfInfo;

/// What you chose in [ask].
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The PDF pages to import, counted from 0.
    pub pages: Range<usize>,
    /// Make the note an infinite canvas (else: pages).
    pub infinite: bool,
}

const LAYOUTS: [&str; 2] = ["Pages", "Infinite canvas"];

/// Ask which of the `count` pages of the PDF `name` to import. With
/// `layout`, also ask "Pages" or "Infinite canvas", starting at
/// `Some(infinite)`. `None` if you cancel.
pub async fn ask(state: &State, name: &str, count: usize, layout: Option<bool>) -> Option<Choice> {
    if count <= 1 && layout.is_none() {
        return Some(Choice {
            pages: 0..count,
            infinite: false,
        });
    }
    let group = adw::PreferencesGroup::new();
    let from = page_row("From page", count, 1);
    let to = page_row("To page", count, count);
    // Keep "from" at or before "to".
    from.connect_value_notify(glib::clone!(
        #[weak]
        to,
        move |from| {
            if to.value() < from.value() {
                to.set_value(from.value());
            }
        }
    ));
    to.connect_value_notify(glib::clone!(
        #[weak]
        from,
        move |to| {
            if from.value() > to.value() {
                from.set_value(to.value());
            }
        }
    ));
    if count > 1 {
        group.add(&from);
        group.add(&to);
    }
    let layout_row = adw::ComboRow::builder()
        .title("Layout")
        .model(&gtk4::StringList::new(&LAYOUTS))
        .build();
    if let Some(infinite) = layout {
        layout_row.set_selected(infinite as u32);
        group.add(&layout_row);
    }

    let pages = if count == 1 {
        "1 page".to_string()
    } else {
        format!("{count} pages")
    };
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Import “{name}”"))
        .body(pages)
        .extra_child(&group)
        .build();
    dialog.add_responses(&[("cancel", "Cancel"), ("import", "Import")]);
    dialog.set_response_appearance("import", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("import"));
    dialog.set_close_response("cancel");
    if dialog.choose_future(Some(&state.window)).await != "import" {
        return None;
    }
    Some(choice(
        from.value(),
        to.value(),
        layout.is_some() && layout_row.selected() == 1,
    ))
}

fn page_row(title: &str, count: usize, value: usize) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(1.0, count.max(1) as f64, 1.0);
    row.set_title(title);
    row.set_value(value as f64);
    row
}

/// The pages from `from` to `to` (as shown, counted from 1).
fn choice(from: f64, to: f64, infinite: bool) -> Choice {
    let from = from.round().max(1.0) as usize;
    let to = (to.round() as usize).max(from);
    Choice {
        pages: from - 1..to,
        infinite,
    }
}

/// Set up `canvas`'s PDF import for pages that go onto the note's own
/// pages, starting at the page whose top-left corner is `top`: one PDF
/// page per note page, as large as fits, in the middle. Returns where the
/// first PDF page goes.
pub fn fit_to_pages(canvas: &InkCanvas, info: &PdfInfo, top: na::Vector2<f64>) -> na::Vector2<f64> {
    let format = canvas.engine_ref().document.config.format;
    let width_perc = width_percent(
        na::vector![format.width(), format.height()],
        info.first_page_size,
    );
    let config = canvas.engine_config();
    let mut config = config.write();
    let prefs = &mut config.import_prefs.pdf_import_prefs;
    prefs.pages_type = PdfImportPagesType::Vector; // sharp at every zoom
    prefs.page_width_perc = width_perc;
    prefs.page_spacing = PdfImportPageSpacing::OnePerDocumentPage;
    prefs.adjust_document = false;
    let width = format.width() * width_perc / 100.0;
    na::vector![top.x + (format.width() - width) * 0.5, top.y]
}

/// How wide (in % of the note's page) a PDF page can be so that all of it
/// fits on the note's page.
fn width_percent(note_page: na::Vector2<f64>, pdf_page: Option<na::Vector2<f64>>) -> f64 {
    let Some(pdf_page) = pdf_page.filter(|p| p.x > 0.0 && p.y > 0.0) else {
        return 100.0;
    };
    let height_at_full_width = note_page.x * pdf_page.y / pdf_page.x;
    (100.0 * note_page.y / height_at_full_width).min(100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_range_from_the_dialog() {
        assert_eq!(choice(1.0, 3.0, false).pages, 0..3);
        assert_eq!(
            choice(4.0, 4.0, true),
            Choice {
                pages: 3..4,
                infinite: true
            }
        );
        // "to" before "from" never happens, but would import one page
        assert_eq!(choice(5.0, 2.0, false).pages, 4..5);
    }

    #[test]
    fn pdf_pages_fit_on_the_note_pages() {
        let a4 = na::vector![794.0, 1123.0];
        // same shape: full width
        assert!((width_percent(a4, Some(a4 * 0.75)) - 100.0).abs() < 0.1);
        // a wide page fits by width
        assert_eq!(width_percent(a4, Some(na::vector![842.0, 595.0])), 100.0);
        // a tall page (e.g. a receipt) is made narrower to fit its height
        let p = width_percent(a4, Some(na::vector![200.0, 600.0]));
        assert!((p - 100.0 * 1123.0 / (794.0 * 3.0)).abs() < 0.1, "{p}");
        // unknown size: full width
        assert_eq!(width_percent(a4, None), 100.0);
    }
}
