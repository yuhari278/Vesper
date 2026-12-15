# M1 — Window and pressure-sensitive canvas

**Status:** ✅ Done, tested with a pen tablet by the user (2026-12-15)

## Goal
A window where you can draw with a pen tablet (pressure changes stroke width), erase with the pen's back end, move around, zoom, and undo/redo.

## How it works
```
pen / mouse / keyboard (GTK events)
        │  src/canvas/input.rs turns them into engine "PenEvents"
        ▼
Rnote Engine  ──returns──►  WidgetFlags ("please redraw", "zoom changed", ...)
        │                        │
        │                        ▼
        │              InkCanvas::handle_widget_flags acts on them
        ▼
engine.draw_to_gtk_snapshot()  ◄── GTK asks the canvas to draw (snapshot)
```
The engine does all the hard work: stroke smoothing, pressure, rendering and undo history. Our canvas only connects it to GTK.

## Files added
| File | What it does |
|---|---|
| `src/main.rs` | Starts the libadwaita app and registers keyboard shortcuts: Ctrl+Z undo, Ctrl+Shift+Z or Ctrl+Y redo, Ctrl +/−/0 zoom. |
| `src/window.rs` | The main window: a header bar with undo/redo buttons and a zoom % button, and the canvas. Defines the `win.undo`, `win.redo` and `win.zoom-*` actions. Undo/redo are greyed out when there's nothing to undo. |
| `src/canvas/mod.rs` | `InkCanvas`, a custom GTK widget that owns the `Engine`. `size_allocate` tells the engine the visible size and re-renders only what came into view. `snapshot` draws, `zoom_by` and `pan_by` move the camera, and a background loop handles the engine's tasks. |
| `src/canvas/input.rs` | Turns GTK input into engine events. Covers stylus detection, pressure (including in-between points for fast strokes), the eraser end of the pen, pen side buttons, the mouse, scroll/Shift+scroll to pan, Ctrl+scroll to zoom around the pointer, middle-drag to pan, pinch to zoom, and keys. Adapted from Rnote's `rnote-ui/src/canvas/input.rs`, including its Windows pen workaround (Rnote issue #785). |

## Differences from Rnote's UI (simpler, on purpose)
- Rnote puts the canvas in a `ScrolledWindow` with scrollbars. We move the engine's camera directly, which needs far less code.
- Rnote has tabs, a settings dialog and pen sounds. We have none of these yet.

## Review findings and fixes (done after M2)
| # | Finding | Fix |
|---|---|---|
| 1 | **Wasted CPU and battery:** a per-frame callback ran on every screen refresh (~60×/s) forever, even when idle. Measured idle CPU was 0.33%. | It now runs only while the engine actually wants animation frames (just the laser-pointer tool). Idle CPU is **0.00%**. See `schedule_animation_frame` in `src/canvas/mod.rs`. |
| 2 | **Running old code by accident:** `cargo run` while Vesper was open only woke the old window, so new code didn't show up. | Development builds now always start a new copy (`ApplicationFlags::NON_UNIQUE` when `debug_assertions` is on). Release builds still use one copy. |
| 3 | The engine's data folder (sounds/fonts) was hard-coded to the source tree, which would break installed or Windows builds. | New `engine_data_dir()` in `main.rs` looks next to the program first (`data/engine`), then falls back to the source tree. |
| 4 | Unused code: a "modified" flag with getters that nothing used yet. | Removed. It comes back with saving in M3. |
| 5 | Pointer-position helpers sat in `input.rs` with awkward names and inline imports. | Moved to `canvas/mod.rs` as `pointer_pos()` / `set_pointer_pos()`. |
| 6 | A nested `if` (clippy warning). | Collapsed into a `let … &&` chain. |

## How to test
1. `cargo run`
2. Press lightly, then harder: the line gets thicker.
3. Flip the pen: the eraser end erases.
4. Ctrl+Z / Ctrl+Shift+Z undo and redo.
5. Scroll to pan, Ctrl+scroll to zoom, Ctrl+0 or click the % to reset the zoom.

## Known limitations
- No saving yet (M3).
- Touch is only for pinch-zoom. Fingers don't draw (on purpose).
- Pressing the pen's middle side button while moving may also pan the view.
