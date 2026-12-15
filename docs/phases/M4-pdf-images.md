# M4 — PDF import, pictures, clipboard, export

**Status:** ✅ Done, tested by the user (2026-12-15). One finding (the highlighter hides PDF text) moves to **M4b**.

## Goal
Write on PDFs (tutorials, worksheets), put pictures into notes, copy and paste, and get notes out again as PDF or pictures.

## What you get
| Feature | How |
|---|---|
| Import PDF | ☰ → *Import PDF or Picture…* (**Ctrl+I**), or drag the file onto the page. **Empty note:** the pages take the PDF's shape, one PDF page per note page (like OneNote's printout). **Note with writing:** the PDF pages are added after the last page with content. |
| Insert picture | Same menu or drag-and-drop: PNG, JPEG, WebP, BMP, GIF, SVG. It arrives selected (Select tool), ready to move and resize. |
| Copy / Cut / Paste | **Ctrl+C / Ctrl+X / Ctrl+V**. Strokes go between notes, and also to and from Rnote. Pictures and screenshots from other apps paste as pictures; copied files paste as imports. |
| Export as PDF | **Ctrl+E**. The whole note, with your writing. |
| Export pages as pictures | One PNG per page with content: `Name - Page 01.png`, … |
| Export selection | The selected strokes as one PNG. |
| Drop a `.rnote` file | Opens it. |

## How it works
- The engine does the heavy work on background threads: reading PDF pages (with the `hayro` PDF library) and rendering exports. We `await` the results, so the window never freezes. A big PDF shows "Importing PDF…" until it's done.
- **Imported PDF pages are stored as pictures in the note** (vector, so sharp at any zoom). The note no longer needs the original PDF file.
- **RefCell rule:** the engine sits in a `RefCell`. An engine call that starts background work and the `.await` on its result are always **separate statements**. Otherwise the engine would stay borrowed while waiting, and any other event that touches it would crash the app.
- When an import or paste switches the engine to its selector, the toolbar follows and shows **Select**.

## Files
| File | Change |
|---|---|
| `src/imexport.rs` (new) | Import (PDF, pictures, files), drag-and-drop, copy/cut/paste, all three exports. |
| `src/document.rs` (edited) | Shared helpers `write_file` (safe write: temp file, then rename) and `default_folder` (where dialogs start). |
| `src/window.rs` (edited) | ☰ menu in three sections (file / insert / export), the new actions, the drop target. Debug-only `win.debug-import` action. |
| `src/tools.rs` (edited) | The toolbar follows the engine to Select after an import or paste. Select hint now mentions Ctrl+C / Ctrl+V. |
| `src/main.rs` (edited) | Shortcuts Ctrl+I, Ctrl+C/X/V, Ctrl+E. Screenshot tool option `VESPER_SCREENSHOT_IMPORT=file`. |

## Review findings and fixes
| # | Finding | Fix |
|---|---|---|
| 1 | **Found by you:** the highlighter hides PDF text. Cause, checked in the engine code: the drawing order is already right (PDF → highlights → ink), but highlight colors are solid and painted normally. | Moved to **M4b**: draw highlights with *multiply*, so text stays visible and overlaps don't darken. The plan's idea of changing the layer order turned out to be unnecessary. |
| 2 | "Importing PDF…" stayed on screen after the import finished. | The message is removed as soon as the import ends, also on errors. |
| 3 | Where a PDF goes (empty note or after your writing) was buried inside the async import code, so it couldn't be tested. | Moved into `pdf_placement`, with its own test. |
| 4 | Tests that wait on the engine shared GTK's main loop across test threads, which crashed (GTK forbids it). | Each test uses its own loop (`MainContext::new()`). |
| 5 | The toolbar sync read the engine after every single change. | It now only checks when the engine says the UI should refresh. |
| 6 | A test helper was public for no reason. | Made private. |

## Tests
```bash
cargo test     # 10 tests
cargo clippy   # 0 warnings in our code
```
New tests:
- `import_pdf_then_export`: builds a real 3-page PDF in the test and imports it into an empty note. Checks 3 pages in the PDF's shape and a fixed page layout, that PDF export gives a valid PDF, and that page export gives 3 PNGs.
- `pdf_goes_after_existing_writing`: with writing on page 1, a PDF starts on page 2.
- `file_kinds`: `.PDF`, `.jpeg`, `.svg` and `.rnote` are recognised; unknown files are refused.

Checked with screenshots: an imported PDF (sharp text), and an inserted picture (selected, toolbar on Select).

## Manual test
1. Ctrl+N, then Ctrl+I with a tutorial PDF. Write on it.
2. Ctrl+E, then open the PDF in a viewer.
3. Copy a screenshot, Ctrl+V. Select strokes, Ctrl+C, open another note, Ctrl+V.
4. ☰ → *Export Pages as Pictures…*.

## Known limitations
- Password-protected PDFs can't be imported (a message says so).
- Exporting pages overwrites files with the same names in the chosen folder. Re-exporting a note that now has fewer pages leaves the old extra page pictures behind.
- Pasting plain text does nothing yet: text boxes come in M5.
