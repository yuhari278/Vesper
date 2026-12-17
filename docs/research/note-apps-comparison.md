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

*Done in U8:* the lasso's simpler inside test. *Done in U9:* undo/redo
redraw only what changed (18 ms → 2.2 ms in a 2,270-item note), scrolling
back keeps drawings, zoom sharpens after 200 ms instead of 400 ms. U9
added a speed test (`src/speedtest.rs`): measure every speed-up below with
it before and after.

What is left, cheapest first:

1. **PDF pages a bit sharper than needed.** Draw PDF pages at about 1.5×
   the current zoom, so zooming in a little stays sharp without a redraw.
   Redrawing PDF pages is the slowest part of zooming (about 55 ms).
   Costs more memory per page. Small change.
2. **Middle of the screen first.** After a zoom, draw the strokes in the
   middle of the view before the ones at the edges, so the part you look
   at is sharp first. Small change.
3. **Large PDFs.** A made-up 300-page text PDF imports in 130 ms, but it
   is very simple. Measure a real heavy textbook (pictures, many fonts)
   before changing anything. Possible wins: import pages in parallel, show
   the first pages before the rest are done.
4. **Pen prediction (experiment).** Draw a short predicted tip ahead of
   the pen from its speed and replace it with the real points. This is
   what makes iPad and Windows ink feel instant. Needs care: a wrong
   guess looks like a flick.
5. **Saving only what changed.** Pictures and PDF pages in the `.vspr`
   zip could be reused when unchanged. Saving is already 44–52 ms, so
   only worth it for very large notes.
6. **GPU drawing: not now.** Checked in U9: GTK 4.24 does *not* draw
   shapes on the graphics card. It draws them on the CPU (cairo) and only
   caches the result; the graphics card just puts the pictures on
   screen, as it already does for Vesper's strokes. The ways to do it,
   if ever needed:

   | Way | Effort | What it gains |
   |---|---|---|
   | GTK's shape drawing (`GskPath`) for pen strokes | A few days, as an experiment | Unclear: still CPU drawing; keep only if the speed test shows a gain |
   | Own drawing on the graphics card (OpenGL / wgpu, strokes as triangles) | Weeks to months, plus upkeep | Instantly sharp zoom; but pressure strokes, highlighter blending, text and selection all need redoing, PDF export would still use cairo (screen and PDF may differ), riskier on Windows and NVIDIA |
   | Vello (a GPU drawing library for Rust) | Several weeks | Same gains with less own code; still version 0.x, and handing its pictures to GTK without a slow copy is awkward |

   Only worth it if zooming still bothers you after 1 and 2. Then start
   with the `GskPath` experiment.

## 5. Features worth adding (ranked for PDF lecture notes)

| # | Feature | Why | Size |
|---|---|---|---|
| 1 | ✅ *Done in U8.* **Vertical space tool + laser pointer** | The engine already has both; only tool bar buttons are missing | Small |
| 2 | **Search**: note names, typed text, and PDF text (already stored for the highlighter), with results highlighted | Top-5 reason people choose apps; Rnote's #224 | Medium |
| 3 | **Page overview**: thumbnails to jump between pages, add/move/delete pages | Xournal++, GoodNotes, OneNote all have it | Medium |
| 4 | **Hold to snap shapes**: hold the pen still at the end and a rough circle, rectangle or line becomes neat | OneNote, GoodNotes, Samsung; good for diagrams | Medium |
| 5 | ✅ *Done in U8.* **Underline / strike-through PDF text** with the same snapping as the highlighter | Xournal++ has it; reuses M4b's text lines | Small |
| 6 | **Pen side buttons** choose eraser, select or any tool; hold a key for a tool temporarily | Rnote, Xournal++; Xournal++ request #2310 | Small–medium |
| 7 | **Audio recording** synced with your writing (tap a stroke to hear it) | Second most cited reason; Notability's core | Large |
| 8 | Ruler / set square | Xournal++; Rnote request | Medium |
| 9 | Folders inside the notes folder, rename/delete in the sidebar | Organisation (M3 limit) | Small–medium |
| 10 | Handwriting → text / handwriting search | OneNote, GoodNotes; needs an offline recognition model | Large |
| 11 | Android version | Rnote's top request (#390), Saber has it | Very large |

## 6. Suggested order from here

1. **Try U9 with your pen**: undo flicker, and whether the page sharpens
   at the right moment after zooming.
2. **Search** (feature 2): the biggest missing feature for lecture notes.
   The PDF text is already stored for the highlighter.
3. **Page overview** (feature 3): thumbnails to jump, add, move and delete
   pages.
4. **Zoom polish** (speed-ups 1 and 2), if zooming still feels slow.
5. **Hold to snap shapes** (feature 4) and **pen side buttons** (feature 6).
6. Larger work later: audio recording, handwriting search, Android.
   GPU drawing only if speed-ups 1 and 2 aren't enough.

## Sources
- Rnote: github.com/flxzt/rnote (README, releases API, `crates/rnote-engine/src/store/render_comp.rs`, `store/mod.rs`, `rnote-ui/src/canvas/input.rs`), issues #1024, #1063, #1076, enhancement list.
- Xournal++: github.com/xournalpp/xournalpp (README, CHANGELOG, `src/core/control/jobs/RenderJob.cpp`, `model/Stroke.h`, `undo/UndoRedoHandler.h`, `gui/inputdevices/InputContext.h`, `control/PdfCache.h`, `control/tools/StrokeStabilizerEnum.h`), issues #919, #1174, #2152, #2310.
- OneNote: support.microsoft.com (drawing tools, ink gestures, convert ink, Ink to Text Pen); techcommunity.microsoft.com (refreshed OneNote).
- GoodNotes / Notability: goodnotes.com blog, App Store listing, MacRumors, Setapp, ClickUp comparisons; swift.org (GoodNotes web renderer).
- Saber: github.com/saber-notes/saber README.
- Low-delay ink: developer.apple.com (predicted and coalesced touches); learn.microsoft.com (InkPresenter, DirectInk wet/dry ink); android-developers.googleblog.com (Jetpack Ink API).
