# Vesper compared with other pen note apps (December 2026)

Research by three helpers (web, GitHub source, changelogs). Facts about
Vesper come from its own code and phase notes, and the Rnote engine facts
were checked against Vesper's copy of it. **(?)** marks things that could
not be confirmed from a primary source (helpers' web search was thin for
OneNote, GoodNotes and Notability).

Apps looked at: **Rnote 0.14.2** (Vesper's engine started from it),
**Xournal++ 1.3.8**, **OneNote** (Windows), **GoodNotes 6**, **Notability**,
**Saber**, **Stylus Labs Write**, **Samsung Notes**, **reMarkable**.

## 1. Features side by side

✅ has it · ◐ partly · ❌ no · (?) unconfirmed

| Feature | Vesper | Rnote | Xournal++ | OneNote | GoodNotes / Notability | Saber |
|---|---|---|---|---|---|---|
| Pressure, stroke models (Simple/Curved/Modeled), pressure curves | ✅ | ✅ | ◐ stabilizers instead | ✅ | ✅ | ✅ |
| Highlighter **behind ink, even colour** | ✅ multiply | ❌ marker on top | ◐ opacity | (?) | (?) | ✅ |
| Highlighter **snaps to PDF text** | ✅ | ❌ | ✅ select text → highlight/underline/strike | (?) | (?) | ❌ |
| Shift / modifier straight lines | ✅ 15° snaps | ❌ | ✅ rotation snap | ✅ | ✅ | (?) |
| **Hold to snap shapes** / shape recognizer | ❌ | ❌ | ✅ recognizer | ✅ hold | ✅ hold | (?) |
| Shapes tool, text boxes | ✅ | ✅ | ✅ + LaTeX | ✅ | ✅ | ◐ |
| Lasso, move, resize, recolour | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Ruler / set square / compass | ❌ | ❌ (request #147) | ✅ | ✅ ruler | ✅ ruler (?) | (?) |
| **Vertical space tool** | ❌ (in engine, not shown) | ✅ | ✅ | ✅ | ❌ | ❌ |
| **Laser pointer** | ❌ (in engine, not shown) | ✅ | ✅ | ✅ | ✅ (?) | ❌ |
| Pages, infinite canvas, backgrounds | ✅ | ✅ | ◐ pages only (request #1174) | ✅ infinite | ◐ pages | ✅ |
| PDF import, **PDF kept inside the note** | ✅ | ✅ | ❌ links to the PDF file | ✅ | ✅ | ✅ |
| Export PDF / PNG / SVG | ✅ | ✅ | ✅ keeps PDF links | ✅ | ✅ | ✅ |
| **Page overview / thumbnails** | ❌ | ◐ | ✅ page sidebar, bookmarks | ✅ page list | ✅ | ✅ |
| Layers | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ |
| **Search** (note names, PDF text, typed text) | ❌ | ❌ (request #224) | ◐ (?) | ✅ | ✅ | ❌ |
| Handwriting search / ink → text | ❌ | ❌ | ❌ (request #2152) | ✅ | ✅ | ❌ |
| **Audio recording synced to ink** | ❌ | ❌ | ✅ tap stroke to play | ✅ (?) | ✅ Notability's best feature | ❌ |
| Ink replay | ✅ | ❌ | ❌ | ✅ (?) | ❌ | ❌ |
| Tabs | ✅ | ✅ + overview | ✅ | sections | ✅ (?) | ❌ |
| Notebooks / nested folders | ◐ one folder | ◐ file browser | ❌ (request #799) | ✅ notebook/section/page | ✅ | ✅ nested |
| **Your own shortcuts** | ✅ | ◐ (request #590) | ❌ (top request #919) | ◐ | ❌ | ❌ |
| Pen side buttons → tools | ❌ | ✅ | ✅ | ✅ | ✅ (Pencil) | (?) |
| Hold a key for a temporary tool | ❌ | ❌ | ❌ (request #2310) | ❌ | ❌ | ❌ |
| Dark pages | ✅ | ❌ | ◐ recolour filter | ❌ | ◐ | ✅ inverts PDFs too |
| Earlier versions + "changed elsewhere" protection | ✅ | ◐ reload toast | ◐ autosave backup | ✅ (cloud) | ✅ (cloud) | ◐ |
| Fonts that look the same everywhere | ✅ bundled | ❌ | ❌ | ✅ | ✅ | ✅ |
| Sync | folder (Syncthing…) | folder | folder | OneDrive | iCloud / own | Nextcloud, encrypted |
| Platforms | Linux, Windows (untested) | Linux, Win, Mac | Linux, Win, Mac | all | all | all incl. Android |
| AI features | ❌ | ❌ | ❌ | Copilot | spellcheck, summaries | ❌ |

**Where Vesper is already ahead of Rnote and Xournal++:** the OneNote-style
highlighter (behind ink, even colour, snaps to text), your own shortcuts
(the most wanted Xournal++ feature), ink replay, dark pages, protection
against overwriting a note changed on another computer, earlier versions,
fonts that travel, and the PDF stored inside the note.

## 2. What users pick apps for (ranked, from reviews and forums)

1. Ink feel and low delay ("like paper").
2. **Audio recorded with the notes**, tap the writing to hear that moment.
3. Infinite canvas / free layout.
4. Strong **PDF annotation** (slides, textbooks).
5. **Search**, including handwriting.
6. Price, no subscription.
7. Runs on all their devices.
8. Organisation (notebooks, folders).
9. Clean diagrams: shape snapping, lasso, ruler.
10. AI help (newer).
11. Privacy, own files.
12. Distraction-free writing.

## 3. Core logic ("baseline") compared

| | Vesper (engine from Rnote) | Xournal++ | Big commercial apps |
|---|---|---|---|
| Drawing | Each stroke drawn on the CPU (cairo) into a picture in background threads (`rayon`), only for the view + 40 % margin; redrawn when you move 30 % out of it or zoom | Each page has one cached picture; only changed rectangles are redrawn, off the main thread | GPU (Metal, DirectX); Windows "wet ink" drawn on a separate high-priority thread, "dry" ink after |
| While writing | Only the newest piece of the stroke is drawn (`append_rendering_last_segments`) | Same idea | **Predicted** pen positions drawn ahead and replaced (Apple, Windows, Android) → feels faster |
| Finding strokes | R-tree of stroke boxes, then exact test | Bounding box, then exact test, no index (?) | (?) |
| Lasso | `geo` polygon-in-polygon test per stroke piece (slow, and warns on crossed lassos) | own geometry | (?) |
| Undo | Up to 100 snapshots, cheap (shared copy-on-write maps), but **every stroke is redrawn after an undo** | List of small "undo actions" (only what changed) | (?) |
| Smoothing | Simple / Curved / Modeled (Google's ink-stroke-modeler) | Stabilizers: averaging, deadzone, inertia | One-Euro filters, prediction |
| PDF | `hayro` (pure Rust), pages stored as vector pictures in the note; text lines read once more for the highlighter | Poppler, pages cached as pictures, cache trimmed for pages off screen | (?) |
| Saving | Whole note written at once (`.vspr` zip, 44–52 ms on your notes), in the background | Whole file (gzip XML) | Incremental, cloud (?) |
| Known weak spots | CPU drawing on weak computers; large PDFs (Rnote: 286 pages took 27 s to open) | Big PDFs, scroll/zoom (improved 1.3.4) | — |

## 4. Speed-ups worth doing in Vesper (ranked)

*Done in U8:* 1 (lasso). And from section 5: 1 (vertical space, laser) and 5 (underline / strike-through).

1. **Lasso: a simpler inside test.** Test whether each piece's corners are
   inside the lasso (point in polygon) instead of `geo`'s full
   shape-against-shape test. Removes the "invalid ring / no winding order"
   warnings you saw, fixes edge cases with crossed lassos, and is much
   faster for big selections. Small change, `store/stroke_comp.rs`.
2. **Undo redraws only what changed.** After an undo, the engine marks
   *every* stroke for redrawing. It can compare the two snapshots (shared
   pointers make that cheap) and redraw only strokes that differ. Big
   notes with PDFs then undo without the brief blank/placeholder flash.
3. **Large PDFs.** Measure importing a 200–300 page PDF. Likely wins: read
   the text lines in the same pass as the page drawing, import pages in
   parallel, and show the first pages before the rest are done.
4. **Pen prediction (experiment).** Draw a short predicted tip ahead of
   the pen from its speed and replace it with the real points. This is
   what makes iPad and Windows ink feel instant. Needs care: a wrong
   guess looks like a flick.
5. **GPU drawing (long term).** GTK 4.14+ can draw paths on the GPU
   (`GskPath`). Drawing strokes that way instead of CPU pictures is what
   would fix lag on weak computers (Rnote's own maintainer names CPU
   drawing as the cause). Large project.
6. **Saving only what changed.** Pictures and PDF pages in the `.vspr`
   zip could be reused when unchanged. Saving is already 44–52 ms, so
   only worth it for very large notes.

## 5. Features worth adding (ranked for PDF lecture notes)

| # | Feature | Why | Size |
|---|---|---|---|
| 1 | **Vertical space tool + laser pointer** | The engine already has both; only tool bar buttons are missing | Small |
| 2 | **Search**: note names, typed text, and PDF text (already stored for the highlighter), with results highlighted | Top-5 reason people choose apps; Rnote's #224 | Medium |
| 3 | **Page overview**: thumbnails to jump between pages, add/move/delete pages | Xournal++, GoodNotes, OneNote all have it | Medium |
| 4 | **Hold to snap shapes**: hold the pen still at the end and a rough circle, rectangle or line becomes neat | OneNote, GoodNotes, Samsung; good for diagrams | Medium |
| 5 | **Underline / strike-through PDF text** with the same snapping as the highlighter | Xournal++ has it; reuses M4b's text lines | Small |
| 6 | **Pen side buttons** choose eraser, select or any tool; hold a key for a tool temporarily | Rnote, Xournal++; Xournal++ request #2310 | Small–medium |
| 7 | **Audio recording** synced with your writing (tap a stroke to hear it) | Second most cited reason; Notability's core | Large |
| 8 | Ruler / set square | Xournal++; Rnote request | Medium |
| 9 | Folders inside the notes folder, rename/delete in the sidebar | Organisation (M3 limit) | Small–medium |
| 10 | Handwriting → text / handwriting search | OneNote, GoodNotes; needs an offline recognition model | Large |
| 11 | Android version | Rnote's top request (#390), Saber has it | Very large |

## Sources
- Rnote: github.com/flxzt/rnote (README, releases API, `crates/rnote-engine/src/store/render_comp.rs`, `store/mod.rs`, `rnote-ui/src/canvas/input.rs`), issues #1024, #1063, #1076, enhancement list.
- Xournal++: github.com/xournalpp/xournalpp (README, CHANGELOG, `src/core/control/jobs/RenderJob.cpp`, `model/Stroke.h`, `undo/UndoRedoHandler.h`, `gui/inputdevices/InputContext.h`, `control/PdfCache.h`, `control/tools/StrokeStabilizerEnum.h`), issues #919, #1174, #2152, #2310.
- OneNote: support.microsoft.com (drawing tools, ink gestures, convert ink, Ink to Text Pen); techcommunity.microsoft.com (refreshed OneNote).
- GoodNotes / Notability: goodnotes.com blog, App Store listing, MacRumors, Setapp, ClickUp comparisons; swift.org (GoodNotes web renderer).
- Saber: github.com/saber-notes/saber README.
- Low-delay ink: developer.apple.com (predicted and coalesced touches); learn.microsoft.com (InkPresenter, DirectInk wet/dry ink); android-developers.googleblog.com (Jetpack Ink API).
