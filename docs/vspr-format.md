# The `.vspr` note format (version 1)

A Vesper note is one `.vspr` file. It is an ordinary **zip** archive, so
any zip tool can open it and look inside. The program's own description of
the format is `crates/vesper-notefile/src/schema.rs`; this page explains it for people.
**Keep the two in step.**

## What is inside the zip

| Entry | Stored as | Contents |
|---|---|---|
| `mimetype` | first entry, **not compressed** | the text `application/x-vesper-note` |
| `note.json` | compressed | the note: page setup, and every stroke, shape and text |
| `images/1.svg`, `images/2.svg`, … | compressed | SVG drawings, e.g. pages of an imported PDF |
| `images/3.png`, … | not compressed (PNG already is) | pictures |

Because `mimetype` comes first and is not compressed, its text always sits
at byte 38 of the file. File managers use that to recognise a note even
without the `.vspr` ending (`packaging/linux/io.github.yuhari278.Vesper.xml`).

Pictures and drawings are numbered in the order they appear in
`note.json`; a picture is referenced by its name (`"file": "images/2.png"`).

## `note.json`

```json
{
  "format": "vesper-note",
  "version": 1,
  "saved_by": "Vesper 0.1.0",
  "page": {
    "layout": "fixed_pages",
    "size": [793.701, 1122.52],
    "dpi": 96.0,
    "border_color": [0.6, 0.6, 0.6, 1.0],
    "show_borders": true,
    "show_origin": false,
    "background": {
      "color": [1.0, 1.0, 1.0, 1.0],
      "pattern": "lines",
      "pattern_size": [32.0, 32.0],
      "pattern_color": [0.6, 0.8, 1.0, 1.0]
    }
  },
  "bounds": {"x": 0.0, "y": 0.0, "width": 793.701, "height": 2245.039},
  "view": {"offset": [0.0, 300.25], "zoom": 1.0},
  "items": [
    {
      "layer": "ink",
      "type": "pen",
      "style": {"kind": "smooth", "width": 2.0, "color": [0, 0, 0, 1], "fill": null,
                "pressure": "linear", "line": "solid", "cap": "rounded"},
      "path": [[10.0, 20.0, 0.5], [30.1, 25.5, 0.75], [40, 30, 50, 35, 1.0]]
    }
  ]
}
```

### Units
- Positions and sizes are in **pixels at 96 dpi** (A4 is 793.701 × 1122.52),
  with y going **down**. (0, 0) is the top left of the first page.
- Colours are `[red, green, blue, alpha]`, each 0–1.
- A **transform** is `[a, b, c, d, e, f]` as in SVG's `matrix(…)`:
  x' = a·x + c·y + e, y' = b·x + d·y + f. `[1,0,0,1,e,f]` just moves by (e, f).
- Numbers are written with up to 3 decimals (finer than a pen tip).

