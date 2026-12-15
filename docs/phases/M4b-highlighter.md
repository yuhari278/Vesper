# M4b — OneNote-style highlighter

**Status:** ✅ Done and self-tested (2026-12-15, while you were away). Not yet tried by hand with the tablet: see *Manual test* at the end.

## Goal
Fix what bothers you about Rnote's highlighter:
1. A highlight must **not hide the PDF text** under it, and where two highlights overlap it must **not get darker**. Pen ink stays on top.
2. A highlight drawn over PDF text **snaps to the text lines**, like OneNote: neat rectangles over the words, also across several lines.

## What you get
| Feature | How |
|---|---|
| Text stays readable | Highlights are mixed with the page like a real highlighter pen ("multiply"): yellow on white paper stays yellow, black letters stay black. |
| Even color | All highlights are drawn as one layer, so overlapping or repeated strokes give the same color, never a darker patch. |
| Ink on top | Pen writing is always drawn above highlights, even if you highlight over it later. |
| Snap to text | Draw over words in an imported PDF and let go: the stroke turns into neat rectangles covering exactly those letters (whole letters, from where you started to where you stopped). |
| Several lines | Drag from a word in one line down to a word in a later line: like selecting text, the first line is covered from the start word to its end, the lines in between completely, and the last line up to the end word. Up or down doesn't matter. |
| Free highlighting | Hold **Alt** while drawing to keep the stroke as you drew it. Strokes that don't start and end on text (margin notes, circling a figure) also stay freehand. |
| Same everywhere | Exports (PDF, PNG pages, selection picture), the clipboard picture, and copy/paste between notes all look like the screen. |
| Hint | The highlighter's tool bar now says "Snaps to PDF text · hold Alt to draw freely". |

## How it works
- **Drawing (screen):** the canvas draws in three steps: (1) paper, PDF pages and pictures; (2) all highlights, plus the one you are drawing, as one group blended with GTK's *multiply* mode onto step 1; (3) the ink. The engine already kept highlights in their own layer between PDF and ink. The problem was only that solid colors were painted normally.
- **Exports:** cairo does the same with `push_group` + `Operator::Multiply`. The engine used to make page and selection pictures by writing an SVG first and then rendering that SVG. SVG renderers don't support cairo's blend, so the pages came out black. Pictures are now drawn directly. SVG exports, which can't do multiply, get see-through highlights instead, so text still shows and overlaps still don't darken.
- **Copy/paste:** the clipboard data now remembers which strokes are highlights (`inkpad_highlighters`, ignored by Rnote), and paste puts them back into the highlight layer.
- **Text positions:** on PDF import, each page is read once more by the `hayro` PDF library to collect the box of every letter. The letters are grouped into lines, with columns kept apart. They are stored on the page's picture as fractions of the page size, saved in the note as `inkpad_text_lines` and ignored by Rnote. They therefore follow the page when you move or resize it, and survive saving and reopening.
- **Snapping:** when the highlighter lifts, the stroke is checked against the lines near it. It snaps only if it starts and ends on a line and at least 60 % of it runs over text. The freehand stroke is then replaced by rectangles, in the same undo step: one Ctrl+Z removes the whole highlight.

## Files
| File | Change |
|---|---|
| `crates/vesper-engine/src/pdftext.rs` (new) | Reading letter boxes from PDF pages, grouping them into lines, placing them on the note, and the snapping rule (`snap_rects`, `snap_highlight`). 5 unit tests. |
| `crates/vesper-engine/src/engine/rendering.rs` | Screen drawing in three steps with the multiply blend. |
| `crates/vesper-engine/src/store/render_comp.rs` | Stroke drawing can be limited to some layers. |
| `crates/vesper-engine/src/engine/strokecontent.rs` | Highlight flags; multiply in cairo drawing; new `gen_image` (direct picture). |
| `crates/vesper-engine/src/store/stroke_comp.rs` | Copy/cut/export keep the flags; paste restores the highlight layer. Removed a function that became unused. |
| `crates/vesper-engine/src/engine/export.rs`, `pens/selector/mod.rs` | Pictures made directly instead of via SVG. |
| `crates/vesper-engine/src/strokes/vectorimage.rs`, `bitmapimage.rs`, `stroke.rs` | Pages store their text lines; filled on PDF import. |
| `crates/vesper-engine/src/pens/brush.rs` | Snapping on pen-up; Alt turns it off. |
| `crates/vesper-engine/Cargo.toml`, `src/lib.rs` | `kurbo013` (the geometry library version hayro uses; already downloaded, nothing new) and the new module. |
| `crates/ENGINE.md` | All of the above listed as our patches. |
| `src/highlighter.rs` (new) | Tests for the whole feature (below). |
| `src/testutil.rs` (new) | Test helpers shared by all tests: the small PDF builder, waiting on the engine, drawing a stroke (optionally holding Alt). |
| `src/imexport.rs` | Its tests use the shared helpers. |
| `src/tools.rs` | Highlighter hint. The GTK widget test runs on GTK's shared test thread (`gtk4::test_synced`). |
| `src/main.rs` | Registers the new modules. |

