# Vesper for Android

The Android app: Kotlin and Jetpack Compose on top, the same Rust engine as
on the desktop below. State: a **baseline**, see
[`docs/phases/A1-android-baseline.md`](../docs/phases/A1-android-baseline.md).

```
MainActivity.kt
└─ ui/NoteScreen.kt      title bar, tool bar, menu, dialogs (Compose)
   ├─ NoteModel.kt       the open note, its file, the chosen tools
   └─ ui/NoteView.kt     shows the note; pen writes, fingers scroll and zoom
      └─ engine/NoteEngine.kt      what the app needs from an engine
         ├─ engine/NativeNote.kt   Vesper's engine, in Rust
         │   └─ ../crates/vesper-android   java.rs (JNI) → note.rs → vesper-engine
         └─ engine/SketchNote.kt   temporary stand-in without the engine
```

## Build
Needs Android Studio, or its SDK with platform 37 and its Java. The file
`local.properties` says where the SDK is (Android Studio writes it).

```bash
JAVA_HOME=/snap/android-studio/current/jbr ./gradlew assembleDebug
```

The app is then `app/build/outputs/apk/debug/app-debug.apk`. To put it on a
phone connected by USB, with USB debugging switched on:

```bash
~/Android/Sdk/platform-tools/adb install -r app/build/outputs/apk/debug/app-debug.apk
```

## Test
The tests run on the computer. They use the real engine, built for Linux:

```bash
cargo build -p vesper-android --manifest-path ../Cargo.toml
```

```bash
JAVA_HOME=/snap/android-studio/current/jbr ./gradlew testDebugUnitTest
```

Without the first command the engine's tests are skipped, not failed.

## The engine for phones
The app looks for `app/src/main/jniLibs/arm64-v8a/libvesper_android.so`
(64-bit ARM: practically every phone and tablet since 2017). It is built,
not in the repository. Build it once, and again after changing Rust code,
before `assembleDebug`:

```bash
native/build.sh
```

It needs, once:

- the Android NDK 28.2.13676358 (in Android Studio: SDK Manager → SDK Tools →
  *Show Package Details* → NDK), 2.2 GB on disk;
- Rust's target: `rustup target add aarch64-linux-android`;
- Ubuntu packages: `cmake`, `pkg-config`, `libglib2.0-dev-bin`, `python3-venv`.

The first run downloads 14 C libraries (about 70 MB, `native/sources.txt`,
checksums included) and builds them in `target/android`. That takes a few
minutes; later runs only build the engine, about half a minute.

Without the file the app runs in **sketch mode**: a blank page to try the pen
on, nothing can be opened or saved.
