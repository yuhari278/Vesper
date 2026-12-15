# M5 — Shapes and text boxes

**Status:** ✅ Done and self-tested (2026-12-15, while you were away). Not yet tried by hand: see *Manual test*. The tool bar look could not be checked with screenshots (the display was asleep).

## Goal
Draw neat shapes, and type text onto a note (questions, labels, answers), with **text that stays exactly where it is on every computer**. The cause of your Rnote problem (text boxes shifting a few cm between desktop and laptop) is fixed here.

## What you get
| Feature | How |
|---|---|
| **Shapes tool** (Ctrl+5) | Pick a shape from the gallery button: line, arrow, rectangle, ellipse, connected lines, polygon, curve, grid, graph axes, graph axes with 4 quadrants. Drag to draw. **Hold Ctrl** for straight lines, squares and circles. |
| Shape look | *Neat lines* or a *hand-drawn* look. Color (8 + custom), optional light fill in the same color, 4 widths. |
| **Text tool** (Ctrl+6) | Click to start a text box, type. Drag its right edge to set the width (text wraps). Accents, compose key and other scripts work (GTK input method). |
| Text options | Font, size (default 16 ≈ 12 pt), **Bold**, *Italic*, color. They change the text box you're editing (or the selected text), and new text boxes. |
| Fonts that travel | Vesper ships **Noto Sans** (default) and **Noto Serif** and uses them by name. Text looks the same on every computer, including Windows later. Other installed fonts are listed after them. |
| Missing-font warning | Opening a note whose text uses a font this computer doesn't have shows: *"This note's text uses fonts missing here (…), so it may look different"*. |
| Paste text | Ctrl+V with text on the clipboard: into the text box you're editing, or as a new text box. Ctrl+C copies selected text. |

## How it works
- **Why the text moved in Rnote:** a text box stores only a font *name*, and Rnote's default is the generic name "serif". Every computer maps that to whatever serif font it has: DejaVu Serif inside the Rnote Flatpak, Noto Serif outside. Different letter widths mean different line breaks and different heights, so handwriting next to the text no longer lines up.
- **The fix:** Vesper registers its own font files (`data/fonts`) with fontconfig at startup, before anything draws text. This is for Vesper only; nothing is installed system-wide. New text boxes get the font by its exact name, "Noto Sans".
- The engine draws text on several threads (screen and exports). Each thread reads the font list when it first draws text, which is why the fonts are registered at the very start.
- **Typing:** while a text box is being edited, the engine tells the canvas to turn on the GTK input method. Key presses then arrive as text: accents, dead keys, compose, IME. Otherwise keys stay plain key presses (Delete, arrows).
- **Narrow windows:** tool options can be wide (Shapes ≈ 890 px). The grey tips shrink to "…" first, and below that the options scroll sideways, so a tool never forces the window wider.

## Files
| File | Change |
|---|---|
| `src/fonts.rs` (new) | Registering our fonts (fontconfig), the default font, finding missing fonts in a note. Tests. |
| `data/fonts/` (new) | Noto Sans + Noto Serif (regular, bold, italic, bold italic; 4.4 MB) and `OFL.txt` (their licence: free to bundle). |
| `src/tools.rs` | Shapes and Text tools and their options; shape gallery; tips shrink; options scroll when narrow. Tests. |
| `src/canvas/input.rs`, `src/canvas/mod.rs` | Input method for typing, turned on and off as the engine asks. |
| `src/imexport.rs` | Paste text. |
| `src/document.rs` | Missing-font warning when opening a note. |
| `src/main.rs` | Registers the fonts at startup; new modules. Ctrl+5 / Ctrl+6 come from the tool list. |
| `src/shapes_text.rs` (new) | End-to-end tests for shapes and text. |
| `data/icons/…` | Shape, style, fill, bold and italic icons (copied from Rnote). |
| `Cargo.toml` | `pangocairo` (already used by the engine, nothing new downloaded). |

No engine changes in this phase.

## Review findings and fixes
| # | Finding | Fix |
|---|---|---|
| 1 | The Shapes options were about 1013 px wide and Text about 892 px, forcing a wide window and making it jump when switching tools. | Shapes moved into a gallery button. Tips shrink with "…". Options scroll sideways as a last resort. The bar's minimum width went from 633+ to 142 px. |
| 2 | After picking a font, the next letters went to the font list instead of the text box. | Focus goes back to the canvas after a font pick and after Bold/Italic. |
| 3 | Planned Ctrl+B / Ctrl+I for bold/italic: Ctrl+I already means *Import*. | Buttons only for now. Shortcuts become customizable in M6. |
| 4 | Clippy: one needless closure. | Fixed. |

## Tests
```bash
cargo test     # 24 tests
cargo clippy   # 0 warnings in our code
```
New tests:
- `text_layout_is_stable`: a test sentence in Noto Sans 16 is exactly 775 × 23 px, or 69 px tall when wrapped at 300 px. DejaVu Sans, a typical fallback, would be 824 px wide, so a wrong font fails this test.
- `bundled_fonts_are_found`, `missing_fonts_are_reported_once_and_generic_names_are_not`.
- `rectangle_tool_draws_a_rectangle`: drag from corner to corner gives one rectangle at the right place.
- `typing_makes_a_text_box_in_our_font`: click, type "Find the speed", and the text box has that text, Noto Sans, size 16.
- `pasted_text_becomes_a_text_box`.
- `new_tools_apply_their_starting_settings`: the real tool bar on a real canvas. The engine starts with the shown shape, style, color, width, font and size.

## Limits
- Notes made earlier in Rnote keep their font ("serif"). *Fixed in M7:* Vesper now always draws "serif" with the bundled Liberation Serif, which is what your notes were written with.
- If a computer also has a different *version* of Noto Sans installed, fontconfig may prefer that one. Both your Kubuntu machines have the same version (2020-12-25), so this doesn't matter there.
- Windows font registration comes in M7.

## Manual test
1. Ctrl+6, click on the page, type a sentence with an accent (é). Drag the box's right edge.
2. Select a word, press **B**; change size and color.
3. Ctrl+5: the gallery, rectangle, hold Ctrl → square; hand-drawn look; fill.
4. Graph axes, then write on them with the pen.
5. Copy text from a browser, Ctrl+V.
6. Save, open the note on the laptop: the text is in the same place.
