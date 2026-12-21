# U16: The laptop crash, highlight lag, and "&" in names (0.4.1)

You reported that with many highlights Vesper eventually lags and then
crashes, and sent the laptop's debug log and crash report.

## What the laptop's logs show
- The laptop runs **Vesper 0.3.0** with the **Vulkan renderer**. 0.3.0's
  "Automatic" only picked a renderer on NVIDIA cards, so Vulkan was chosen
  in Preferences (or `GSK_RENDERER=vulkan` is set on that computer).
- One real crash at 14:42: a segmentation fault (SIGSEGV), not a Rust
  panic, so Vesper's debug log has nothing about it.
- Two short sessions at 22:00 reached 1 GB and 1.8 GB of memory within
  20–40 seconds.

## Where it crashed
The released program has no function names, so I rebuilt 0.3.0 the same
way with names kept. The code matched except for a 16-byte shift. Then I
fetched Ubuntu's public debug symbols for cairo; the laptop has the same
cairo build.

1. A background drawing thread was turning a smooth pen or highlighter
   stroke into its picture (`PenPath::draw_composed`, smooth style).
2. cairo filled the shape (`cairo_fill`). Its fast path for solid spans
   called pixman (`pixman_fill`).
3. pixman's table of drawing functions, kept in shared (heap) memory,
   held garbage. The program jumped into data and crashed.

So the stroke was only the victim: **something else had already
overwritten memory**.
- In 0.3.0, Vesper's own unsafe code runs only at startup, before any
  drawing thread exists.
- cairo copes fine with invalid points (NaN, infinity, huge numbers).
  I tested that directly.
- 1,500 highlights at 200% on a copy of Tutorial2, under glibc's heap
  checker, ran cleanly with both Vulkan and OpenGL.

**The cause is not proven.** The remaining suspects are native libraries,
most likely the graphics driver path (Vulkan on the laptop's AMD card).

## Lag: Vulkan vs OpenGL with many highlights
Measured with `many_highlights` in `src/speedtest.rs`: a copy of
Tutorial2 (1,148 items) at 200%, adding 3,000 highlights in view.

| | OpenGL | Vulkan |
|---|---|---|
| One screen at the end | 21 ms | 40 ms |
| Screen while drawing a highlight | 14 ms | 23 ms |
| Memory per 100 highlights | ~12 MB | ~25 MB |
| Memory at the end | 711 MB | 1,112 MB |

Drawing one highlight stays under 1 ms either way. Memory doesn't grow
while nothing changes (500 redraws: no growth). It grows with the number
of highlights **in view**, because each one is kept as its own little
picture, and those pictures are bigger when zoomed in.

## Changes
- **Automatic now means OpenGL on Linux** (it used to mean OpenGL only
  with NVIDIA's driver). If you chose Vulkan yourself, that choice stays:
  on the laptop, set Preferences → Graphics → Renderer to Automatic or
  OpenGL.
- **The .deb keeps function names** (`strip --strip-debug` instead of
  `--strip-unneeded`). A future crash report (`coredumpctl info`) will
  then name the Vesper code directly.
- **"&" in folder and file names** (like "Mechanics & Waves") now shows in
  messages ("Imported … from Rnote", "saved as a copy") and tab tooltips.
  Before, GTK read the "&" as markup and showed nothing.
- New speed test `many_highlights`:
  - `VESPER_HIGHLIGHTS` sets the count;
  - `VESPER_HL_NOTE` starts from a copy of a real note;
  - `VESPER_HL_ZOOM` sets the zoom;
  - `VESPER_HL_VULKAN` uses the Vulkan renderer.

## Not done
- **The crash's root cause.** If it happens again on 0.4.1, the crash
  report will have Vesper's function names.
- **Highlight memory.** One picture per highlight costs memory at high
  zoom. Drawing all highlights in view as one picture would fix it; that
  is a bigger change for a later phase.

## Tests
- New: `names_with_an_ampersand_show`.
- Changed: `the_renderer_choice_becomes_gsk_renderer` (Automatic means
  OpenGL on Linux).
- All 92 app tests and 23 engine tests pass, and clippy is clean.
