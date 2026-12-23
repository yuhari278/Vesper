# Vesper — phase reports

One report per milestone, written after the milestone is tested. Each covers what changed, which files were added or edited, what the code review found and fixed, and how to test it.

| Phase | Report | Status |
|---|---|---|
| M0 | [Project setup](M0-setup.md) | ✅ Done |
| M1 | [Window and pressure canvas](M1-pressure-canvas.md) | ✅ Done |
| M2 | [Tool bar](M2-tools.md) | ✅ Done |
| M3 | [Documents: open/save, pages, notes folder](M3-documents.md) | ✅ Done |
| M4 | [PDF import, pictures, clipboard, export](M4-pdf-images.md) | ✅ Done |
| M4b | [OneNote-style highlighter (snap to PDF text, even color)](M4b-highlighter.md) | ✅ Done (self-tested) |
| M5 | [Shapes and text boxes (with fonts that travel)](M5-shapes-text.md) | ✅ Done (self-tested) |
| M6 | [Your customizations: remembered tools, pen settings, Preferences, shortcuts](M6-customizations.md) | ✅ Done (self-tested) |
| M7 | [Windows build, installers, Rnote text that lines up](M7-packaging.md) | ✅ Linux done · ⚠️ Windows untested |
| U1 | [Protect your notes: earlier versions, changes from another computer](U1-note-protection.md) | ✅ Done (self-tested) |
| U2 | [Vesper's own engine (renamed, trimmed)](U2-own-engine.md) | ✅ Done (self-tested) |
| U3 | [Vesper's own note format `.vspr`, Import Rnote Note](U3-vspr-format.md) | ✅ Done (self-tested) |
| U4 | [.deb release, Shift for straight lines, ink replay, themes](U4-replay-lines-themes.md) | ✅ Done (self-tested) · ⚠️ try with your pen |
| U5 | [Rnote's stroke model and pressure curve in the pen bar, any width](U5-pen-model-and-widths.md) | ✅ Done (self-tested) · ⚠️ try with your pen |
| U6 | [Tabs for several open notes](U6-tabs.md) | ✅ Done (self-tested) · ⚠️ try with your pen |
| U7 | [A small pen pointer](U7-pen-pointer.md) | ✅ Done (self-tested) · ⚠️ try with your pen |
| U8 | [Quick wins: underline/strike-through, vertical space, laser, better lasso](U8-quick-wins.md) | ✅ Done (self-tested) · ⚠️ try with your pen |
| U9 | [Faster undo, redo, scrolling and zoom](U9-speed-ups.md) | ✅ Done (measured) · ⚠️ try it |
| U10 | [Scroll bars, faster wheel, gliding flicks](U10-scrolling.md) | ✅ Done (self-tested) · ⚠️ try with touchpad and touch |
| U11 | [Debug log](U11-debug-log.md) | ✅ Done (self-tested) |
| U12 | [Debug review: two rendering fixes, faster undo and zoom, steadier tests](U12-debug-review.md) | ✅ Done (tested, measured) · questions 1, 2, 4 done in U14 |
| U13 | [PDF page range and layout choice, Edit Pages (move, copy, delete, insert)](U13-pdf-pages.md) | ✅ Done (self-tested) · ⚠️ try dragging pages |
| U14 | [Merged; notes open without freezing the window; small speed-ups](U14-tidy-ups.md) | ✅ Done (tested, measured) |
| U15 | [Paste no longer gets stuck in Text; one recolour button for Select; colour selected text](U15-paste-and-colors.md) | ✅ Done (self-tested) · ⚠️ try pasting |
| U16 | [Laptop crash traced; OpenGL by default on Linux; "&" in names (0.4.1)](U16-laptop-crash.md) | ✅ Done (mitigated) · ⚠️ crash cause not proven |
| A1 | [Android baseline: Kotlin app on Vesper's engine](A1-android-baseline.md) | 🚧 Builds with the engine for phones, tested on the computer · ⚠️ not run on a phone yet |

Changes to the engine (started from Rnote, now Vesper's own) are always also listed in [`crates/ENGINE.md`](../../crates/ENGINE.md).
