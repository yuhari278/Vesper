# M6 — Your customizations

**Status:** ✅ Done and self-tested (2026-12-16). Not yet tried by hand: see *Manual test*. Touch features are untested (no touch screen here).

## Goal
Make Vesper yours: it remembers how you left the tools, the pen can be tuned like Rnote's brush settings, and look, touch, autosave and keyboard shortcuts are set in a Preferences window.

## What you get
| Feature | How |
|---|---|
| **Vesper remembers your tools** | The tool you used last, and every tool's color (also custom colors), width and style, shape, fill, font and text size. Saved the moment you change them. |
| **Pen settings** (⚙ next to the pen's widths) | *Pen type*: Ballpoint (even ink) or Pencil (grainy dots, with *Pencil grain*). *Pressure*: Normal, Light touch, Very light touch, Firm, Very firm, or Off (always the same width). *Smoothing*: Steady (default), Smooth curves, or None (exactly as drawn; also used by the highlighter). |
| **Preferences** (menu → Preferences, Ctrl+,) | **Look**: like the system, light or dark. **Touch screen**: "Draw with your finger" (off: one finger scrolls, two fingers zoom and scroll). **Saving**: autosave on/off and how often (5–600 s). |
| **Your own shortcuts** (Preferences → Shortcuts) | Click a shortcut, press the new keys. Backspace removes it, Escape cancels, "Use Default" restores it. If another action had those keys, it loses them (a message says which). "Reset All Shortcuts". Tooltips show your current shortcuts. |
| New shortcut actions | **Bold text: Ctrl+B**. Italic text has no default (Ctrl+I is Import), but you can give it one. |
| Touch screen | Two fingers now also *move* the page while zooming; one finger scrolls (before, one finger did nothing). |

## How it works
- **Choices** (`tools::Choices`) is a small list of texts like `"pen.color" = "#e01c24ff"`, kept in `settings.json` under `"tools"`. Every tool bar widget gets a key: it starts with the remembered value, applies it to the engine at once, and stores a change. Setting up the tool bar never writes the file; only a real change does.
- Colors are remembered as `#rrggbbaa`. A remembered color that equals a palette color selects that swatch; otherwise it becomes the custom color.
- The pen is the engine's brush in one of two styles: *solid* (ballpoint) or *textured* (pencil). Color, width and pressure are set on both, so switching pen type keeps your color and width. The highlighter is the same brush in *marker* style, so the pen type is applied when you pick the pen, not while the highlighter is active.
- **Shortcuts** (`shortcuts.rs`): one list of all actions with default keys. Your changes are stored only where they differ from the defaults, so future default changes still reach you.
- **Autosave** is now a restartable timer that reads its settings, so changes apply at once.
- **Touch**: when "Draw with your finger" is on, touch events go to the engine like a pen (Down/Up); otherwise they're left to the touch gestures.
- Older settings files (without the new fields) get the defaults: autosave on, every 30 s, system look.

## Files
| File | Change |
|---|---|
| `src/tools.rs` | `Choices` (remembered choices). All widgets remember their value. Pen settings popover. `toggle_text_attribute`, `BOLD`, `ITALIC` for shortcuts. Tests. |
| `src/preferences.rs` (new) | Preferences window: look, touch, saving, shortcuts with key capture. |
| `src/shortcuts.rs` (new) | All shortcuts, defaults, your changes, applying them, tooltip labels. Tests. |
| `src/settings.rs` | New fields: `tools`, `theme`, `touch_draws`, `autosave`, `autosave_secs`, `shortcuts`. Default values for old files. Test. |
| `src/window.rs` | Creates the `Choices`; Preferences menu item; bold/italic/preferences actions; `apply_shortcuts` (incl. tooltips); restartable `start_autosave`; applies look and touch at start. |
| `src/main.rs` | Shortcuts moved to `shortcuts.rs`. Debug screenshot: `VESPER_SCREENSHOT_ACTION`, and it now captures open dialogs. |
| `src/canvas/input.rs`, `src/canvas/mod.rs` | Finger drawing (optional); one-finger scrolling; two-finger zoom also scrolls. |
| `src/document.rs` | Fixed autosave interval constant removed. |
| `data/icons/…` | Ballpoint, pencil and settings icons (from Rnote). |

No engine changes in this phase.

## Review findings and fixes
| # | Finding | Fix |
|---|---|---|
| 1 | Starting up would have written the settings file a dozen times (every widget "choosing" its first value). | Widgets store only real changes; a test checks that start-up saves nothing. |
| 2 | Tool tooltips had the shortcut written in ("Pen (Ctrl+1)"), which would be wrong after changing it. | Tooltips are built from the current shortcuts and refreshed when they change. |
| 3 | A plain letter as shortcut would stop you typing that letter in text boxes. | Shortcuts need Ctrl, Alt or Super, or an F key. |
| 4 | Two-finger zooming didn't move the page with the fingers. | The page now follows the fingers' center. |
| 5 | Clippy: a complex type. | Named it (`OnChange`). |

## Tests
```bash
cargo test     # 30 tests
cargo clippy   # 0 warnings in our code
```
New tests:
- `choices_are_restored_and_remembered`: a tool bar built from remembered choices (highlighter active, red pencil, width 4, pressure off, no smoothing, grain 12, custom highlighter color, split eraser, filled ellipse, Noto Serif 20) sets all of them in the engine without saving. Choosing the pen then uses the pencil and saves once.
- `colors_survive_the_settings_file`: every palette color survives `#rrggbbaa`.
- `old_settings_files_get_the_new_defaults`.
- `every_shortcut_is_in_a_group_and_defaults_are_unique`, `changing_a_shortcut_takes_its_keys_from_others` (Ctrl+I to Italic takes it from Import; going back to defaults stores nothing).
- `plain_letters_are_no_shortcuts`.
- Existing tests updated: the default pen is ballpoint, steady smoothing, normal pressure.

Screenshots (pen tool bar with ⚙, Preferences, Shortcuts) were checked by eye.

## Limits
- Touch drawing and the touch gestures are untested on a real touch screen.
- With "Draw with your finger" on, two fingers draw too (like Rnote); use the pen's scroll or the mouse wheel to move around.
- Settings are per computer; they don't travel with notes.

## Manual test
1. Pick the highlighter, a custom color, width 3; close Vesper; open it again → the same.
2. ⚙ → Pencil, Pencil grain 15, write. Pressure: Light touch, write softly.
3. Preferences → Dark; Shortcuts → Italic text → press Ctrl+Shift+I.
4. Autosave every 5 s: change a saved note, wait, the "•" disappears.
5. On a touch screen: one finger scrolls, two fingers zoom; turn on "Draw with your finger".
