# M7 — Windows build, installers, and text that lines up

**Status:** ✅ Linux part done and tested (2026-12-16). ⚠️ The Windows part is written but **not yet run on Windows**: there is no Windows PC here. See *Windows test*.

## Goal
Install Vesper like a normal app on Linux and Windows, and make Rnote notes' text line up with the handwriting on every computer.

## What you get
| Feature | How |
|---|---|
| **Rnote notes line up** | Your "Tutorial 1 Chem" note: answers overlapped the questions in Vesper, *and in Rnote itself on this desktop*. Its text boxes ask for just "serif". The note was written where that meant **Liberation Serif**. Vesper now ships Liberation Serif and always uses it for "serif", so the note looks as written, everywhere. |
| Preferences → *Text in Rnote notes* | "“serif” means": Liberation Serif (default), DejaVu Serif (Rnote Flatpak), Noto Serif, or the computer's own font. For notes written elsewhere. Takes effect after restarting Vesper. |
| **Open notes from the file manager** | `vesper note.rnote` or a double-click opens that note (one window per file). |
| App icon | A page with a highlight and a pen (`data/icons/…/apps/io.github.yuhari278.Vesper.svg`, `packaging/windows/vesper.ico`). |
| Linux install | `packaging/linux/install.sh`: menu entry, icon, `vesper` command, for your user. `--remove` uninstalls. |
| Windows build | `packaging/windows/build.sh` (in MSYS2 UCRT64) gives a portable `dist/vesper/` folder. `packaging/windows/vesper.iss` (Inno Setup) makes an installer: per-user, Start menu, optional desktop shortcut, optional ".rnote opens in Vesper". |
| Windows details | No console window behind the app (release builds). Text uses fontconfig like on Linux, so the bundled fonts work and text measures the same. |
| Build guide | `docs/BUILDING.md`. |

## How the cause was found
1. Vesper showed the note shifted. Rendering it with "serif" as DejaVu Serif (what the Rnote Flatpak uses) was shifted too.
2. Rnote's own command line export (`rnote-cli export doc-pages`, run inside the Flatpak) showed **the same overlap**. So it isn't an Vesper bug: the note simply didn't match any font on this PC.
3. The page was rendered with each candidate font (temporary fontconfig file with a "serif → X" rule). With **Liberation Serif**, every highlight sits exactly on its words and every answer next to its question. With Noto Serif, DejaVu Serif, FreeSerif and IBM Plex Serif they don't.
4. Vesper's export with the new setting is pixel-for-pixel identical to that Liberation Serif render (pages 1–3 checked).

## How it works
- `fonts::pin_serif` gives fontconfig one extra rule at startup: "serif" → the chosen font, as a *strong* alias. It beats the computer's own preferences, but not a font a text box names itself (tested).
- The bundled font folder is registered first, so Liberation Serif is there even on computers without it (Windows).
- Windows: `main.rs` sets `PANGOCAIRO_BACKEND=fc` before anything starts, so Pango uses fontconfig instead of Windows' own font system (which can't see app-only fonts).
- The Windows folder follows MSYS2's layout (`bin/`, `lib/`, `share/`, `etc/`), because GTK finds its schemas, icons and picture loaders relative to its DLLs. The script copies only the DLLs the program and loaders need (via `ldd`) and rewrites the picture-loader list to relative paths so the folder can move.

## Files
| File | Change |
|---|---|
| `src/fonts.rs` | `pin_serif`, the serif choices; fontconfig on Windows too (registering the bundled fonts). Test. |
| `data/fonts/LiberationSerif-*.ttf`, `LiberationSerif-LICENSE.txt` (new) | Liberation Serif 2.1.5 (SIL OFL 1.1: free to bundle), 1.5 MB. |
| `src/settings.rs` | `rnote_serif` (default Liberation Serif). |
| `src/preferences.rs` | "Text in Rnote notes" choice. |
| `src/main.rs` | Pin serif at startup; Windows: fontconfig backend, no console; open files given to the app; app icon; debug screenshots of dialogs. |
| `src/window.rs` | `build` takes the file to open. |
| `data/icons/hicolor/scalable/apps/io.github.yuhari278.Vesper.svg` (new) | App icon. |
| `packaging/linux/install.sh`, `packaging/linux/io.github.yuhari278.Vesper.desktop` (new) | Linux install. |
| `packaging/windows/build.sh`, `vesper.iss`, `vesper.ico` (new) | Windows build and installer. |
| `docs/BUILDING.md` (new) | How to build and install. |
| `.gitignore` | `/dist`. |

No engine changes in this phase.

## Review findings and fixes
| # | Finding | Fix |
|---|---|---|
| 1 | The earlier diagnosis (M5: "DejaVu vs Noto") was incomplete: neither font matches your notes. | Checked against Rnote's own export and found Liberation Serif. Made "serif" fixed and configurable. |
| 2 | fontconfig crashed (segfault in the new test) when given "the current config" as null, unlike the font-folder call. | Pass `FcConfigGetCurrent()` explicitly; noted in the code. |
| 3 | The desktop file announced PDFs, but opening a PDF as a note would fail. | Only `.rnote` is announced. |
| 4 | Opening a file from the command line was ignored (the app didn't accept files). | The app now accepts files (`HANDLES_OPEN`). |
| 5 | The picture-loader list would point at the MSYS2 folder on the build PC. | Paths are made relative (both `C:/…` and `C:\\…` forms; tested). |

## Tests
```bash
cargo test     # 31 tests
cargo clippy   # 0 warnings in our code
```
- New: `rnote_serif_is_pinned`: "serif" gives Liberation Serif; "Noto Serif" still gives Noto Serif.
- Checked by hand here: your chem note's pages are identical to the Liberation Serif render; opening a note from the command line; `install.sh` into a scratch folder (release build, the installed program starts); app icon rendering; both shell scripts' syntax.

## Windows test (to do on a Windows PC)
1. Follow `docs/BUILDING.md` → Windows. Note any script error.
2. Start `dist\vesper\bin\vesper.exe`: icons visible? Write with the pen (pressure)? The side button erases?
3. Open "Tutorial 1 Chem.rnote": the text lines up like on Linux.
4. Text tool: Noto Sans in the font list; type é.
5. Compile `vesper.iss`, install, double-click a `.rnote` file.

## Limits
- Not yet built on Windows (see above). The Linux packages are a user install, not a `.deb`/Flatpak/AppImage.
- Changing "“serif” means" needs a restart.
- No code signing on Windows: SmartScreen will warn on first start ("More info → Run anyway").
