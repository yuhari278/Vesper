//! Bringing things into a note and getting them out again:
//! - import a PDF (to write on it) or a picture: menu, drag-and-drop, paste
//! - copy / cut / paste (strokes between notes, or pictures from other apps)
//! - export the note as a PDF, its pages as PNG pictures, or the selection
//!
//! The heavy work (reading PDFs, rendering pages) runs on background threads
//! inside the engine. We `await` the result so the window stays responsive.
//!
//! Note on `engine_ref()` / `engine_mut()`: the engine lives in a `RefCell`,
//! so it must never stay borrowed across an `.await` (another callback could
//! then try to borrow it and crash). That's why the engine call that starts
//! background work and the `.await` on its result are separate statements.

use crate::canvas::InkCanvas;
use crate::document::{self, default_folder, toast, write_file};
use crate::pdfpages;
use crate::window::State;
use adw::prelude::*;
use anyhow::Context;
use gtk4::{gdk, gio, glib};
use std::path::{Path, PathBuf};
use vesper_compose::ext::Vector2Ext;
use vesper_engine::document::Layout;
use vesper_engine::engine::StrokeContent;
use vesper_engine::engine::export::{
    DocExportFormat, DocExportPrefs, DocPagesExportFormat, DocPagesExportPrefs,
    SelectionExportFormat, SelectionExportPrefs,
};
use vesper_engine::engine::import::{PdfImportPageSpacing, PdfImportPagesType};
use vesper_engine::engine::pages as pdf_pages;
use vesper_engine::strokes::resize::ImageSizeOption;
use vesper_engine::strokes::{Resize, Stroke};

/// Picture file types that can be inserted (besides SVG).
pub(crate) const PICTURE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];

/// What kind of file something is.
#[derive(Debug, PartialEq)]
enum Kind {
    Note,
    Pdf,
    Svg,
    Picture,
}

fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    match ext.as_str() {
        // Opened (a Vesper note) or imported as a new note (Rnote).
        "vspr" | "rnote" => Some(Kind::Note),
        "pdf" => Some(Kind::Pdf),
        "svg" => Some(Kind::Svg),
        e if PICTURE_EXTENSIONS.contains(&e) => Some(Kind::Picture),
        _ => None,
    }
}

// --- Import -------------------------------------------------------------

/// "Import PDF or Picture…": pick a file, then import it.
pub async fn import_dialog(state: State) {
    // Into the note you're looking at now (even if you switch tabs while
    // the dialog is open).
    let canvas = state.canvas();
    let types = ["pdf", "svg"]
        .into_iter()
        .chain(PICTURE_EXTENSIONS)
        .collect::<Vec<_>>();
    if let Some(path) =
        pick_file(&state, "Import PDF or Picture", "PDFs and pictures", &types).await
    {
        import_file(&state, &canvas, path, None).await;
    }
}

