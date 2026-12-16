# U4 — .deb release, straight lines, ink replay, themes

**Goal:** publish a first installable release, then three things to make
writing nicer: Shift for straight lines, OneNote-style ink replay, and
theming.

## 1. Release v0.1.0 (.deb)
- `packaging/linux/build-deb.sh` builds `dist/vesper_0.1.0_amd64.deb`:
  the same layout as `install.sh`, under `/usr`. Its dependencies are
  worked out from the libraries the program uses (`dpkg-shlibdeps`).
  Ubuntu updates the app menu, icon and `.vspr` file type by itself.
- Published as a **pre-release**:
  https://github.com/yuhari278/Vesper/releases/tag/v0.1.0 (the U2 + U3
  state, built from a clean copy of the pushed commit).
- Needs Ubuntu/Kubuntu **26.04 or newer** (glibc 2.43, libadwaita 1.7).
  Install: `sudo apt install ./vesper_0.1.0_amd64.deb`.

## 2. Shift for straight lines
Hold **Shift** while writing with the pen or highlighter: the stroke
becomes a straight line from where the pen went down to the tip, following
the pen until you lift it.
- **Snaps** to level, upright, 45° and every other multiple of 15° when
  within 3°; otherwise any angle.
- Width: the firmest pressure of the stroke, along the whole line (so it
  doesn't thin out where the pen touches down or lifts).
- Pressing Shift part-way through a stroke straightens it from its start.
- Highlighter + Shift: still snaps to PDF text afterwards (Alt keeps it
  free).
- The pen and highlighter bars say "Hold Shift for a straight line".

## 3. Ink replay
**Menu → Ink Replay** (or **Ctrl+Shift+R**) plays back how the note was
written. A bar at the bottom has play/pause, a slider to jump anywhere, the
time, the speed (1×–16×) and ✕ to end it.
- Strokes come in the order they were written. Each pen stroke is drawn
  out along its path at an even pace (about 500 note pixels per second at
  1×, between 0.05 and 2 seconds per stroke). Notes don't store how fast
  you wrote, so it's an even pace, not your real speed. Shapes and text
  boxes appear whole. PDF pages and pictures are always visible.
- Works on every note, including imported Rnote notes.
- Only the screen changes. While it runs the pen does nothing (scrolling
  and zooming still work). Any change to the note (undo, paste…) or opening
  another note ends it.
- Your *Tutorial 1 Chem* (2,270 strokes) takes about 7 minutes at 1×, or
  about 25 seconds at 16×.

## 4. Theming (Preferences → Look)
| Setting | What it does |
|---|---|
| Style | Like the system / Light / Dark (as before) |
| **Accent colour** | The colour of buttons, selections and switches: like the system, one of GNOME's 9 accent colours, or any colour (the last button) |
| **Theme file** | Colours for the whole app from a CSS file. Comes with **Nord**, **Sepia** and **Solarized** (each with a light and a dark version). The folder button opens *your* themes folder (`~/.config/vesper/themes`) and puts a commented example, `my-theme.css`, there. Your file is **reloaded every time you save it**, so you can edit it and watch the app change. New files show up the next time you open Preferences |
| **Dark pages** | Off / On / When the app is dark. Notes are shown dark on screen: white paper → dark grey, black ink → light, and colours keep their hue (a red pen stays red). Saved notes, exports and printing keep the real colours |

A theme file is GTK CSS; the easy way is to change libadwaita's colour
variables (`--window-bg-color`, `--accent-bg-color`, …), like the bundled
themes do. An accent you pick wins over the theme file's.

## Files
| File | Change |
|---|---|
| `packaging/linux/build-deb.sh` (new) | Builds the .deb |
| `crates/vesper-engine/src/pens/brush.rs` | Shift straight lines; one shared `finish_stroke` |
| `crates/vesper-engine/src/replay.rs` (new), `engine/mod.rs`, `engine/rendering.rs`, `store/render_comp.rs` | Replay view: hide later strokes, draw the current one cut short |
| `src/replay.rs` (new) | The replay timeline and bar |
| `src/theme.rs` (new) | Style, accent, theme files (with live reload), dark pages filter |
| `data/themes/{nord,sepia,solarized}.css` (new) | Bundled themes |
| `src/preferences.rs` | Accent swatches, theme file, dark pages |
| `src/settings.rs` | `accent`, `theme_file`, `dark_pages` |
| `src/canvas/` | Dark pages filter when drawing; pen and keys paused during replay; replay ends when another note opens |
| `src/window.rs`, `src/shortcuts.rs` | Menu item, Ctrl+Shift+R, replay bar, dark pages follow the style |
| `src/tools.rs` | "Hold Shift" hints |
| `src/testutil.rs` | Offscreen `render()` shared by tests |
| `packaging/linux/install.sh`, `packaging/windows/build.sh` | Copy `data/themes` too |

## Review
- The `.deb` was first built while the engine was being edited, so it could
  have mixed in unfinished code. It was rebuilt from a clean copy of the
  pushed commit before releasing. The script now also follows
  `CARGO_TARGET_DIR`.
- An accent colour is parsed and written back by GTK before it goes into
  the CSS, so a typo or anything that isn't a colour can't break the style.
- A theme file with errors is still loaded where it can be; the errors go
  to the log (`theme file, <line>: …`).
- The dark pages colour matrix was checked on a real GPU render, because
  GTK's matrix orientation is easy to get backwards.
- `cargo clippy` on all three crates: no warnings.

## Tests
- `cargo test -p vesper`: 57 passed (2 ignored, for real notes);
  engine: 9 passed.
- New tests:
  - Shift: snapping near 15° steps, free in between, a wobbly Shift stroke
    becomes one straight level piece, each stroke is one undo step.
  - Replay: order and even pace, how much of a stroke shows half way,
    pauses between strokes; drawn offscreen: nothing at the start, part of
    the line half way, everything at the end; it changes nothing in the
    note and ends on undo or when another note opens; an empty note has
    nothing to replay.
  - Themes: accent CSS (and refusing non-colours), theme titles, the themes
    folder example, your themes replacing bundled ones, and dark pages on
    the GPU (white → dark grey, black → light, red stays red, blue stays
    blue, see-through stays see-through).
- Seen offscreen on a copy of your *New Document*: replay part-way, light
  and with dark pages.

## Not tested yet: please try
The display was asleep, so the window itself couldn't be looked at:
1. Hold **Shift** and draw with the pen: the line should follow the tip
   and click onto level/upright/45°.
2. **Ctrl+Shift+R** on a note: watch it replay; drag the slider, change
   the speed, ✕ to end.
3. **Preferences → Look**: pick an accent swatch, the Nord theme, dark
   pages. Open the themes folder, edit `my-theme.css` (remove the comment
   marks around `--accent-bg-color`), save, and the app should change at once.

## Later (ideas)
- Record your real writing speed in new strokes, so replay can use it.
- Replay only a selection.
- A "Dark pages" toggle button in the header bar.
