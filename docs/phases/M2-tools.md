# M2 — Tool bar (pen, highlighter, eraser, select)

**Status:** ✅ Done, tested by the user (2026-12-15)

## Goal
A OneNote-style "Draw" tool bar: pick a tool, then its color, width or style.

## What you get
| Tool | Shortcut | Options |
|---|---|---|
| Pen | Ctrl+1 | 8 colors + custom color, 4 widths (starts black, 2 px) |
| Highlighter | Ctrl+2 | 5 OneNote colors (yellow, green, turquoise, pink, orange) + custom color, 4 widths (starts yellow, 14 px) |
| Eraser | Ctrl+3 | Erase whole strokes / only where you touch; 4 sizes |
| Select | Ctrl+4 | Lasso, rectangle, single stroke, crossed-by-line; **Recolor** the selection; Delete removes it |

The pen and highlighter remember their colors and widths separately.

## How it works
- The engine has one shared settings object, `EngineConfigShared`. The canvas owns it (`canvas.engine_config()`), the tool bar **writes** to it, and the engine **reads** it every time a stroke starts. That's why changing a color needs no extra call.
- Pen and highlighter are the same engine tool (`PenStyle::Brush`) with different styles: `BrushStyle::Solid` versus `BrushStyle::Marker`. Each style has its own options (`solid_options` / `marker_options`), which is how they keep separate colors.
- Selecting a tool calls `engine.change_pen_style(...)`.

## Files
| File | Change |
|---|---|
| `src/tools.rs` (new) | The tool bar. Color and width **presets are the constants at the top** of the file, so you can edit them freely. Reusable helpers: `choice_group` (icon buttons, one active), `color_palette`, `width_presets`, `dot` (draws a color circle). |
| `src/canvas/mod.rs` (edited) | Keeps the shared `EngineConfigShared` and passes it to the engine. `connect_ui_update` now accepts several listeners (window and tool bar). |
| `src/window.rs` (edited) | Adds the tool bar under the header, plus a `win.tool` action used by Ctrl+1…4. |
| `src/main.rs` (edited) | Ctrl+1…4 shortcuts, `data_dir()`, and adds `data/icons` to the icon search path. |
| `data/icons/hicolor/scalable/actions/*.svg` (new) | 12 tool icons copied from Rnote (GPL-3.0). |

## Review findings and fixes
| # | Finding | Fix |
|---|---|---|
| 1 | **Bug:** the Select tool showed **Lasso** highlighted, but the engine used its default **Rectangle**. A new toggle group already has its first button active, so "selecting" it again sent no change event. The eraser was only correct by luck: its default happened to match the first button. | New helper `choice_group` always applies the starting value to the engine. A **regression test** (`widgets_apply_their_starting_value`) checks this for every widget type. |
| 2 | **Bug:** in Select's **Recolor** palette, the first color (black) couldn't be applied, because it was a "selected" toggle and clicking it again did nothing. | Recolor now uses plain buttons, so every click applies. |
| 3 | After picking a custom color, a palette color stayed highlighted, and clicking it didn't switch back. | Picking a custom color now un-highlights the swatches. Clicking any swatch applies it again. |
| 4 | Starting values were set in three different places, which could drift apart. | Each widget now applies its own starting value: first color, second width, first style. |
| 5 | An unneeded `reinstall_pen_current_style` call on every tool switch. | Removed. `change_pen_style` is enough because the brush reads its style at every stroke. |
| 6 | The custom-color button always started black, even for the highlighter. | It starts with the palette's first color. |

## Tests
```bash
cargo test     # widgets_apply_their_starting_value (needs a desktop session)
cargo clippy   # 0 warnings in our code
```

## Manual test
1. Write with the pen, change its color and width.
2. Switch to the highlighter and highlight your writing.
3. Lasso a few strokes: move, resize, recolor, then press Delete.
4. Try both eraser modes, and the pen's eraser end.
5. Try Ctrl+1…4.

## Known limitations (planned)
- The highlighter still draws **on top of** ink, and overlaps get darker. Fixed in **M4b**.
- Tool and color choices reset when the app restarts. Settings persistence comes in M6.
