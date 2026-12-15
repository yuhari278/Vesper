# U1 — Protect your notes (earlier versions, changes from another computer)

Proposals A1 and A2 from [review-and-proposals.md](../review-and-proposals.md).

## What you get
- **Earlier Versions…** (main menu). It lists the kept versions of the open note, like "Today, 14:30" or "Yesterday, 09:05", each with a **Restore** button. Restoring keeps the version it replaces, so a restore can itself be undone the same way.
  - A version is kept just before a save replaces the note's file, at most one every 10 minutes while you work. The newest 30 per note are kept.
  - They live in Vesper's own folder, not next to the note, so sync doesn't copy them: `~/.local/share/vesper/versions/<note name>-<number>/` (Windows: `%LOCALAPPDATA%\vesper\versions\`). Each is a normal `.rnote` file named by its save time, and `note-path.txt` says which note it belongs to.
- **A note changed on another computer is never overwritten.** Vesper remembers the time and size of the note's file as it last read or wrote it, and watches the file. If sync (Syncthing, Nextcloud, …) replaces it:
  - **You haven't changed anything since:** the note reloads at the same place and zoom, with the message "updated with changes from another computer". What was on screen before is kept as an earlier version.
  - **You have unsaved writing:** it is *not* replaced. You're told once, and the next save (autosave too) writes your version as **"Name (my changes 2026-12-16 14-30).rnote"** next to it. The other computer's version stays untouched; the "Open Other Version" button opens it. You then merge by hand, e.g. copy and paste the strokes over.
- `VESPER_HOME=/some/folder` puts settings and versions in one folder, e.g. for a portable copy on a USB stick. Tests use `target/test-home`, so they never touch your real settings.

## Files
| File | Change |
|---|---|
| `src/versions.rs` (new) | `FileStamp`, `keep`/`keep_bytes`/`list` (temporary name, then rename; prune to 30), `conflict_copy`. Folder names use FNV-1a, which never changes between Rust versions. |
| `src/document.rs` | Save checks the stamp (conflict → copy), keeps a version, records the new stamp. Open records the stamp and starts the file watcher. `file_changed` reloads or warns. `show_versions` dialog, `restore`. End-to-end tests. |
| `src/canvas/mod.rs` | `load_snapshot(…, keep_view)` keeps place and zoom on reload. |
| `src/window.rs` | State `disk_stamp`, `warned_stamp`, `file_monitor`; action `win.versions`; menu item. |
| `src/main.rs`, `src/settings.rs` | `user_dirs` (with `VESPER_HOME`). |
| `src/testutil.rs` | `home`, `run_until` (runs the GTK main loop in tests), `note_bytes`. |

## Review findings, fixed while building
- Versions were named in whole seconds, so two saves within one second (e.g. "save your writing, then restore") shared a name and one was lost. Fixed: names are now in milliseconds.
- Restore could read the file while an autosave was still writing it. Fixed: restore waits for running saves.
- Test apps shared one name on the session bus, which broke a second test window. Fixed: each gets its own.

## Tests (39 app tests, all pass; run 3 times to check for flakiness)
- `versions`: kept every 10 minutes (or forced), newest first; only 30 kept; same-named notes in different folders stay apart; stamps notice a replaced file; conflict copies never replace a file.
- `document::protection_tests` (real window, real files):
  - a "sync" (write and rename, like Syncthing) reloads an unchanged note and keeps the old version;
  - with unsaved writing, saving leaves the synced file byte-for-byte as it was and creates the "(my changes …)" copy;
  - saving keeps the earlier version, and clicking **Restore** in the dialog brings it back and keeps the replaced one.
- Screenshot check: the Earlier Versions dialog in the real app (correct "Today / Yesterday / date" labels).

## Limits
- If the file changed elsewhere and you **close the window** with unsaved writing, your copy is saved, but the window closes before you can read the message. Next start opens the "(my changes …)" copy, whose name shows what happened.
- No automatic merge of the two versions (Rnote files can't be merged reliably); you combine them by hand.
- Detecting the change depends on the file's time and size. A sync tool that keeps both exactly the same is practically impossible.
- Not tried with a real Syncthing/Nextcloud between two PCs; the test imitates Syncthing's write-then-rename.