/// Ask for a file of one of the `types` (file name extensions) to read.
pub(crate) async fn pick_file(
    state: &State,
    title: &str,
    filter_name: &str,
    types: &[&str],
) -> Option<PathBuf> {
    let filter = gtk4::FileFilter::new();
    filter.set_name(Some(filter_name));
    for ext in types {
        filter.add_suffix(ext);
    }
    let filters = gio::ListStore::new::<gtk4::FileFilter>();
    filters.append(&filter);
    let dialog = gtk4::FileDialog::builder()
        .title(title)
        .filters(&filters)
        .build();
    if let Some(folder) = default_folder(state, &state.note()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let file = dialog.open_future(Some(&state.window)).await.ok()?;
    if file.path().is_none() {
        toast(state, "Can only import files from local folders");
    }
    file.path()
}

/// Import the file at `path` into `canvas`'s note. `at` is a point on the
/// canvas (in screen pixels) for pictures, e.g. where it was dropped. A
/// note is opened in its own tab (a `.vspr`) or imported (an Rnote
/// `.rnote`).
pub async fn import_file(
    state: &State,
    canvas: &InkCanvas,
    path: PathBuf,
    at: Option<na::Vector2<f64>>,
) {
    let result = async {
        let kind = kind_of(&path).context("this kind of file can't be imported")?;
        if kind == Kind::Note {
            document::open(state.clone(), path.clone()).await;
            return Ok(());
        }
        let (bytes, _) = gio::File::for_path(&path).load_contents_future().await?;
        let bytes = bytes.to_vec();
        match kind {
            Kind::Pdf => import_pdf(state, canvas, bytes, &file_name(&path)).await,
            Kind::Svg => import_picture(canvas, bytes, true, at).await,
            Kind::Picture => import_picture(canvas, bytes, false, at).await,
            Kind::Note => unreachable!(),
        }
    }
    .await;
    if let Err(e) = result {
        tracing::warn!("importing {} failed: {e:#}", path.display());
        toast(
            state,
            &format!("Could not import “{}”: {e}", file_name(&path)),
        );
    }
}

/// Import pages of a PDF so you can write on them. A dialog asks which
/// pages, and whether the note has pages or is an infinite canvas.
///
/// - Into an **empty** note: the note's pages take the PDF's page size,
///   one PDF page per note page (like OneNote's "printout").
/// - Into a note **with content**: the PDF pages are added after the last
///   page that has something on it, as large as fits on the note's pages.
async fn import_pdf(
    state: &State,
    canvas: &InkCanvas,
    bytes: Vec<u8>,
    name: &str,
) -> anyhow::Result<()> {
    let info =
        pdf_pages::pdf_info(&bytes, None).context("the PDF is damaged or password-protected")?;
    let (empty, insert_at) = pdf_placement(&canvas.engine_ref());
    let infinite_now = !empty && !canvas.engine_ref().has_pages();
    let Some(choice) = pdfpages::ask(state, name, info.pages, Some(infinite_now)).await else {
        return Ok(());
    };
    let insert_at = if empty {
        let config = canvas.engine_config();
        let mut config = config.write();
        let prefs = &mut config.import_prefs.pdf_import_prefs;
        prefs.pages_type = PdfImportPagesType::Vector; // sharp at every zoom
        prefs.page_width_perc = 100.0;
        prefs.page_spacing = PdfImportPageSpacing::OnePerDocumentPage;
        prefs.adjust_document = true;
        insert_at
    } else {
        pdfpages::fit_to_pages(canvas, &info, insert_at)
    };
    // Shown until the import is done (big PDFs take a few seconds).
    let busy = adw::Toast::builder()
        .title("Importing PDF…")
        .timeout(0)
        .build();
    state.toasts.add_toast(busy.clone());
    let receiver = canvas.engine_ref().generate_pdf_pages_from_bytes(
        bytes,
        insert_at,
        Some(choice.pages),
        None,
    );
    let result = receiver.await;
    busy.dismiss();
    let pages = result?.context("the PDF is damaged or password-protected")?;
    canvas.edit(|engine| {
        let mut flags = engine.import_generated_content(pages, empty);
        if choice.infinite {
            flags |= engine.set_doc_layout(Layout::Infinite);
        } else if !engine.has_pages() {
            flags |= engine.set_doc_layout(Layout::FixedSize);
        }
        flags.refresh_ui = true;
        flags
    });
    Ok(())
}

/// Where PDF pages go: `(true, top-left)` for an empty note, otherwise
/// `(false, start of the first page after the last page with content)`.
fn pdf_placement(engine: &vesper_engine::Engine) -> (bool, na::Vector2<f64>) {
    let content = engine.extract_document_content();
    if content.strokes.is_empty() {
        return (true, na::vector![engine.document.x, engine.document.y]);
    }
    // `bounds` covers whole pages, so its bottom is where the next page starts.
    let bottom = content.bounds.map_or(engine.document.y, |b| b.maxs.y);
    (false, na::vector![engine.document.x, bottom])
}

/// Insert a picture (PNG, JPEG, … or SVG when `svg`). It ends up selected,
/// so it can be moved and resized right away.
async fn import_picture(
    canvas: &InkCanvas,
    bytes: Vec<u8>,
    svg: bool,
    at: Option<na::Vector2<f64>>,
) -> anyhow::Result<()> {
    let pos = doc_position(canvas, at);
    let stroke = if svg {
        let receiver = canvas
            .engine_ref()
            .generate_vectorimage_from_bytes(pos, bytes, false);
        Stroke::VectorImage(receiver.await?.context("the SVG is damaged")?)
    } else {
        let receiver = canvas
            .engine_ref()
            .generate_bitmapimage_from_bytes(pos, bytes, false);
        Stroke::BitmapImage(receiver.await?.context("the picture is damaged")?)
    };
    canvas.edit(|engine| engine.import_generated_content(vec![(stroke, None)], false));
    Ok(())
}

/// Convert a point on the canvas (screen pixels) to a point on the note.
/// Without a point: near the top-left corner of what you're looking at.
fn doc_position(canvas: &InkCanvas, at: Option<na::Vector2<f64>>) -> na::Vector2<f64> {
    let engine = canvas.engine_ref();
    let on_screen = at.unwrap_or(Stroke::IMPORT_OFFSET_DEFAULT);
    engine
        .camera
        .transform()
        .inverse()
        .transform_point(&na::Point2::from(on_screen))
        .coords
        // never left of / above the note
        .maxs(&na::vector![engine.document.x, engine.document.y])
}

/// Let files and pictures be dropped onto `canvas` (a note's tab).
pub fn setup_drop_target(state: &State, canvas: &InkCanvas) {
    let drop = gtk4::DropTarget::new(glib::Type::INVALID, gdk::DragAction::COPY);
    drop.set_types(&[gdk::FileList::static_type(), gdk::Texture::static_type()]);
    let weak = std::rc::Rc::downgrade(state);
    let weak_canvas = canvas.downgrade();
    drop.connect_drop(move |_, value, x, y| {
        let (Some(state), Some(canvas)) = (weak.upgrade(), weak_canvas.upgrade()) else {
            return false;
        };
        let at = Some(na::vector![x, y]);
        if let Ok(files) = value.get::<gdk::FileList>() {
            let paths: Vec<PathBuf> = files.files().iter().filter_map(|f| f.path()).collect();
            document::spawn(&state, async move |s| {
                for path in paths {
                    import_file(&s, &canvas, path, at).await;
                }
            });
            true
        } else if let Ok(texture) = value.get::<gdk::Texture>() {
            let png = texture.save_to_png_bytes().to_vec();
            document::spawn(&state, async move |s| {
                if let Err(e) = import_picture(&canvas, png, false, at).await {
                    toast(&s, &format!("Could not insert the picture: {e}"));
                }
            });
            true
        } else {
            false
        }
    });
    canvas.add_controller(drop);
}

// --- Copy, cut, paste ---------------------------------------------------

/// Copy (or cut, when `cut`) the selection to the clipboard. Other Vesper
/// or Rnote windows get the strokes; other apps get a picture.
pub async fn copy(state: State, cut: bool) {
    let canvas = state.canvas();
    let receiver = if cut {
        canvas.engine_mut().cut_clipboard_content()
    } else {
        canvas.engine_ref().fetch_clipboard_content()
    };
    let (content, flags) = match receiver.await {
        Ok(Ok(result)) => result,
        Ok(Err(e)) => {
            tracing::warn!("copying failed: {e:#}");
            return toast(&state, "Copying failed");
        }
        Err(_) => return,
    };
    canvas.handle_widget_flags(flags);
    if content.is_empty() {
        return; // nothing selected
    }
    let providers: Vec<gdk::ContentProvider> = content
        .into_iter()
        .map(|(data, mime)| gdk::ContentProvider::for_bytes(&mime, &glib::Bytes::from_owned(data)))
        .collect();
    let provider = gdk::ContentProvider::new_union(&providers);
    if let Err(e) = state.window.clipboard().set_content(Some(&provider)) {
        tracing::warn!("setting clipboard failed: {e}");
    }
}

/// Paste: strokes copied in Vesper/Rnote, files, a picture, or text.
pub async fn paste(state: State) {
    // Into the note you're looking at when you paste.
    let canvas = state.canvas();
    let clipboard = state.window.clipboard();
    let formats = clipboard.formats();
    let result: anyhow::Result<()> = async {
        if formats.contain_mime_type(StrokeContent::MIME_TYPE) {
            let bytes = read_clipboard(&clipboard, StrokeContent::MIME_TYPE).await?;
            let content: StrokeContent = serde_json::from_slice(&bytes)?;
            let pos = doc_position(&canvas, None);
            let resize = {
                let engine = canvas.engine_ref();
                let config = &engine.document.config;
                ImageSizeOption::ResizeImage(Resize {
                    width: config.format.width(),
                    height: config.format.height(),
                    layout_fixed_width: config.layout.is_fixed_width(),
                    max_viewpoint: None,
                    restrain_to_viewport: false,
                    respect_borders: false,
                })
            };
            canvas.edit(|engine| engine.insert_stroke_content(content, pos, resize));
        } else if formats.contains_type(gdk::FileList::static_type()) {
            let value = clipboard
                .read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT)
                .await?;
            let files = value.get::<gdk::FileList>()?;
            for path in files.files().iter().filter_map(|f| f.path()) {
                import_file(&state, &canvas, path, None).await;
            }
        } else if formats.contain_mime_type("image/svg+xml") {
            let bytes = read_clipboard(&clipboard, "image/svg+xml").await?;
            import_picture(&canvas, bytes, true, None).await?;
        } else if let Some(texture) = clipboard.read_texture_future().await.ok().flatten() {
            let png = texture.save_to_png_bytes().to_vec();
            import_picture(&canvas, png, false, None).await?;
        } else if let Some(text) = clipboard.read_text_future().await.ok().flatten() {
            // Into the text box being edited, or as a new text box.
            let pos = doc_position(&canvas, None);
            canvas.edit(|engine| engine.insert_text(text.into(), Some(pos)));
        } else {
            toast(&state, "Nothing to paste");
        }
        Ok(())
    }
    .await;
    if let Err(e) = result {
        tracing::warn!("pasting failed: {e:#}");
        toast(&state, &format!("Pasting failed: {e}"));
    }
}

