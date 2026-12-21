# U15: Paste no longer gets stuck in Text, colours for selected text

You reported three things:
1. After pasting, the note got stuck in the Text tool even though the
   tool bar showed another tool.
2. The Select tool doesn't need the colour row.
3. You wanted to change the colour of text by selecting it and picking a
   new colour.

For the colour row you chose: keep recolouring selected strokes, but
behind one small button. After pasting text: stay in the tool you had.

Same branch as U14: `tidy-ups`.

## 1. Paste no longer gets stuck in Text
**What happened:**
1. Pasting text (from another app) made a text box, and the note
   switched to the Text tool behind the scenes.
2. The tool bar only followed a switch to Select (pasted strokes), not to
   Text, so it kept showing, say, the Pen.
3. Clicking Pen did nothing, because the bar thought Pen was already
   chosen.

So the note stayed in Text until you picked a different tool first.

**Now:**
- Pasting text with any tool other than Text makes the text box and you
  keep your tool. With the Text tool, the text still goes into the text
  box you're editing.
- Whenever the note switches tools by itself (pasting strokes or
  importing a picture selects them with Select), the tool bar now
  follows. That covers every tool, not only Select, so the bar and the
  note can't disagree any more.
- The bar follows the tool you chose, not a temporary one: turning the
  pen around to its eraser end doesn't change the bar.

## 2. Select: one recolour button
The row of 8 colours is now a single button (colour picker icon,
"Recolor the selected strokes"). Its popup has the same colours plus a
custom colour, and it closes after you pick one.

## 3. Colour selected text
In a text box, select some text and click a colour in the Text tool's
bar: the selection gets that colour. This already worked for colours
that weren't highlighted in the bar.

**The bug:** clicking the colour that was already highlighted (black at
first) did nothing, so the text kept its old colour. Now every click on
a colour applies it, also a click on the highlighted one. This applies to
every colour row: pen, highlighter, shapes and text.

## Tests
New:
- `selected_text_takes_the_clicked_color`: selects a word, clicks the
  highlighted black and then red, and checks the word gets that colour.
  It failed before the fix.
- `paste_keeps_the_tool_bar_and_the_note_in_step` covers:
  - pasting with the pen keeps the pen;
  - pasting with Text goes into the box;
  - pasted strokes show Select in the bar, and choosing Pen again works.
- `engine_tools_map_to_bar_tools`.

Changed: `pasted_text_becomes_a_text_box` now expects the pen to stay.

All 91 app tests and 23 engine tests pass, and clippy is clean. I also
looked at a screenshot of the new Select bar.

**Not tested by me:** pasting with a real clipboard from another app,
and the colour popup with a real mouse or pen.
