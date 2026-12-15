# U3 — Vesper's own note format (`.vspr`)

**Goal:** save notes in a format Vesper owns, so changing the engine can
never break them. Rnote notes can still be brought in with *Import Rnote
Note…*.

## Why
Until now notes were `.rnote` files: the engine's internal data, gzipped.
That format follows the engine's code. With the engine now Vesper's own
(U2), every change to it could have made old notes unreadable. A `.vspr`
file describes the note in Vesper's own words (`src/notefile/schema.rs`),
and one file (`src/notefile/convert.rs`) translates between that and the
engine. If the engine changes, only `convert.rs` changes; the files stay.

## What you see
- **Save** writes `.vspr` files ("Vesper notes (.vspr)"), new notes are
  suggested as `Untitled.vspr`.
- **Menu → Import Rnote Note…** (or opening a `.rnote` file, from the file
  manager or the sidebar) opens it as a **new, unsaved note** with the same
  name. A message says "Imported “X” from Rnote. Save it to keep it as a
  Vesper note." with a **Save…** button, which suggests `X.vspr` in the same
  folder. The `.rnote` file is never changed.
- **Sidebar:** lists `.vspr` notes, and `.rnote` notes that have no `.vspr`
  of the same name yet, marked "Rnote note: opens as a copy".
- **File managers** (Linux) know `.vspr` files as "Vesper note" and open
  them with Vesper, also without the ending. The Windows installer
  associates `.vspr`, and offers (unticked) to open `.rnote` files too.
- Earlier versions (U1), "changed on another computer" and export all work
  with `.vspr`.

## The format
A zip with `mimetype`, `note.json` and the pictures in `images/`. Full
description: [`docs/vspr-format.md`](../vspr-format.md). In short:
- `note.json` is readable JSON: page setup, then every item (pen stroke,
  shape, text box, PDF page, picture) with its layer and style.
- It has `"format": "vesper-note"` and `"version": 1`. A note from a newer
  Vesper is refused with a clear message instead of being half-read.
- Numbers are rounded to 3 decimals exactly where the engine already
  rounds, so saving and opening gives back the same note, bit for bit.
- Hitboxes and drawings are not saved; they are rebuilt on opening.

### Size and speed on your real notes
| Note | Items | `.rnote` | `.vspr` | Saving |
|---|---|---|---|---|
| Tutorial 1 Chem | 2,270 | 1.19 MB | 1.04 MB | 44 ms |
| New Document | 281 | 158 KB | 140 KB | 4 ms |
| Xmum Notes/Untitled (PDF) | 19 | 1.69 MB | 1.75 MB | 52 ms |

Saving and opening run in the background, so the window doesn't freeze.

## Files
| File | Change |
|---|---|
| `src/notefile/schema.rs` (new) | The `.vspr` types, field by field |
| `src/notefile/convert.rs` (new) | Engine snapshot ⇄ `.vspr` note |
| `src/notefile/mod.rs` (new) | Zip writing/reading, version check, `encode`/`decode` on a background thread, `import_rnote` |
| `src/notefile/tests.rs` (new) | 9 tests (+2 for real notes), see below |
| `src/document.rs` | Save/open use `.vspr`; `.rnote` goes to the new `import_rnote`; *Import Rnote Note…* dialog |
| `src/window.rs` | Menu item; `import_name` (the name an imported note will be saved as) used in the title |
| `src/canvas/mod.rs` | `load_snapshot` takes an optional file (none for an import) |
| `src/sidebar.rs`, `src/versions.rs`, `src/imexport.rs`, `src/settings.rs`, `src/highlighter.rs`, `src/testutil.rs` | `.vspr` instead of `.rnote` |
| `crates/vesper-engine/src/store/chrono_comp.rs` | `ChronoComponent::new` and `t()` public (drawing order) |
| `crates/vesper-engine/src/store/render_comp.rs`, `engine/mod.rs` | Bug fix, see review |
| `packaging/linux/io.github.yuhari278.Vesper.xml` (new), `.desktop`, `install.sh` | The `application/x-vesper-note` file type |
| `packaging/windows/vesper.iss` | `.vspr` association; optional `.rnote` |
| `Cargo.toml` | `zip` (deflate only), `image`, `slotmap` |
| `docs/vspr-format.md` (new) | The format, for people |

## Review
- **Found by the new pixel test: strokes could stay half-drawn after
  opening a note.** The engine draws strokes in the background. Opening a
  note started drawings for the file's view; the window then gave its real
  size, but strokes still being drawn were skipped, and when their drawing
  arrived it only covered the old view. Part of a line of writing stayed
  missing until you scrolled. This was an engine bug (Rnote has it too); it
  showed with `.vspr` because the saved view no longer carries the old
  window's size. Fix: when a stroke's drawing arrives, the engine checks it
  against the *current* view and draws again if needed (and also when a
  drawing is thrown away because the zoom changed meanwhile).
- `cargo clippy` on all three crates: no warnings. `cargo fmt` applied.
- No `.rnote` writing is left in the app; the engine's Rnote reader is kept
  only for importing.

## Tests
- `cargo test -p vesper`: 48 passed (2 ignored, for real notes).
  `cargo test -p vesper-engine -p vesper-compose`: 7 passed.
- New tests:
  - saving and opening keeps everything (every kind of item and style),
  - **a saved and opened note looks exactly the same** (drawn offscreen,
    compared pixel for pixel),
  - the zip layout (`mimetype` first and at byte 38, entry names),
  - the JSON of a stroke stays the same (guards the format),
  - a newer note is refused clearly, other files are refused, a missing
    picture is reported,
  - Rnote notes import completely,
  - an Rnote note opens as a new unsaved note and the `.rnote` is untouched,
  - the sidebar lists `.vspr`, and `.rnote` only without a `.vspr` twin.
- On copies of your 3 real notes (`VESPER_CHECK_RNOTE=<folder> cargo test
  -p vesper real_rnote -- --ignored`): everything converts with nothing
  lost, and every note looks pixel-for-pixel the same after `.rnote` →
  `.vspr` → open. Your real notes were only read, never written.
- `gio info` recognises a `.vspr` as `application/x-vesper-note`, both by
  name and by the bytes inside.

## How to test by hand
1. Open a `.rnote` note: it opens with its name and "modified"; the title
   says e.g. "Tutorial 1 Chem – Vesper".
2. Press **Save…** in the message: `Tutorial 1 Chem.vspr` is suggested next
   to the original. Save, close, reopen it from the sidebar: same note.
3. Draw, save, reopen: it is all there.
4. Rename a `.vspr` to `.zip` and open it with an archive tool: you see
   `note.json` and the pictures.

## Not done / later
- **Rnote can't open `.vspr` files.** Vesper only imports Rnote notes, it
  doesn't export them (the user chose this: "completely drop rnote").
- Windows file association is written but untested (no Windows machine).
- The sidebar keeps showing a `.rnote` until a `.vspr` of the same name is
  saved next to it; it doesn't delete or hide Rnote files otherwise.
