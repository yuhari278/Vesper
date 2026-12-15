# M0 — Project setup

**Status:** ✅ Done (2026-12-15)

## Goal
Create an empty Rust project that can use Rnote's drawing engine and compile on Linux.

## What was done
1. **Installed system libraries** (Ubuntu 26.10). The engine and GTK need their C headers:
   ```bash
   sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev \
       libasound2-dev libpoppler-glib-dev libxml2-dev
   ```
   Versions installed: GTK 4.24.1, libadwaita 1.10.0, libxml2 2.15.4.
   - `libxml2-dev` turned up missing during the first build. `librsvg`, which the engine uses to draw SVG, needs it.
   - `libpoppler-glib-dev` isn't used yet. It's for M4b (reading PDF text for the highlighter).
2. **Created a git repository** (`git init`, branch `master`). Nothing is committed yet.
3. **Vendored (copied) Rnote's engine.** `crates/vesper-engine` and `crates/vesper-compose` come from Rnote **v0.14.2**, the latest release. They're copies rather than downloads, so we can change them, which the OneNote highlighter in M4b requires.
4. **Created a cargo workspace**, so one project builds our app and the two engine crates together.

## Files added
| File | What it is |
|---|---|
| `Cargo.toml` | The workspace and our `vesper` package. Engine dependency versions are copied from Rnote's own `Cargo.toml`, so the engine builds with exactly the library versions it was tested with. |
| `crates/vesper-engine/`, `crates/vesper-compose/` | The vendored engine (GPL-3.0). Its `meson.build` files were removed because we build with plain `cargo`. |
| `crates/ENGINE.md` | Records which Rnote version we copied and **every change we make to it**, so upgrading later is a planned merge rather than a surprise. |
| `LICENSE` | GPL-3.0, required because the engine is GPL. |
| `.gitignore` | Ignores `target/`, the build output folder. |

## Key concepts (for learning)
- **Crate**: a Rust package. **Workspace**: several crates built together.
- **`workspace = true`**: a crate takes a dependency's version from the workspace `Cargo.toml`. That's why our root file lists ~80 libraries, most used only by the engine.
- The engine's own version must stay **`0.14.2`**, because it writes that number into `.rnote` files.

## Review findings (done after M2)
- **Removed 14 unused workspace dependencies** that were copied from Rnote but only used by Rnote's own UI or CLI (e.g. `gettext-rs`, `smol`, `indicatif`). They caused 14 build warnings.
- **Removed `anyhow` and `futures` from Vesper's own dependencies**, which our code never used.

## How to build
```bash
cargo build      # compile
cargo run        # compile and start Vesper
```
