# U5 — Rnote's pen choices in the bar, any width

**Goal:** make the pen's Rnote options easy to reach under their Rnote
names, and let every tool use any width, not only four presets.

## 1. Stroke model and pressure curve in the pen bar
They used to sit behind the ⚙ button with friendly names. Now they are two
drop-down lists right in the pen's tool bar, with Rnote's names. The open
list explains each choice in grey:

| Stroke model (Rnote: pen path builder) | |
|---|---|
| Simple | exactly as drawn, no smoothing |
| Curved | smooth curves through the points |
| **Modeled** (default) | steadies shaky lines, best for most |

| Pressure curve | |
|---|---|
| Constant | always the same width, pressure ignored |
| **Linear** (default) | width follows pressure evenly |
| Square root / Cubic root | thick lines with a light / very light touch |
| Quadratic / Cubic | press firmly / very firmly for thick lines |

- The stroke model also applies to the highlighter (the engine has one
  setting for both); its tooltip says so.
- The ⚙ button now holds only the pen type (ballpoint / pencil) and the
  pencil grain.
- Your earlier choices carry over: the saved ids (`pen.smoothing`,
  `pen.pressure`) are unchanged.

## 2. Any width: presets + slider + number
Pen, highlighter, eraser and shapes each show: the four preset dots, a
slider and a number box (px at 100 % zoom). All three stay in step:
choose a preset and the slider and number follow; slide or type another
width and no preset is lit.

| Tool | Presets | Range |
|---|---|---|
| Pen, shapes | 1, 2, 4, 8 | 0.5–50 |
| Highlighter | 8, 14, 22, 32 | 2–100 |
| Eraser | 6, 12, 24, 48 | 2–200 |

- The slider is on a **log scale**, so 0.5–4 gets as much room as 10–50;
  it moves in 0.1 px steps. Typing allows any value in the range
  (out-of-range values go to the nearest end).
- The number box has no −/+ buttons (the slider does that, and the bar
  would not fit a 1200 px window otherwise); arrow keys and the mouse wheel
  still step it by 0.5.
- The last width is remembered, including widths that are not presets.

## Code
- `src/tools.rs`: `Widths` (presets + range per tool), `width_control`
  (replaces `width_presets`), `stroke_model`, `pressure_curve`;
  `remembered_dropdown` now takes a default id and shows explanations in
  the open list. Width changes also refresh the stroke style
  (`update_piet_stroke_style`), which dashed lines depend on.

## Checked
- `cargo clippy --all-targets`: no warnings. `cargo test`: 58 app + 9
  engine tests pass. New: `widths_can_be_any_size` (remembered non-preset
  width, preset → slider/number, slider → number/presets, typing,
  out-of-range). The existing tool bar tests check the Rnote defaults
  (Modeled, Linear) and that old remembered choices still apply.
- The tool bar was drawn offscreen and measured: the pen's options need
  about 884 px, which fits next to the tool buttons in the default
  1200 px window (before trimming it was about 1100 px).

## Try with your pen
- Pen bar: pick each stroke model and pressure curve, write, and compare
  with Rnote.
- Drag the width slider and type a width like `3.5`; restart Vesper and
  check it is remembered.
- Same for highlighter, eraser and shapes.

## Release v0.2.0
U4 + U5 were merged (PR #1) and published as the **v0.2.0 pre-release**
with `vesper_0.2.0_amd64.deb`, built from a clean copy of main:
https://github.com/yuhari278/Vesper/releases/tag/v0.2.0
