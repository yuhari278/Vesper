# U8 — Quick wins: underline, more tools, a better lasso

The quick wins from the [comparison with other note apps](../research/note-apps-comparison.md).

## 1. Underline and strike-through PDF text
- The **highlighter** has three modes at the start of its options:
  **Highlight**, **Underline**, **Strike-through**.
- Underline and strike-through snap to PDF text like highlights: drag
  along the words, and when you lift the pen they become a neat thin line
  under the letters, or through the middle of the small letters. Across
  several lines it works like selecting text.
- They're **solid lines in their own colours** (red, blue, black, green,
  or a custom colour), remembered apart from the highlight colours. They
  sit on top like ink, not blended like highlights.
- The line is as thick as the text needs (about 1/16 of the letter
  height). While drawing you see a thin line in the chosen colour.
- **Alt** keeps it as drawn; away from text it stays as drawn too.
- One **Ctrl+Z** removes it.
- The mode and colours are remembered like your other tool choices.

## 2. More tools: vertical space and laser pointer
- A new **More tools** button after Text. Its options choose the tool;
  the button shows the one you picked.
- **Vertical space** (**Ctrl+7**): drag down to make room between lines.
  Everything below where you start moves down; drag up to close the gap.
- **Laser pointer** (**Ctrl+8**): a red trail that fades after a second,
  for showing things (screen sharing, presenting). It adds nothing to
  the note.
- Both shortcuts can be changed in Preferences → Shortcuts.
- Both tools were already in the engine (from Rnote); only the buttons
  were missing.

## 3. A better lasso
- The lasso now picks a stroke when the corners of its pieces are inside
  the lasso. Before, the engine used a heavy shape-against-shape test.
- That test was undefined for a lasso that crosses itself, and for
  perfectly flat lines. It printed the "invalid ring" and "no winding
  order" warnings you saw, and could pick or miss strokes wrongly.
- It is also much faster when you lasso a lot of writing.

## 4. After your first try
- **The page stays in the middle.** With pages, a page narrower than the
  window is always centred sideways: after maximising, resizing, zooming
  out or switching tabs. Zoomed in wider than the window, you scroll
  sideways as before. The infinite canvas isn't affected.
- **Snap to PDF text, your choice** (Preferences → Highlighter → Snap to
  PDF text):
  - *Automatically* (as before): over text it snaps; hold Alt to draw
    freely.
  - *Only while holding Shift*: free unless you hold Shift. Shift also
    draws it straight, so a held-Shift highlight is a straight line that
    snaps onto the text when you lift the pen.
  - Works the same for underline and strike-through. The tips in the
    highlighter bar follow the setting.
- **Laser trails fade on their own.** Each trail fades one second after
  you lift the pen. Before, all trails shared one fade, and drawing a new
  one brought the fading ones back (Rnote does that on purpose; you
  didn't want it).

## 5. Preferences: shorter names, no leftover text
- Shorter choices so they fit: **Pen pointer** is Small dot, Crosshair,
  Pen dot, Hidden or Arrow. **Snap to PDF text** is Automatic or With
  Shift. The line under each explains them.
- **Bits of old text stayed on screen** while scrolling Preferences with a
  dropdown open. That was GTK's newer default renderer (Vulkan) on your
  Wayland desktop with NVIDIA's driver (620.73, RTX 3060 Ti): with
  `GSK_RENDERER=gl` it was gone.
- **Preferences → Graphics → Renderer** (applies at the next start):
  - *Automatic* (default): OpenGL when NVIDIA's own driver is loaded,
    otherwise GTK's choice (Vulkan on most Linux desktops).
  - *OpenGL*, *Vulkan*: always that one.
  - *Software*: drawn by the processor, without the graphics card (slow;
    for driver trouble).
  - Starting Vesper with `GSK_RENDERER=…` set still wins.
- **What OpenGL gives up against Vulkan here: practically nothing.** In
  GTK 4.24 both are the same renderer with a different way of talking to
  the graphics card. Vesper's strokes and PDF pages are drawn into
  pictures by the engine, and both renderers put those on screen equally
  fast. Newer GTK features (e.g. HDR) tend to come to Vulkan first;
  Vesper doesn't use them.
- Code: `settings.rs` (`Renderer`, `gsk_name`, test
  `the_renderer_choice_becomes_gsk_renderer`), `main.rs` (sets
  `GSK_RENDERER` before GTK starts), `preferences.rs` (Graphics group).
  Checked by starting Vesper with each choice (`GSK_DEBUG=renderer`).

## Code
- `src/tools.rs`:
  - `Tool::More`, `Extra` (vertical space, laser), `more_options`.
  - `text_mark_choice` (mode + line colours); the highlighter's colours
    and width apply only while highlighting.
  - `Toolbar::extras`.
- `src/window.rs`: `win.tool::verticalspace` / `win.tool::laser` choose
  them behind More tools; tooltips with shortcuts.
- `src/shortcuts.rs`: Ctrl+7, Ctrl+8.
- `data/icons/…`: four new icons (vertical space, laser, underline,
  strike-through), drawn for Vesper.
- Engine (listed in `crates/ENGINE.md`): `lasso_holds`, `TextMark`,
  `text_mark_bar`.

## Checked
- `cargo clippy --all-targets`: no warnings. `cargo test`: 70 app + 13
  engine tests pass. New:
  - `underline_and_strike_through_snap_to_the_text_as_ink` (real PDF):
    one thin line each, at the right height, over the right letters, in
    the chosen colour, not a highlight; the drawn strokes are gone; one
    undo removes one.
  - `more_tools_and_underlining`: remembered mode, colours and extra
    tool; switching back to Highlight restores its colour and width; the
    More tools icon follows the choice.
  - `vertical_space_moves_the_writing_below_and_the_laser_leaves_nothing`
  - `with_the_shift_setting_only_shift_snaps`
  - `each_trail_fades_on_its_own` (engine)
  - `pages_narrower_than_the_view_stay_in_its_middle` (engine)
  - `the_lasso_holds_boxes_inside_it`,
    `a_lasso_that_crosses_itself_still_works` (a figure 8).
- Looked at on screen (a copy of your Calculus note, in a test home):
  the highlighter bar in Underline mode, and More tools with the laser.

## Try with your pen
- On a PDF: underline a few words, strike through a line, across two
  lines; Ctrl+Z.
- Vertical space: open a gap between two lines of writing, then close it.
- Laser: point at something.
- Lasso a lot of writing, and a lasso that crosses itself: no warnings
  in the terminal.

## Later (ideas)
- Vertical space: Rnote's options to stop at the page edges.
- Underline as a wavy line ("check this").
