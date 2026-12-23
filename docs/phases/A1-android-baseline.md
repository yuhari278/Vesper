# A1: Android baseline (Kotlin)

A first Android app in this repository, in `android/`. It is written in
Kotlin with Jetpack Compose and uses Vesper's own Rust engine, so notes look
and are stored the same as on the desktop.

## State
| Part | State |
|---|---|
| Kotlin app: pen, highlighter, eraser, colours, widths, undo, scroll, zoom, open/save | Written, builds to an APK. **Not run on a phone yet** |
| Kotlin ↔ Rust engine | Works, tested on the computer with the engine built for Linux |
| Engine without GTK: opens a real note and draws it | Works, tested on the computer |
| Engine built for Android (64-bit ARM) | Builds, and it is in the APK. **Not run on a phone yet** |

## How it fits together
```
NoteView (Kotlin)      pen and finger events, a picture of the screen
   ↓ NativeNote.kt     one function per action
   ↓ java.rs           JNI: Java's way to call Rust
note.rs (Rust)         one open note
   ↓
vesper-engine          strokes, tools, drawing (the desktop app's engine)
vesper-notefile        .vspr files (the desktop app's format)
```

- **Drawing:** the desktop app lets GTK put the strokes together on the
  graphics card. Android has no GTK, so the engine can now also draw the
  view with cairo alone (`engine/cairo_view.rs`), in the same order: paper,
  PDF and pictures, highlights, ink. While you write, only the small part
  around the pen is drawn again.
- **Pen:** pressure, the eraser end and the side button (erases). All
  positions between two frames are used, so quick writing has no corners.
  While the pen writes, fingers and the palm do nothing.
- **Without a pen:** *Write with a finger* in the menu. Two fingers still
  scroll and zoom.
- **Fonts:** the APK brings the desktop app's fonts, and "serif" is pinned to
  the same one, so text boxes have the same size.
- **Errors:** a problem in the engine becomes a message in the app instead
  of a crash.

## Building the engine for Android
`android/native/build.sh` does it: 14 C libraries (glib, cairo, pango,
fontconfig, …) with the Android NDK, then the Rust engine, all in one file
of 17 MB (14 MB in the APK). Versions and checksums are pinned in
`android/native/sources.txt`. It needs Android 9 or newer: older versions
lack a function glib uses (`iconv`).

Checked without a phone:
- it needs only libraries that every phone has (libc, libm, libdl, libz);
- every function it calls exists in Android 9;
- its 17 functions have the names Kotlin looks for;
- it is laid out for phones with 16 KB memory pages (new ones since 2025).

That shows it should load. Whether it draws right and fast enough only a
phone can show.

## Changes to the desktop app
None you can see. Two parts moved so both apps share them: reading and
writing `.vspr` (`src/notefile/` → `crates/vesper-notefile`, format
unchanged), and choosing fonts (`src/fonts.rs` → the engine's `fonts.rs`).

## Measured
On this computer, a copy of Tutorial2, 1440 × 2960 pixels (a large phone):

| | Time |
|---|---|
| Open the file | 53 ms |
| Until the first page is sharp | 114 ms |
| Draw the whole view (every scroll step) | 17 ms |
| One pen movement | 1.2 ms |

A phone is slower. Scrolling is the part to watch: a 60 Hz screen leaves
16 ms per picture.

## Tests
- Rust, `crates/vesper-android`: 9 tests. A line is drawn where the pen was,
  colours, highlights under ink, undo, eraser end, save and open, zoom, and
  that the small parts drawn while writing add up to the full picture.
- Kotlin: 8 tests, 4 of them through the real engine (built for Linux).
- Desktop: all 92 app tests and 23 engine tests still pass.
- Android's own checker (lint): no errors.

## Found while reviewing the code
- With *Write with a finger* on, zooming with two fingers would leave a dot
  from the first one. That line is now forgotten (`Discard`), except with the
  eraser: it may have erased nothing, and undo would take back older writing.
- Opening another note closed the old one while the screen could still draw
  it once more, which would have closed the app. Now the view gives the old
  note back when it has switched.

## Not in it yet
- Unsaved writing is lost if Android closes the app in the background. This
  must be solved before you use it for real notes.
- PDF import, text boxes, selecting, shapes, tabs, the notes folder, dark
  mode.
- Drawing on another thread, and showing ink before the next frame (Android's
  low-latency ink library).

## Next
1. Run it on a real phone or tablet: open and save a **copy** of a note, pen
   pressure, palm, eraser.
2. Measure scrolling there.
3. Then delete `SketchNote.kt`, the stand-in for when the engine is missing.
4. Keep unsaved writing when Android closes the app.
