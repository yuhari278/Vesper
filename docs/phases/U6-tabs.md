# U6 — Tabs for several open notes

**Goal:** have several notes open at once, like Rnote and browsers,
instead of one note replacing the other.

## How it works (your choices)
- **Opening a note gives it its own tab.** From the sidebar, Open…, the
  file manager, dropping a `.vspr` on the canvas, or Import Rnote Note.
  If the note is open already, Vesper just shows its tab.
- **A new note you haven't written in is replaced**, not kept next to it.
  So starting Vesper and opening a note gives one tab, not two.
- **New Note (Ctrl+N) opens a new tab.**
- **The tab bar shows only with 2 or more tabs.** With one note open,
  the window looks like before. It sits under the tool bar, right above
  the notes.
- **Closing a tab** (its ×, middle-click, or **Ctrl+W**) saves the note
  first. A note that was never saved asks "Save “Name”?" like before.
- **Closing the last tab** starts a new empty note.
- **Vesper reopens your tabs** at the next start, in the same order, and
  shows the one you were on. Notes that were never saved can't come back
  (you're asked about them when closing).
- Switch tabs with a click, **Ctrl+Tab** / **Ctrl+Shift+Tab**,
  **Ctrl+PageDown** / **Ctrl+PageUp**, or **Alt+1…9**. Drag tabs to
  reorder them.
- Each tab shows the note's name, with "•" while it has unsaved changes;
  hovering shows its folder.
- **Shared:** the tool bar (tools, colours, widths, pen settings) works on
  the tab you're looking at; all tabs use the same settings.
- **Per tab:** writing, undo history, place and zoom, page settings, ink
  replay, and the protection against changes from another computer.
- **Autosave** saves every tab with changes, not only the one shown.
- Vesper has **one window**: opening notes from the file manager while
  Vesper runs adds tabs to it.

## Code
- `src/tabs.rs` (new): `Note` (one per tab: canvas, replay, save state,
  file watcher, Rnote import name), adding/choosing/closing tabs,
  remembering and reopening them.
- `src/window.rs`: `AppState` has the tab view and the list of notes
  instead of one canvas; `state.note()` / `state.canvas()` give the shown
  note. The header title, undo/redo and zoom follow the shown tab.
- `src/document.rs`: open/save/restore/file watching work on a given
  note, picked when the action starts. So a save that is still writing
  the file finishes on its own note even if you switch tabs. Save As
  refuses a file that is open in another tab.
- `src/imexport.rs`: imports and pastes go into the note you were
  looking at when you started them; drops go into the tab they land on.
- `src/tools.rs`: the tool bar works on a `Target` (the shared pen
  settings + the shown canvas). `Toolbar::show_on` switches it to a tab.
- `src/canvas/mod.rs`: `InkCanvas::with_config` shares one set of pen
  settings between canvases.
- `src/settings.rs`: `open_tabs`, `active_tab`.
- `src/main.rs`: one window; files opened while Vesper runs go to it.
- `src/shortcuts.rs`: Close tab (Ctrl+W), changeable in Preferences.
- Engine (`crates/ENGINE.md`): `Engine::sync_pen_with_config`. The engine
  keeps the current tool in the shared pen settings, so a tab you come
  back to could still hold the pen of the tool it had before (e.g.
  drawing while the bar says Select). Showing a tab now re-arms its pen.

## Checked
- `cargo clippy --all-targets`: no warnings. `cargo test`: 63 app + 9
  engine tests pass. New, with real windows and files (`tabs.rs`):
  - `each_note_opens_in_its_own_tab`: the starting note is replaced;
    opening an open note shows its tab; each tab has its own note and
    "•"; New Note adds a tab.
  - `the_tool_bar_follows_the_tabs`: a tab chosen after picking Select
    really uses the selector; all tabs share pen settings.
  - `closing_a_tab_saves_it_and_the_last_tab_leaves_a_new_note`
  - `switching_tabs_during_a_save_is_safe`: found a real bug, now fixed:
    Save used the note shown when the save *started*, not when you
    pressed it.
  - `the_tabs_come_back_after_a_restart`
- The window was run with two notes (copies of your Rnote note, in a
  separate test home) and looked at: two tabs "• Calculus" and
  "• Chapter2" under the tool bar, the header shows the chosen tab.
- The test windows now start with the default tools (one test choosing
  Select made another test's pen draw nothing).

## Try with your pen
- Open two notes from the sidebar, write in both, switch with Ctrl+Tab,
  undo in each.
- Close a tab with Ctrl+W, and a never-saved note's tab.
- Quit and start Vesper again: the tabs should come back.
- Choose Select in one tab, switch tabs, and draw: it should select, not
  draw.

## Later (ideas)
- Drag a tab out into its own window.
- A "Reopen closed tab" (Ctrl+Shift+T).
