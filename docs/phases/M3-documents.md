# M3 — Documents (open/save, pages, notes folder)

**Status:** ✅ Done, tested by the user (2026-12-15)

## Goal
Notes that survive: save, open and create `.rnote` files, autosave, a notes-folder sidebar, and per-note page settings (pages or infinite canvas, size, background).

## What you get
| Feature | How |
|---|---|
| New / Open / Save / Save As | Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S, or the ☰ menu |
| Autosave | A note with a file is saved every **30 s** while it has changes, and also before opening another note or quitting. So it never asks. |
| Never-saved notes | Closing or replacing one asks **Save As… / Don't Save / Cancel**. |
| Unsaved marker | A **•** next to the note name. The folder is shown underneath. |
| Page settings (page icon) | Layout: *Pages, added as you write* / *Fixed number of pages* (with Add/Remove page) / *Infinite canvas*. Size: A4, A5, A3, US Letter, US Legal, Landscape. Background: plain, lines, grid, dots. Paper: white, cream, gray. **New notes reuse your last choice.** |
| Sidebar (F9) | **Recent** notes (max 10) and the `.rnote` files in your **notes folder** (folder button). The list updates by itself when files change. |
| Start-up | Reopens your last note. If that fails, you get a fresh note and a message saying why. |

Files are standard `.rnote` (Rnote 0.14 format), so Rnote can open them too.

## How it works
- **One shared `AppState`** (`window.rs`) holds the window, canvas, sidebar, settings and so on. Menus, timers and dialogs get it as `State = Rc<AppState>`. Most callbacks keep only a *weak* reference, so they never keep the window alive by accident.
- **Async file work** (`document.rs`): dialogs, reading/writing and (de)compressing run as `async` functions on the GTK main loop (`glib::spawn_future_local`), so the window never freezes.
  - The engine compresses on a background thread (`save_as_rnote_bytes`).
  - `gio::File::replace_contents` writes a temporary file and then renames it, so **a crash while saving never damages the old file**.
- **"Modified" tracking:** every engine change that touches the note sets `store_modified`. The canvas remembers it, and the title shows the •.
- **Settings** (`settings.rs`): plain JSON in `~/.config/vesper/settings.json` (Windows: `%LOCALAPPDATA%\vesper\`). Unknown or missing fields fall back to defaults, so old settings files keep working. Saving also uses temp-file-then-rename.
- **Page settings** (`pagesettings.rs`) edit the engine's `DocumentConfig`. Switching the layout must go through `engine.set_doc_layout` (it resizes the document); everything else is set directly. Then the document is resized and the background redrawn.

## Files
| File | Change |
|---|---|
| `src/document.rs` (new) | New/open/save/save-as, unsaved-changes dialog, recent files, choosing the notes folder. |
| `src/settings.rs` (new) | Saved app settings: notes folder, recent files, page settings for new notes. |
| `src/pagesettings.rs` (new) | The page-settings popover. **Lists of layouts, sizes, patterns and paper colors are constants at the top**, so you can edit them. |
| `src/sidebar.rs` (new) | Recent list and notes-folder list, plus a folder watcher. |
| `src/window.rs` (rewritten) | `AppState`, header (sidebar toggle, title with •, page settings, menu), sidebar split view, toasts, actions, autosave timer, close confirmation. |
| `src/canvas/mod.rs` (edited) | Remembers the note's file and "modified" state. `load_snapshot` (show an opened note) and `new_document` (empty note with given page settings, view centered). |
| `src/tools.rs` (edited) | `dot()` is now shared, for the paper-color buttons. |
| `src/main.rs` (edited) | New modules. Shortcuts Ctrl+N/O/S/Shift+S and F9. **Developer screenshot tool** (debug builds only, see below). |
| `Cargo.toml` (edited) | Adds `anyhow` (error messages; the engine already uses it). |

### Developer screenshot tool
In debug builds, `VESPER_SCREENSHOT=shot.png cargo run` saves a picture of the window after 2 seconds and quits. Optional settings:
- `VESPER_SCREENSHOT_SIZE=1200x800` sets the window size.
- `VESPER_SCREENSHOT_TOOL=select` picks a tool first.

Used to check layouts without a person looking at the screen.

## Review findings and fixes
| # | Finding | Fix |
|---|---|---|
| 1 | **Bug (user report):** after writing, the title sometimes drew wrongly, with a leftover piece of old text ("Untitled`"). Adding "• " to the title changed its width, so it was re-centred, and GTK sometimes didn't repaint the old area. The title was also rewritten after every stroke. | The • is its own label that only fades in and out (opacity), so nothing changes size or moves. The name is only set when it really changes. Checked with screenshots. |
| 2 | **Bug:** anything written *while* a save was running was marked as saved, but it wasn't in the file. It would then not be autosaved, and closing wouldn't save it either. | "Unsaved" is now cleared at the moment the engine copies the note. New strokes during the save set it again. If saving fails, it is set back. |
| 3 | **Bug:** if autosave was running at the moment you closed the window, closing reported "could not be saved" and asked for a new file. | A save now waits for a running save to finish instead of giving up. |
| 4 | Every autosave also rewrote `settings.json` and rebuilt the sidebar. Each save also triggered 3–5 more rebuilds from the folder watcher (temp file created, renamed, …). | The recent list is only updated when it actually changes. Folder events are bundled and handled once, 300 ms after they stop. |
| 5 | If the last note failed to open at start-up, you got a blank page that ignored your page settings. | Start-up falls back to a proper new note. Checked with a damaged file. |
| 6 | The error for a damaged file was technical ("loading RnoteFile from bytes failed"). | It now says "the file is damaged or is not a note". The full technical reason goes to the log. |
| 7 | A new note kept the old note's scroll position instead of showing the first page centered. | `new_document` returns to the top of the first page, horizontally centered. |
| 8 | A home-made error type duplicated what `anyhow` (already used by the engine) does. | Replaced with `anyhow`. |

## Tests
```bash
cargo test     # 7 tests
cargo clippy   # 0 warnings in our code
```
New tests:
- `save_and_load_keeps_strokes`: draws a stroke, saves it as `.rnote` bytes, loads them into a fresh engine, and checks the stroke is there.
- `settings` (3): save/load round trip; a missing or broken file gives defaults; the recent list is de-duplicated and limited to 10.
- `lists_only_rnote_files_sorted`: the sidebar ignores other files, folders and temp files.
- `a4_portrait_and_landscape`: page sizes in pixels are right.

## Manual test
1. Choose a notes folder (folder button in the sidebar), write, press Ctrl+S. The • disappears and the note shows in both lists.
2. Change page settings (e.g. lines, landscape), then Ctrl+N: the new note uses them.
3. Click your first note in the sidebar: it opens. Restart Vesper: the last note reopens.
4. Write in a saved note, wait 30 s: the • disappears (autosave).
5. New note, write, close the window: you are asked Save As / Don't Save / Cancel.

## Known limitations (planned)
- Page-setting changes can't be undone with Ctrl+Z (change them back in the popover).
- Only one note open at a time (tabs for several notes are an M6 idea). *Done in U6: every note has its own tab.*
- No folders inside the notes folder in the sidebar yet, and no rename/delete from the sidebar (M6).
- PDF import and export come in M4.
