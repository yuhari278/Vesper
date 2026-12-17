# U10: Scroll bars, and scrolling that keeps up with long notes

You said scrolling a long note was very slow: each wheel click **moved
too little**, and a touchpad flick **stopped dead** when your fingers
lifted. You scroll with the mouse wheel, the touchpad, and the pen or a
finger. You also asked for scroll bars.

## What changed
1. **Scroll bars.** Thin bars, as in other GNOME apps, sit on the right
   and bottom edges of the page.
   - They show while the view moves (and briefly after opening a note),
     then fade after about a second.
   - With the pointer over a bar it widens and stays. Drag its handle to
     jump through the note, or click beside the handle to move a screen.
   - The bottom bar is hidden when there's nothing to scroll sideways
     (a page narrower than the window).
2. **The wheel moves twice as far.** One click moves 120 pixels instead
   of 60 (about an eighth of a screen).
3. **Flicks glide.** After a touchpad flick or a one-finger flick on a
   touch screen, the page keeps moving and slows down, like GNOME's
   lists. A quick flick at 2,000 pixels per second glides about 500
   pixels and stops in about a second. Touching the page, scrolling
   again, or grabbing a bar stops it. Ctrl+touchpad (zoom) doesn't glide.
4. **Preferences → Scrolling and touch → Scroll speed**: Slow, Normal,
   Fast (twice as far) or Very fast (three times). It changes the wheel
   and the touchpad, and applies at once in every tab. Normal is the
   120 pixels above.

Dragging with the pen's button or the middle mouse button still moves
the page exactly with the pointer, without gliding.

## Files
- `src/canvas/scrolling.rs` (new): the scroll bars, which follow the
  camera on every layout pass and move it when dragged; the glide; the
  scroll speed.
- `src/canvas/input.rs`: the wheel step comes from the speed setting.
  Touchpad scrolling uses GTK's kinetic mode (its `decelerate` signal
  starts a glide), and a one-finger touch flick glides too. Touching the
  page stops a glide.
- `src/canvas/mod.rs`: the canvas keeps its bars, its glide and its
  scroll speed, and updates the bars after each layout pass.
- `src/tabs.rs`: each tab holds the canvas with its bars.
- `src/settings.rs`, `src/preferences.rs`: the Scroll speed setting.
  Older settings files read as Normal.
- `src/theme.rs`: the bars' fade.
- `src/main.rs`, `src/window.rs`: `VESPER_SCREENSHOT_SCROLL=2000` (debug
  builds) scrolls before the screenshot, to check the bars.

No engine changes.

## Tests
- `the_scroll_bars_follow_the_view_and_move_it`: scrolling moves the
  handle and shows the bars; moving the handle moves the view.
- `nothing_to_scroll_sideways_hides_that_bar`.
- `a_flick_glides_a_quarter_of_its_speed_and_stops_soon`.
- `the_scroll_speed_setting_scales_the_wheel`.
- Looked at on screen: both bars on a long Rnote note and on the PDF note
  after scrolling, and the new Preferences row.
- Clippy clean; 76 app tests and 14 engine tests pass.

## ⚠️ Try it
- A touchpad flick and a finger flick: does the glide feel natural, too
  long or too short?
- Is Normal far enough per wheel click, or do you prefer Fast?
- Writing with the pen right at the window's right edge: the (invisible)
  bar there takes the pen for about 10 pixels. Tell me if that gets in
  the way.