### Top level
| Field | Meaning |
|---|---|
| `format` | always `"vesper-note"` |
| `version` | `1`. Vesper refuses a higher number with "saved by a newer version of Vesper" |
| `saved_by` | which program wrote it (only for people) |
| `page` | page setup, below |
| `bounds` | the area the note covers (`x`, `y`, `width`, `height`); grows as you write |
| `view` | where the window looked when saved: `offset` (note position at the window's top left) and `zoom`. Optional |
| `items` | everything on the note, bottom to top within each layer |

### `page`
| Field | Values |
|---|---|
| `layout` | `fixed_pages`, `continuous` (pages added below), `semi_infinite` (grows right and down), `infinite` |
| `size` | page width and height |
| `dpi` | the size's dots per inch (96) |
| `border_color`, `show_borders`, `show_origin` | page frame and origin marker |
| `background` | `color`, `pattern` (`none`, `lines`, `grid`, `dots`, `isometric_grid`, `isometric_dots`), `pattern_size`, `pattern_color` |

### Items
Every item has a `layer` and a `type`. Layers are drawn bottom to top:

| `layer` | What |
|---|---|
| `background` | PDF pages and other things behind everything |
| `picture` | inserted pictures |
| `highlight` | highlighter strokes: blended (multiply) with what is below, under the ink |
| `ink` | pen strokes, shapes and text. Optional `level` (a number) for sub-layers; left out when 0 |

#### `"type": "pen"` — a pen stroke
`style` (below) and `path`. `path[0]` is the start `[x, y, pressure]`
(pressure 0–1). Each next entry continues the line:
- 3 numbers `[x, y, pressure]`: a straight piece,
- 5 numbers `[cx, cy, x, y, pressure]`: a quadratic curve with control point c,
- 7 numbers `[c1x, c1y, c2x, c2y, x, y, pressure]`: a cubic curve.

#### `"type": "shape"`
`style` and `shape`, where `shape.kind` is one of:

| `kind` | Fields |
|---|---|
| `line` | `start`, `end` |
| `arrow` | `start`, `tip` |
| `rect` | `rect` (see *Rect* below) |
| `ellipse` | `radii` `[rx, ry]`, `transform` (centre and rotation) |
| `quadratic_curve` | `start`, `cp`, `end` |
| `cubic_curve` | `start`, `cp1`, `cp2`, `end` |
| `polyline` | `points` |
| `polygon` | `points` (closed back to the first) |

#### `"type": "text"` — a text box
| Field | Meaning |
|---|---|
| `text` | the text (UTF-8) |
| `transform` | its translation is the box's top left corner |
| `style.font`, `style.size` (points), `style.weight` (100–900, 400 normal, 700 bold), `style.italic`, `style.color` | the whole box's formatting |
| `style.max_width` | wrap width, or `null` for one line per paragraph |
| `style.align` | `start`, `center`, `end`, `fill` |
| `style.ranges` | formatting of parts, applied in order: `{"start": 0, "end": 5, "weight": 700}`. `start`/`end` are **byte** positions in the UTF-8 text; each range sets one of `font`, `size`, `weight`, `color`, `italic`, `underline`, `strikethrough`. Left out when empty |

#### `"type": "svg"` — an SVG drawing (e.g. a PDF page)
`file` (the zip entry), `size` (the drawing's own size), `rect` (where it
is on the note), and `text_lines` (below; left out when empty).

#### `"type": "bitmap"` — a picture
`file` (a PNG in the zip), `pixel_size` `[w, h]`, `rect` (where it is),
`image_rect` (its own frame, normally the same), `text_lines`.

The PNG's pixels have **premultiplied alpha** (each colour already
multiplied by alpha), the way Vesper keeps pictures in memory, so saving
loses nothing. Fully opaque pictures look the same either way; a
see-through picture looks darker in an ordinary image viewer.

#### Rect
`{"size": [w, h], "transform": […]}`: a `w` × `h` rectangle **centred on
(0, 0)**, then moved/rotated/scaled by `transform`.

#### Text lines (for the highlighter)
`text_lines` on a PDF page lists its lines of text in note coordinates:
`{"top": …, "bottom": …, "glyphs": [[left, right], …]}`, one `[left, right]`
per letter. The highlighter snaps to them.

### Styles
`style.kind` is one of:

| `kind` | Fields |
|---|---|
| `smooth` (the normal pen) | `width`, `color` (or `null`: no outline), `fill` (or `null`), `pressure`, `line` (`solid`, `dotted`, `dashed_narrow`, `dashed_equidistant`, `dashed_wide`), `cap` (`straight`, `rounded`) |
| `rough` (hand-drawn shapes) | `width`, `color`, `fill`, `fill_style` (`solid`, `hachure`, `zig_zag`, `zig_zag_line`, `crosshatch`, `dots`, `dashed`), `hachure_angle` (radians), `seed` |
| `textured` (pencil-like dots) | `width`, `color`, `density`, `dots` (`uniform`, `normal`, `exponential`, `reverse_exponential`), `pressure`, `seed` |

`pressure` is how pen pressure changes the width: `constant`, `linear`,
`square_root`, `cubic_root`, `quadratic`, `cubic`. `seed` fixes the random
look of rough and textured strokes (or `null`).

## Changing the format
So that old notes always keep opening:
1. Never rename or remove a field, and never change what one means.
2. A new field must be optional (`#[serde(default)]`), so files without it
   still load. Older Vesper versions ignore fields they don't know.
3. If a change can't follow these rules, raise `VERSION` in `schema.rs`
   and add an upgrade step for the older version in `notefile/mod.rs`
   (`from_bytes`), then update this page.

The tests in `src/notefile/tests.rs` guard this: `the_layout_stays_the_same`
fails if the JSON of a stroke changes, and the save/open tests check that
nothing is lost and the note looks the same pixel for pixel.

## Rnote notes
Vesper does not save `.rnote` files. *Import Rnote Note…* (or opening a
`.rnote` file) reads one with the engine's Rnote reader and opens it as a
new, unsaved note; saving it writes `Name.vspr` next to the original, which
is never changed.
