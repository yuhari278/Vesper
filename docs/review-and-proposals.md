# Whole-app review (2026-12-16) and upgrade proposals

## 1. What the review checked
- All 31 app tests and 7 engine tests pass.
- Clippy reports no warnings in our code.
- Release build: full link-time optimization; development build at `opt-level 2`.
- Read for bugs and slow spots: documents (open/save/autosave), canvas and pen input, import/export/clipboard, sidebar, tool bar, Preferences, shortcuts, fonts.

## 2. Fixed in this review
| # | Problem | Effect before | Fix |
|---|---|---|---|
| 1 | GTK runs app shortcuts *before* the focused widget. | In the shortcut dialog, pressing Ctrl+S to assign it **saved the note** instead. | App shortcuts are switched off while that dialog is open. |
| 2 | Same cause, in text fields (font search, size box). | Ctrl+C/X/V/Z there copied, pasted or undid **strokes in the note** instead of the field's text. | These shortcuts are passed to the text field when one has the focus. |
| 3 | For every pen movement while drawing, a new cursor object was made and the canvas asked for the keyboard focus. | Extra work at ~200 events per second. | Only done when the state actually changes. |
| 4 | Every tool bar click rewrote the whole settings file. | Holding the text-size arrow wrote it dozens of times. | At most one write per half second, plus one when the window closes. |
| 5 | Two code comments were attached to the wrong function/field. | Misleading when reading the code. | Moved. |

No other bugs were found. The save path (temporary file, then rename), the "one save at a time" rule, the engine never staying borrowed across `await`, and the folder-watch debounce were all checked.

## 3. Still unverified
- **Windows build** (scripts written, never run on Windows).
- **Touch screen** gestures and finger drawing.
- Pen popover and shortcut dialog by hand. The screenshots look right, but they don't show clicking or typing.

## 4. Upgrade proposals

Ranked by value for your use (chemistry tutorials, PDF annotation, two Linux PCs, Windows later) against effort. S = a day or less, M = a few days, L = a week or more.

### A. Protect your notes (highest value)
| # | Proposal | Why | Effort |
|---|---|---|---|
| A1 | ✅ *Done in [U1](phases/U1-note-protection.md).* **Don't overwrite a newer copy.** Before autosaving, check whether the file changed on disk since it was opened (e.g. synced from the laptop by Syncthing/Nextcloud). If so, keep both and tell you. | You move notes between desktop and laptop; today autosave would silently overwrite the synced version. | S |
| A2 | ✅ *Done in [U1](phases/U1-note-protection.md).* **Version history.** Keep the last ~10 saved versions of each note in a hidden backup folder, with "Restore earlier version…" in the menu. | Undo across restarts; safety against accidental erasing. | S–M |

### B. Find things
| # | Proposal | Why | Effort |
|---|---|---|---|
| B1 | **Search** (Ctrl+F) in the open note: typed text boxes and imported PDF text, with matches highlighted. PDF text is already read for highlighter snapping; it would also need to keep the characters. | GoodNotes and Notability treat search as a core feature. | M |
| B2 | **Search all notes** in the notes folder, by name and by typed/PDF text. | Find "titration" across all tutorials. | M |
| B3 | **Sidebar upgrades:** subfolders (subjects), sort by date, filter by name. | Grows with your notes. | S–M |
| B4 | **Page thumbnails / page list** to jump between pages of long PDFs. | Long tutorials and lecture slides. | M |
| B5 | Handwriting search (recognizing your writing). | Search handwritten answers. Needs an offline recognition model; big job. | L |

### C. Writing like OneNote / GoodNotes
| # | Proposal | Why | Effort |
|---|---|---|---|
| C1 | **Favorite pens bar:** save pen + color + width combos and switch with one click. The remembered-choices store from M6 makes this easy. | Switch quickly between black writing, green answers and yellow highlights, like your chem notes. | S |
| C2 | **Draw and hold → neat shape.** A rough circle, line or arrow held still at the end snaps to a clean one, as in OneNote. | Faster diagrams without switching tools. | M |
| C3 | **Ruler** you can rotate, so pen lines follow it. OneNote has this. | Straight lines, fraction bars, graphs. | M |
| C4 | **Scratch-out to erase:** scribble over a word to delete it. | No tool switching. | M |
| C5 | **Zoom writing box:** a magnified strip at the bottom where you write large and it lands small on the page. | Writing between PDF lines. | M |
| C6 | **Chemistry typing helper:** in text boxes, digits after element letters become subscripts (C2H2 → C₂H₂), and ^ makes superscripts. | Your questions are full of formulas. | S |
| C7 | **Pen button settings:** choose what the pen's side button does (eraser / select / undo). The engine supports this already. | Fits different pens. | S |
| C8 | **Palm rejection:** ignore touches while the pen is near the screen (when finger drawing is on). | Needed on touch laptops. | S |
| C9 | **Ink replay:** play back how a page was written, stroke by stroke. OneNote has this. | Revising worked solutions step by step. | M |

### D. Organizing and lectures
| # | Proposal | Why | Effort |
|---|---|---|---|
| D1 | **Tabs:** several notes open at once, like OneNote pages. | Question sheet and answers side by side. | M |
| D2 | **Audio recording linked to ink:** tap a stroke to hear what was said then. Notability is known for this; Xournal++ has recording too. | Lectures. | L |
| D3 | **More page templates:** Cornell notes, isometric/hex paper for chemistry structures, music staff. | Easy wins on the existing background code. | S |

### E. Getting it onto Windows
| # | Proposal | Effort |
|---|---|---|
| E1 | Run `packaging/windows/build.sh` on a Windows PC, fix what breaks, test pen pressure with Windows Ink. | S–M |
| E2 | Automatic builds on GitHub Actions (Linux AppImage + Windows installer) once the code is in a repository. | M |

## Suggested order
1. ~~**A1** and **A2** (safety, small).~~ Done.
2. **C1** and **C6** (small, daily use).
3. **B1** (search).
4. **E1** (Windows) whenever you have a Windows PC at hand.
5. Then C2, C3 and B4.

## Sources
- [Rnote issues](https://WWW.GITHUB.COM/flxzt/rnote/issues)
- [OneNote: Ink Replay](https://support.microsoft.com/en-US/OneNote/onenote-help-and-learning/ink-replay)
- [OneNote: drawing tools (lasso, ruler)](https://support.microsoft.com/en-US/OneNote/onenote-help-and-learning/learn-more-about-drawing-tools)
- [OneNote: convert ink to text, shapes and math](https://support.microsoft.com/help/d865a2ea-9b2d-4738-afe7-157ce309721a)
- [OneNote ink gestures](https://support.microsoft.com/office/ink-gestures-in-onenote-3d364e10-5659-4d5d-bb40-db7676070971)
- [Goodnotes vs Notability](https://www.goodnotes.com/blog/goodnotes-vs-notability)
- [Paperlike: Goodnotes vs Notability](https://paperlike.com/blogs/paperlikers-insights/app-review-goodnotes-vs-notability)
- [Handwritten notes apps for Linux](https://www.linuxlinks.com/best-free-open-source-linux-handwritten-gui-notes-apps/)
- [Xournal++ (LinuxLinks)](https://linuxlinks.com/xournalpp-handwriting-notetaking-software)
