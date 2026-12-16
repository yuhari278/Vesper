# U9: Faster undo, redo, scrolling and zoom

You picked **undo/redo in big notes** and **zooming and scrolling** as the
slow parts. GPU drawing was left out: GTK 4.24 still draws shapes on the
CPU (it only caches them), so it wouldn't make Vesper faster.

## How it was measured
`src/speedtest.rs` is a speed test that is not run by default. It opens
copies of notes and measures, until everything in view is drawn again:
- the **total time**;
- the **time on the main thread**, which is when the window can't show
  new frames;
- **how many strokes were drawn again**.

```text
VESPER_SPEED_NOTES=/folder/with/copies cargo test --release speed -- --ignored --nocapture
```
It ran on copies of your three notes (*Tutorial 1 Chem*, 2,270 items;
*New Document*; the Xmum PDF note) and on a made-up 300-page PDF.

## What changed

| | Before | After |
|---|---|---|
| Undo in *Tutorial 1 Chem* | 17.9 ms, 356 strokes drawn again, 10.5 ms on the main thread | **2.2 ms, 0 strokes**, 2.2 ms on the main thread |
| Redo in *Tutorial 1 Chem* | 18.2 ms, 357 strokes | **2.2 ms, 1 stroke** (the one that came back) |
| Undo in the PDF note | 30 ms (PDF pages drawn again) | **under 0.1 ms** |
| Scrolling back up one screen (*Tutorial*) | 11.5 ms, 245 strokes | **5.7 ms, 3 strokes** |
| Page sharp again after zooming | starts 400 ms after the last zoom step | **starts after 200 ms** |

1. **Undo and redo draw only what changed.** Rnote drew every stroke
   again after an undo, so the screen flickered in big notes and PDF
   pages were redrawn. Now a stroke that is the very same in both states
   keeps its drawing.
2. **Undo and redo update the stroke search tree** (used to find
   strokes at a place) for only the changed strokes, unless more than
   64 changed. They also check the view once instead of twice.
3. **Strokes just off screen keep their drawing.** Up to one screen
   beyond each edge, strokes keep their drawing instead of dropping it,
   so scrolling back doesn't redraw them. Further away they still drop
   it, to save memory.
4. **Zoom sharpens sooner.** After you stop pinching or Ctrl+scrolling,
   the page is drawn sharp at the new zoom after 200 ms instead of
   400 ms. Every zoom step restarts the wait, so it still doesn't fire
   in the middle of a pinch.

What stays the same: zooming must still draw everything in view at the
new size (about 17–25 ms in *Tutorial*, 55 ms for PDF pages). That work
runs in the background, and the old drawing is shown stretched until then.

## Tests
- `undo_and_redo_draw_only_what_changed`, `scrolling_back_keeps_the_drawings`
  (app, `speedtest.rs`).
- `undo_and_redo_keep_the_rtree_right_and_draw_only_changes` (engine): it
  moves, adds and removes strokes, then undoes and redoes. The search
  tree must still find every stroke, and only the changed strokes are
  drawn again.
- Clippy clean; 72 app tests and 14 engine tests pass.

## ⚠️ Try it
- Undo and redo a lot in a big note: the strokes shouldn't flicker.
- Zoom with a pinch or Ctrl+scroll: does 200 ms feel right, or does the
  page now sharpen too often while you're still zooming?
