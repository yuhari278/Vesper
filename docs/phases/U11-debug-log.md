# U11: Debug log

You asked for a debug mode in the settings that writes down anything odd
and every error, to track problems.

## How to use it
**Preferences → Troubleshooting → Debug log.** It takes effect at once
and is remembered. **Open Folder** next to *Log file* shows the file in
your file manager. On Linux it is
`~/.local/share/vesper/logs/vesper.log`.

When something goes wrong, turn it on, do the thing again, and send the
file (or the end of it). When it's off, nothing is written and Vesper
runs as before.

## What the file gets
- **Errors and warnings** from Vesper and its engine (a failed save, a
  file that can't be read, a drawing that failed), and **details**
  (info and debug messages) from Vesper.
- **GTK's and GLib's warnings and criticals.** GTK's frequent
  `gdk_frame_timings_presented` message is left out; it means nothing.
- **Crashes**, with the list of functions that led to them (a backtrace).
- **Slow frames**: drawing the page took 50 ms or more (a smooth frame
  takes under 16 ms).
- **A header** when the log is turned on and when the window appears:
  Vesper's version, the system, GTK and libadwaita versions, the
  renderer (e.g. `GskGLRenderer`), and Wayland or X11.
- **Times** are your computer's own time, so they match the clock when
  you saw a problem.

Past 5 MB, the file is renamed `vesper.old.log` the next time the log
turns on, and a new one starts. The terminal still shows warnings as
before (`RUST_LOG=debug cargo run` for more there).

## Found while testing
The first run with the log on caught a crash in this phase's own code:
it asked libadwaita for its version before GTK had started. The log
showed the crash and where it happened. Fixed: GTK's details are written
once GTK runs (the "window shown" line).

## Files
- `src/debuglog.rs` (new): the log file, with GTK's messages and crashes
  caught, local times, and the setting turned on and off while running.
- `src/main.rs`: starts the log (it replaces the terminal-only logger),
  and notes the window's renderer.
- `src/canvas/mod.rs`: notes slow frames.
- `src/settings.rs`, `src/preferences.rs`: the Troubleshooting group.
  Older settings files read as off.

No engine changes.

## Tests
- `the_debug_log_writes_problems_to_the_file_while_on`: with it on, a
  warning, a detail and a GTK warning reach the file; with it off, they
  don't.
- Ran Vesper with it on: the file had the header lines with GTK 4.24.1,
  libadwaita 1.10, `GskGLRenderer`, Wayland, at local times.
- Looked at the Troubleshooting group in Preferences.
- Clippy clean; 77 app tests and 14 engine tests pass.
