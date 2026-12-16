# U7 — A small pen pointer

**Goal:** the pointer shouldn't distract while writing with the pen.

## How it works (your choices)
- With the **pen** (stylus) and the **pen, highlighter or shapes** tool,
  the pointer over the page is a **small dot**: a dark dot in a light
  ring, 9 px in all, so it shows on white paper, PDFs and dark pages.
  The middle of the dot is the pen tip.
- The **mouse keeps the normal pointers**: the arrow, and the crosshair
  while drawing. Select, Text and the eraser also keep them with the pen.
- **Preferences → Look → Pen pointer** changes it:
  - Small dot (default)
  - Small crosshair (11 px, thin, with a light outline)
  - Dot in pen colour and size (as wide as the line at this zoom, up to
    96 px; follows colour, width and zoom changes)
  - Hidden (the ink shows where you write)
  - Normal arrow (as before)

## Code
- `src/canvas/pointer.rs` (new): chooses the pointer (`look`) and draws
  it with cairo into a cursor picture (`cursor`).
- `src/canvas/mod.rs`: `update_pointer(stylus, down)` replaces
  `set_drawing_cursor`; the cursor is only made again when it changes.
  `set_pen_pointer` for the setting.
- `src/canvas/input.rs`: pen events call `update_pointer`.
- `src/settings.rs`: `pen_pointer` (`PenPointer`), default `dot`.
- `src/preferences.rs`: the Pen pointer row; `src/tabs.rs` applies it
  to each new tab.

## Checked
- `cargo clippy --all-targets`: no warnings. `cargo test`: 65 app tests
  pass. New (`pointer.rs`):
  - `the_pen_gets_a_small_pointer_and_the_mouse_keeps_the_arrow`: every
    setting, pen vs mouse, other tools, the pen dot's colour and size.
  - `every_pointer_can_be_made`: each cursor picture is made; the dot is
    9×9 with its hotspot in the middle.
- The dot, the crosshair and a yellow pen dot were saved as pictures and
  looked at, enlarged, on white and on a dark page: all three show on both.

## Try with your pen
- Hover and write with the pen: a small dot, no arrow.
- Move the mouse over the page: the normal arrow.
- Try the other choices in Preferences → Look → Pen pointer.
