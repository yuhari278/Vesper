# Vesper's engine

`crates/vesper-engine` (strokes, pens, drawing, import/export) and
`crates/vesper-compose` (shapes, pen paths, styles) are Vesper's own engine.

- **Origin:** a copy of Rnote's `rnote-engine` and `rnote-compose`,
  https://github.com/flxzt/rnote, tag **v0.14.2** (commit
  8cac558fa73ee63d958cec05124ea2fdbd7d608d, 2026-05-01).
- **License:** GPL-3.0-or-later, like Rnote. Vesper is GPL too, and the
  Rnote authors stay listed as authors (`Cargo.toml`).
- **Since 2026-12-16 (phase U2)** the engine is no longer "Rnote plus
  patches": Vesper changes it freely and does not follow Rnote's updates.
  An improvement from Rnote can still be copied over by hand.
- **Notes are not saved in the engine's format any more** (phase U3): Vesper
  writes its own `.vspr` files (`src/notefile/`), so changing the engine
  can't break saved notes. The engine still reads `.rnote` files, for
  *Import Rnote Note*.

## Changes compared with Rnote v0.14.2
Changed code is marked with a `Vesper:` comment (search for it). The exact
difference: `diff -ru <rnote checkout>/crates/rnote-engine crates/vesper-engine`.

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
| 2026-12-16 | both crates, `Cargo.toml` | Renamed to `vesper-engine` / `vesper-compose` (version 0.1.0); `.rnote` files written by tests still say Rnote 0.14.2 (`rnoteformat::RnoteFile::SEMVER`) | U2: the engine is Vesper's own now |
| 2026-12-16 | engine `audioplayer.rs` (removed), `engine/mod.rs`, `engine/config.rs`, `pens/brush.rs`, `pens/typewriter/` | Removed pen sounds (and the `rodio` audio library, 21 MB of sound files); `install_config` takes no data folder | U2: Vesper never played them; one dependency less on Windows and Linux (no ALSA) |
| 2026-12-16 | engine `fileformats/xoppformat.rs` (removed), `engine/snapshot.rs`, `engine/export.rs`, `engine/import.rs`, `strokes/stroke.rs`, `utils.rs` | Removed Xournal++ `.xopp` import/export (and `roxmltree`) | U2: not offered in Vesper |
| 2026-12-16 | both crates | Removed the command-line (`clap`) options and meson build files; the 4 Rnote text fonts moved to `data/fonts` | U2: unused |
| 2026-12-16 | engine `image.rs`, `strokes/textstroke.rs` | Two small clean-ups that newer clippy asks for | U2 |
| 2026-12-16 | engine `store/chrono_comp.rs` (`ChronoComponent::new`, `t`) | Made public | U3: the `.vspr` format saves the drawing order |
| 2026-12-16 | engine `store/render_comp.rs` (`regenerate_stroke_rendering_in_viewport_threaded`, split out of `regenerate_rendering_in_viewport_threaded`), `engine/mod.rs` (`UpdateStrokeWithImages`) | When a stroke's background drawing arrives, it is checked against the current view and drawn again if it doesn't cover it (or if it was thrown away because the zoom changed) | U3 (bug also in Rnote): a view change while a stroke was being drawn was skipped, so strokes stayed half-drawn after opening a note until you scrolled |
| 2026-12-16 | engine `pens/brush.rs` (`Straight`, `straight_line_end`, `finish_stroke`) | Holding Shift while writing makes the stroke a straight line from where the pen went down to the tip, at the firmest pressure so far; within 3° of a multiple of 15° it snaps onto it. Finishing a stroke is one shared function now | U4: straight lines |
| 2026-12-16 | engine `replay.rs` (new), `engine/mod.rs` (`Engine::replay`), `engine/rendering.rs` (`draw_replay_partial_to_gtk_snapshot`), `store/render_comp.rs` (`draw_strokes_to_gtk_snapshot` filter also gets the drawing order) | Ink replay view: the screen shows only highlights and ink written before a point, plus the stroke being written, cut short. Only the screen; the note, exports and saving are unchanged | U4: ink replay |
| 2026-12-17 | engine `engine/mod.rs` (`Engine::sync_pen_with_config`) | Re-arms the pen in use when the shared config's pen style changed through another engine | U6: one engine per tab, sharing the pen settings (the current tool is stored in them) |
| 2026-12-16 | engine `store/stroke_comp.rs` (`lasso_holds`, used by `strokes_hitboxes_contained_in_path`) | The lasso picks a stroke when the corners of its boxes are inside the lasso (point-in-polygon), instead of `geo`'s polygon-in-polygon test | U8: that test is undefined for a lasso that crosses itself and for flat boxes (it printed "invalid ring" / "no winding order" warnings), and slow for big selections |
| 2026-12-16 | engine `pens/pensconfig/brushconfig.rs` (`TextMark`, `BrushConfig::text_mark`, saved as `vesper_text_mark`), `pdftext.rs` (`snap_highlight` takes the mark, `text_mark_bar`), `pens/brush.rs` | The highlighter can underline or strike through PDF text: the snapped pieces become thin solid lines under the letters or through their middle, in the ink layer (on top, not blended); the drawn stroke is removed, all one undo step | U8: underline / strike-through |
| 2026-12-16 | engine `pens/tools/laser.rs` (`Trail`) | Each laser trail fades on its own, one second after the pen lifts | U8 (behaviour from Rnote): all trails shared one fade, and drawing a new trail brought the fading ones back |
| 2026-12-16 | engine `pens/pensconfig/brushconfig.rs` (`TextSnap`, saved as `vesper_text_snap`), `pens/brush.rs` (`snaps_to_text`) | The highlighter snaps to PDF text automatically (Alt: free) or only while Shift is held | U8: your choice in Preferences |
| 2026-12-16 | engine `camera.rs` (`Camera::set_offset`) | With pages (not the infinite canvas), a page narrower than the view stays in its middle sideways at any window size and zoom | U8: Rnote centred the page only when the window opened, then pinned it to the left (e.g. after maximising) |
| 2026-12-16 | engine `store/mod.rs` (`import_history_entry`, `changed_strokes`), `store/keytree.rs` (`remove_with_key_and_bounds`), `engine/mod.rs` (`undo`, `redo`) | Undo/redo draw again only the strokes that differ (not the same `Arc`) and update the rtree for those only (rebuilt when over 64 changed); they check the view once instead of twice | U9: Rnote drew every stroke again on each undo (356 strokes, 18 ms in a real note; PDF pages too) |
| 2026-12-16 | engine `store/render_comp.rs` (`KEEP_RENDERING_MARGIN_FACTOR`) | Strokes up to one view size beyond the view keep their drawing instead of dropping it | U9: scrolling back drew them all again |
| 2026-12-16 | engine `camera.rs` (`Camera::ZOOM_TIMEOUT`) | The page is drawn sharp 200 ms after the last zoom step, not 400 ms | U9: zoom felt slow to sharpen |
| 2026-12-16 | engine `engine/mod.rs` (`Engine::rendering_pending`) | How many strokes are being drawn or wait to be drawn in view | U9: for the speed test |
| 2026-12-17 | engine `engine/mod.rs`, `engine/rendering.rs` (`content_rendered_viewport`, `forget_content_rendered_viewport`) | The engine remembers the view the strokes were last rendered for, whoever asked (canvas, undo, edits); the canvas renders again when the view leaves it | U12: the canvas remembered only its own renders, so a stroke changed just off screen (e.g. by redo) stayed undrawn or out of date when scrolled into view |
| 2026-12-17 | engine `engine/mod.rs` (`EngineTask::UpdateStrokeWithImages` carries the `stroke`), `store/render_comp.rs` (`is_stroke`) | A finished stroke drawing is shown only if the stroke hasn't changed since it started (same `Arc`); otherwise the stroke is drawn again | U12: when undo or a move changed a stroke while it was being drawn, the old drawing was taken and the new one thrown away, so the stroke showed its old shape or place |
| 2026-12-17 | engine `store/render_comp.rs` (`regenerate_rendering_in_viewport_threaded`) | On a view change only strokes near the view (from the rtree) or still drawn are checked; far undrawn strokes are skipped without working out their bounds | U12 speed: ~2 ms of main-thread work per undo, redo, zoom or scroll in a 2,000-stroke note (Tutorial: undo 2.2 → 0.4 ms, zoom 7.2 → 2.7 ms); same strokes redrawn |
| 2026-12-21 | engine `engine/pages.rs` (new: `PageSource`, `pdf_info`, `Engine::{has_pages, page_count, page_top, current_page, page_thumbnails, rearrange_pages, insert_pages, generate_picture_page}`) | Pages of a paged note as a list: move, copy, remove, add blank pages, insert strokes (PDF pages, a picture) at a page; a stroke belongs to the page its middle is on; one undo step each | U13: Edit Pages and the PDF page range |
| 2026-12-21 | engine `engine/mod.rs` (`undo`, `redo` call `grow_pages_to_content`) | With a fixed number of pages, undo/redo add pages back when content is below the last page | U13: the note's height isn't in the history, so undoing "delete page" left strokes below the note |
| 2026-12-21 | engine `store/chrono_comp.rs` (`layer_of`, moved from `render_comp.rs`, now returns `Option`) | A stroke's layer, for copies of a page that keep each stroke's layer | U13 |