## Review findings and fixes
| # | Finding | Fix |
|---|---|---|
| 1 | **PNG/JPEG exports were completely black** with the first version of the multiply fix: the SVG step in between doesn't understand cairo's blend. | Pictures are drawn directly with cairo (`StrokeContent::gen_image`), for page, selection and clipboard pictures and thumbnails. SVG export uses see-through highlights. |
| 2 | Pasting would have put highlights back as ink, hiding the text again. | The clipboard data carries highlight flags; a test covers it. |
| 3 | The engine no longer compiled without its `ui` feature (a missing `#[cfg]`). The app always uses `ui`, but the engine's own tests don't. | Gates restored; both builds are clean. |
| 4 | Two GTK tests could clash when the test runner put them on different threads. | Both use `gtk4::test_synced`. |
| 5 | Saved text positions had up to 9 digits each. | Rounded to 4 decimals (a tenth of a pixel) to keep notes small. |
| 6 | Screenshot check: the app's window stayed empty after an import. | **Not an app bug**: while you're away the display is asleep, so the compositor sends GTK no frames (checked: one frame, then none). The on-screen drawing is tested offscreen instead (below). |

## Tests
```bash
cargo test                     # 17 tests (Vesper)
cargo test -p vesper-engine     # 7 tests (5 new, for the snapping rule)
cargo clippy --all-targets     # 0 warnings in our code (3 old ones in untouched Rnote code)
```
New tests, all using a real PDF built inside the test:
- `exported_highlights_keep_text_readable_and_even`: exports a page with two overlapping highlights and a pen line, then reads its pixels. Text under the highlight is dark, the overlap is the same yellow as a single highlight, and the ink is black.
- `highlights_on_screen_keep_text_readable_and_even`: the same checks on the screen drawing, rendered offscreen with GTK's renderer.
- `pasted_highlights_stay_highlights`: copy all → clipboard JSON → paste into a new note → the same checks.
- `pdf_import_reads_the_text_lines`: 5 lines, and 10 letters in "Page 1 line 1".
- `highlight_over_text_snaps_to_it`: a wobbly stroke over part of a line becomes 1 rectangle exactly as tall as the line. A drag from line 2 into line 3 becomes 2 rectangles: line 2 up to its end, line 3 from its start.
- `alt_or_no_text_keeps_the_highlight_freehand`.
- `snapping_still_works_after_saving_and_opening`.
- Engine unit tests: one line, several lines (also drawn upwards), a short dab, strokes away from text, and grouping letters into lines and columns.

Also checked on your worksheet PDF: 8 lines per page, and all 46 letters of "Page 1 line 1: The quick brown fox jumps over the lazy dog" found.

## Limits
- **PDFs imported before this version don't snap**, because their text positions weren't saved. Import them again; the "multiply" part works for them right away.
- Scanned PDFs (pictures of pages) have no text, so highlights stay freehand there.
- Rotated pages don't snap.
- Text drawn with unusual fonts (Type 3) is skipped.
- In real Rnote, Vesper highlights look like solid strokes again, and snapped ones are rectangles. Rnote ignores our extra data.

## Manual test
1. Ctrl+N, Ctrl+I a PDF with text, pick the highlighter.
2. Drag over a few words, let go: neat yellow box, text readable.
3. Highlight the same words again: no darker color.
4. Drag from a word in one line down to a word two lines lower.
5. Hold Alt and draw: stays freehand. Circle a picture: stays freehand.
6. Write with the pen across a highlight: ink stays on top.
7. Ctrl+Z after a snapped highlight: it disappears in one step.
8. Ctrl+E and look at the PDF; ☰ → *Export Pages as Pictures…*.
