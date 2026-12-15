# Vendored Rnote engine

- Source: https://github.com/flxzt/rnote
- Tag: **v0.14.2** (commit 8cac558fa73ee63d958cec05124ea2fdbd7d608d, 2026-05-01)
- Crates copied: `rnote-engine`, `rnote-compose` (license GPL-3.0-or-later)
- Removed: meson build files (we build with plain cargo)

## Our patches
Every change we make to these crates is listed here, so upgrading to a newer
Rnote release is a deliberate merge. In the code, every patch is marked with
a `Vesper:` comment (search for it). To see the exact difference, compare
with a checkout of the tag above (`diff -ru <rnote>/crates/rnote-engine crates/rnote-engine`).

| Date | Crate / file | Change | Why |
|------|--------------|--------|-----|
| 2026-12-15 | engine `engine/rendering.rs` (`draw_to_gtk_snapshot`, `highlighter_pen_active`) | Draws paper + PDF/pictures, then all highlights (and the highlight being drawn) inside a `gsk` **multiply** blend, then the ink on top | M4b: highlights must not hide PDF text, overlaps must not get darker, ink stays on top |
| 2026-12-15 | engine `store/render_comp.rs` (`draw_strokes_to_gtk_snapshot`, `has_highlighters_in`, `layer_of`) | Drawing takes a filter on the stroke layer | M4b: lets the screen draw highlights separately |
| 2026-12-15 | engine `engine/strokecontent.rs` (`highlighters`, `gen_image`, `draw_to_cairo`) | Stroke content remembers which strokes are highlights (`inkpad_highlighters`, ignored by Rnote); cairo drawing groups highlights with **multiply** (SVG: see-through fallback, SVG renderers don't support it); new `gen_image` draws straight to a picture | M4b: same look in exports (PDF, PNG, JPEG) and the clipboard as on screen |
| 2026-12-15 | engine `store/stroke_comp.rs` (`stroke_content_for`, `cut_stroke_content`, `insert_stroke_content`); removed unused `get_strokes_arc` | Copy/cut/export carry the highlight flags; paste puts highlights back in the highlighter layer | M4b: pasted highlights would otherwise cover text |
| 2026-12-15 | engine `engine/export.rs`, `pens/selector/mod.rs` | Page/selection/thumbnail pictures and the clipboard PNG are made with `StrokeContent::gen_image` instead of SVG → picture | M4b: the SVG step lost the multiply blend (pages came out black) |
| 2026-12-15 | engine `pdftext.rs` (new), `lib.rs`, `Cargo.toml` (`kurbo013` = kurbo 0.13, the version hayro uses) | Reads the text lines of PDF pages (letter boxes via hayro) and snaps a finished highlight to them | M4b: OneNote-style highlighter |
| 2026-12-15 | engine `strokes/vectorimage.rs`, `strokes/bitmapimage.rs`, `strokes/stroke.rs` | Image strokes get `text_lines` (saved as `inkpad_text_lines`, ignored by Rnote), filled on PDF import | M4b: snapping needs the text positions, also after reopening a note |
| 2026-12-15 | engine `pens/brush.rs` | On pen-up, a marker stroke over PDF text becomes neat rectangles (`pdftext::snap_highlight`); Alt keeps it freehand | M4b: snapping |
