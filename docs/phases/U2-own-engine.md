# U2 — Vesper's own engine

**Goal:** stop treating the engine as "Rnote's engine plus our patches". It
is Vesper's own code now: renamed, trimmed to what Vesper uses, and changed
freely from here on.

## Why
Rnote's engine isn't made to be used by other apps: its code and file
format can change between Rnote versions. Vesper had already frozen a copy
(Rnote v0.14.2) in `crates/`, so Rnote's updates never reached it anyway.
Owning it officially means:
- no more "keep our patches small so we can merge Rnote's next version";
- parts Vesper never uses can go (less to build, less to break);
- with U3 (own `.vspr` file format), changing the engine can't break notes.

Writing a new engine from scratch was looked at and **not** done: the
engine is about 28,000 lines (stroke smoothing, pressure, drawing,
selection, undo, PDF import, export, text) against about 7,000 for the rest
of Vesper. A rewrite would take months and bring back bugs Rnote already
fixed. Parts can still be replaced one by one if they ever get in the way.

## What changed

| | Before | After |
|---|---|---|
| Crates | `crates/rnote-engine`, `crates/rnote-compose` (version 0.14.2) | `crates/vesper-engine`, `crates/vesper-compose` (version 0.1.0) |
| In code | `rnote_engine::…`, `rnote_compose::…` | `vesper_engine::…`, `vesper_compose::…` |
| Change log | `crates/UPSTREAM.md` ("our patches") | `crates/ENGINE.md` (origin, licence, all changes) |
| Pen sounds | Sound player + `rodio` audio library + 21 MB of sound files (never used by Vesper) | Removed. No ALSA library needed to build on Linux any more |
| Xournal++ | `.xopp` import and export (never offered in Vesper) | Removed, with the `roxmltree` XML library |
| Command line | `clap` options for Rnote's command-line tool | Removed |
| Build files | Rnote's meson files | Removed (Vesper builds with `cargo`) |
| Rnote's 4 text fonts (Grape Nuts, OpenDyslexic, TT2020, Virgil) | In the engine's `data/` folder, not loaded by Vesper | Moved to `data/fonts`, so text from Rnote notes that uses them looks right |

The engine went from about 30,600 to 28,450 lines; the repository's
`crates/` folder from about 23 MB to 1.4 MB.

The licence stays GPL-3.0-or-later, and the Rnote authors stay listed as
authors in `Cargo.toml` (required, and fair).

### Files
| File | Change |
|---|---|
| `Cargo.toml` | Engine crates renamed; `clap`, `rodio`, `roxmltree` removed; `zip` added for U3 |
| `crates/ENGINE.md` (was `UPSTREAM.md`) | Rewritten: origin, licence, policy, full change list |
| `crates/vesper-engine/src/engine/mod.rs`, `engine/config.rs` | No sound player; `install_config(config)` no longer takes a data folder |
| `crates/vesper-engine/src/pens/brush.rs`, `pens/typewriter/` | Sound calls removed |
| `crates/vesper-engine/src/engine/{snapshot,export,import}.rs`, `strokes/stroke.rs`, `utils.rs`, `fileformats/` | Xournal++ code removed |
| `crates/vesper-engine/src/fileformats/rnoteformat/mod.rs` | `.rnote` files written by tests still say Rnote 0.14.2 |
| `crates/vesper-engine/src/image.rs`, `strokes/textstroke.rs` | Two clean-ups newer clippy asks for |
| `src/main.rs`, `src/canvas/mod.rs`, tests | `engine_data_dir()` removed; `install_config` calls updated |
| `packaging/linux/install.sh`, `packaging/windows/build.sh` | No engine data folder to copy |
| `docs/BUILDING.md` | `libasound2-dev` no longer needed |

## Review
- `cargo build`: no warnings except the unused `zip` (used in U3).
- `cargo clippy` on all three crates, including the engine: no warnings
  (the engine had 2 from newer clippy rules; fixed).
- Unused imports left by the removed code were cleaned up with `cargo fix`.

## Tests
- `cargo test -p vesper`: 39 passed. `cargo test -p vesper-engine -p vesper-compose`: 7 passed.
- The app starts and looks the same as before.

## Not changed on purpose
- The engine's other pens and tools (laser pointer, etc.) stay: removing
  them reaches deep into the pen code for little gain.
- The engine can still read `.rnote` files: needed for *Import Rnote Note*
  (U3).