/// Read everything the clipboard offers in the format `mime`.
async fn read_clipboard(clipboard: &gdk::Clipboard, mime: &str) -> anyhow::Result<Vec<u8>> {
    let (input, _) = clipboard
        .read_future(&[mime], glib::Priority::DEFAULT)
        .await?;
    let output = gio::MemoryOutputStream::new_resizable();
    output
        .splice_future(
            &input,
            gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET,
            glib::Priority::DEFAULT,
        )
        .await?;
    Ok(output.steal_as_bytes().to_vec())
}

// --- Export -------------------------------------------------------------

/// Export the whole note as one PDF (with your writing on the imported PDF).
pub async fn export_pdf(state: State) {
    let name = note_name(&state);
    let Some(path) = ask_save_path(&state, "Export as PDF", &format!("{name}.pdf"), "pdf").await
    else {
        return;
    };
    let prefs = DocExportPrefs {
        export_format: DocExportFormat::Pdf,
        ..Default::default()
    };
    let receiver = state.canvas().engine_ref().export_doc(name, Some(prefs));
    let result = async { write_file(&path, receiver.await??).await }.await;
    report_export(&state, result, &file_name(&path));
}

/// Export every page that has something on it as a PNG picture, into a
/// folder: "Name - Page 01.png", "Name - Page 02.png", …
pub async fn export_pages(state: State) {
    let dialog = gtk4::FileDialog::builder()
        .title("Export Pages to Folder")
        .build();
    let canvas = state.canvas();
    if let Some(folder) = default_folder(&state, &state.note()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let Some(folder) = dialog
        .select_folder_future(Some(&state.window))
        .await
        .ok()
        .and_then(|f| f.path())
    else {
        return;
    };
    let name = note_name(&state);
    let prefs = DocPagesExportPrefs {
        export_format: DocPagesExportFormat::Png,
        ..Default::default()
    };
    let receiver = canvas.engine_ref().export_doc_pages(Some(prefs));
    let result = async {
        let pages = receiver.await??;
        let count = pages.len();
        for (i, bytes) in pages.into_iter().enumerate() {
            let file = vesper_engine::utils::doc_pages_files_names(name.clone(), i + 1) + ".png";
            write_file(&folder.join(file), bytes).await?;
        }
        Ok(count)
    }
    .await;
    match result {
        Ok(count) => toast(&state, &format!("Exported {count} page(s) as pictures")),
        Err(e) => report_export(&state, Err(e), "pages"),
    }
}

/// Export the selected strokes as a PNG picture.
pub async fn export_selection(state: State) {
    let prefs = SelectionExportPrefs {
        export_format: SelectionExportFormat::Png,
        ..Default::default()
    };
    let receiver = state.canvas().engine_ref().export_selection(Some(prefs));
    let bytes = match receiver.await {
        Ok(Ok(Some(bytes))) => bytes,
        Ok(Ok(None)) => {
            return toast(&state, "Select something first (Select tool, Ctrl+4)");
        }
        Ok(Err(e)) => return report_export(&state, Err(e), "selection"),
        Err(_) => return,
    };
    let name = format!("{} - Selection.png", note_name(&state));
    let Some(path) = ask_save_path(&state, "Export Selection", &name, "png").await else {
        return;
    };
    report_export(&state, write_file(&path, bytes).await, &file_name(&path));
}

/// Ask where to save an export. Adds `.ext` if the name has no extension.
async fn ask_save_path(state: &State, title: &str, name: &str, ext: &str) -> Option<PathBuf> {
    let dialog = gtk4::FileDialog::builder()
        .title(title)
        .initial_name(name)
        .build();
    if let Some(folder) = default_folder(state, &state.note()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let mut path = dialog.save_future(Some(&state.window)).await.ok()?.path()?;
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    Some(path)
}

fn report_export(state: &State, result: anyhow::Result<()>, what: &str) {
    match result {
        Ok(()) => toast(state, &format!("Exported “{what}”")),
        Err(e) => {
            tracing::warn!("exporting {what} failed: {e:#}");
            toast(state, &format!("Export failed: {e}"));
        }
    }
}

fn note_name(state: &State) -> String {
    state.note().name()
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_kinds() {
        assert_eq!(kind_of(Path::new("a/Tutorial.PDF")), Some(Kind::Pdf));
        assert_eq!(kind_of(Path::new("photo.jpeg")), Some(Kind::Picture));
        assert_eq!(kind_of(Path::new("logo.svg")), Some(Kind::Svg));
        assert_eq!(kind_of(Path::new("note.vspr")), Some(Kind::Note));
        assert_eq!(kind_of(Path::new("note.rnote")), Some(Kind::Note));
        assert_eq!(kind_of(Path::new("notes.txt")), None);
        assert_eq!(kind_of(Path::new("no-extension")), None);
    }
}

/// Engine-level tests: import a PDF, export PDF / pages, without any window.
#[cfg(test)]
mod engine_tests {
    use super::pdf_placement;
    use crate::testutil::{block_on, draw_stroke, tiny_pdf};
    use vesper_engine::Engine;
    use vesper_engine::document::Layout;
    use vesper_engine::engine::EngineConfigShared;
    use vesper_engine::engine::export::{DocPagesExportFormat, DocPagesExportPrefs};

    /// Import a 3-page PDF into an empty note like `import_pdf` does: the
    /// note becomes 3 fixed A4-shaped pages; exporting gives a PDF and 3 PNGs.
    #[test]
    fn import_pdf_then_export() {
        // Same settings as `import_pdf` uses for an empty note.
        let config = EngineConfigShared::default();
        {
            let mut config = config.write();
            let prefs = &mut config.import_prefs.pdf_import_prefs;
            prefs.page_width_perc = 100.0;
            prefs.adjust_document = true;
        }
        let mut engine = Engine::default();
        let _ = engine.install_config(&config);
        let receiver =
            engine.generate_pdf_pages_from_bytes(tiny_pdf(3), na::vector![0.0, 0.0], None, None);
        let pages = block_on(receiver).unwrap().unwrap();
        assert_eq!(pages.len(), 3, "one picture per PDF page");
        let _ = engine.import_generated_content(pages, true);

        let doc = &engine.document;
        assert_eq!(doc.config.layout, Layout::FixedSize);
        let (w, h) = (doc.config.format.width(), doc.config.format.height());
        assert!(
            (h / w - 842.0 / 595.0).abs() < 0.01,
            "pages have the PDF's shape"
        );
        assert!(
            (doc.height - 3.0 * h).abs() < 1.0,
            "the note has exactly 3 pages"
        );

        let pdf = block_on(engine.export_doc("test".into(), None))
            .unwrap()
            .unwrap();
        assert!(pdf.starts_with(b"%PDF"));

        let prefs = DocPagesExportPrefs {
            export_format: DocPagesExportFormat::Png,
            ..Default::default()
        };
        let pngs = block_on(engine.export_doc_pages(Some(prefs)))
            .unwrap()
            .unwrap();
        assert_eq!(pngs.len(), 3);
        assert!(pngs.iter().all(|png| png.starts_with(b"\x89PNG")));
    }

    /// A PDF imported into a note that already has writing on page 1 goes
    /// after that page.
    #[test]
    fn pdf_goes_after_existing_writing() {
        let mut engine = Engine::default();
        let _ = engine.set_doc_layout(Layout::FixedSize);
        let page_height = engine.document.config.format.height();
        assert!(pdf_placement(&engine).0, "a new note is empty");

        draw_stroke(&mut engine, &[(100.0, 300.0), (250.0, 300.0)]);

        let (empty, at) = pdf_placement(&engine);
        assert!(!empty);
        assert!(
            (at.y - page_height).abs() < 0.5,
            "starts at page 2, got y = {}",
            at.y
        );
    }
}
