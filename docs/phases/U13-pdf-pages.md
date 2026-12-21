# U13: PDF page range, layout choice, and Edit Pages

You asked for three things:

1. Choose which pages of a PDF to import.
2. Choose whether the note is infinite or has pages.
3. A page manager: rearrange pages, insert a blank page or other pages
   in the middle, and remove pages.

You picked these answers:
- The manager works on the note's pages, and your writing moves with
  them.
- It is a mode in the same tab.
- It shows a grid of small page pictures.
- It can insert a blank page, pages from another PDF, a copy of a page,
  or a picture as a page.
- A quick "add a blank page after the current page" sits in the Page
  popover.

Branch: `pdf-pages`, started from `debug-review` (not merged yet).

## Importing a PDF
**Import PDF or Picture…**, or dropping a PDF on the canvas, now asks
first:

- **From page / To page**: the range to import. Pages are counted from 1,
  and "from" can never come after "to".
- **Layout**: **Pages** or **Infinite canvas**.
  - For a new note it starts at Pages.
  - For a note that already has writing it starts at that note's
    current layout. Choosing the other one changes the note's layout.
  - In an empty note the note's pages take the PDF's page size either
    way. On an infinite canvas the PDF pages sit one under the other with
    room around them.

A note that already has writing gets the PDF pages after its last
written page. Each PDF page is now shrunk to fit on a note page when it
is taller than the note's page (for example a receipt), and centred.
Before, a tall page ran into the next page.

## Edit Pages
**Page popover → Edit Pages…** swaps the canvas for small pictures of
all pages. The page you were looking at starts selected.

- **Drag** a page onto another one to move it. Dropping on the left half
  puts it before that page, the right half after it. If the page is
  selected, all selected pages move together.
- **← / →** move the selected pages one place earlier or later.
- **Copy** puts copies of the selected pages right after them, with what
  is written on them.
- **Delete** (the button or the Delete key) removes the selected pages.
- **Insert ▾** adds pages after the selected page, or at the end:
  - Blank Page
  - Pages from PDF…: asks for the page range, then fits the pages to the
    note's pages.
  - Picture as a Page…: as large as fits, centred.
- **Done** or Escape goes back to writing. Double-clicking a page goes
  back to writing at that page.

Every change is one undo step, and Ctrl+Z works while the pages are
shown (the pictures update).

On an infinite canvas there are no pages, so Edit Pages offers
**Switch to Pages** instead.

## Add Page After This One
In the Page popover. It adds a blank page after the page in the middle of
the view, and a message says which page number it got.

It replaces "Add Page / Remove Last Page", which only worked with "Fixed
number of pages". Removing pages is now done in Edit Pages, where you
can remove any page, not only the last.

## How it works
In the engine (`engine/pages.rs`), a page is a strip as tall as the
note's page. A stroke belongs to the page its middle is on, so a PDF
page and the writing on it move together. A new page order is a list:
"page 3, page 0, blank, page 0 again, …".
- A page listed once moves (its strokes are shifted).
- A page listed twice is copied.
- A page left out is deleted.

The page pictures are drawn in the background, at your screen's
sharpness.

**One limit:** the note's height is not in the undo history. After you
undo a page change, a note with a fixed number of pages grows back to
fit what is on it, but it does not shrink. Undoing "insert a blank page
at the end" therefore keeps that empty page; delete it in Edit Pages if
you don't want it.

## Tests
New tests (all pass, plus the 87 app and 21 engine tests from before;
clippy is clean):
- Engine:
  - pages move with their writing
  - copy, blank and remove together
  - undo brings deleted pages back
  - inserted pages push the rest down
  - a picture fills its page
  - no page editing on an infinite canvas
- App:
  - page range from the dialog
  - PDF pages fit on the note's pages
  - the move, copy and delete orders
- A real window (`edit_pages_in_a_window`):
  1. A 3-page PDF with writing.
  2. Open Edit Pages, move the written page later (the writing goes
     with it).
  3. Delete it, then undo (the grid shows 3 pages again).
  4. Done.
  5. Add Page After This One.

I also looked at screenshots of the import dialog and of Edit Pages,
using a sample note in a scratch folder.

**Not tested by me:**
- Dragging pages with a real mouse or pen (the drop code computes the
  same order that the tests check).
- The file pickers for "Pages from PDF…" and "Picture as a Page…".

## Suggestions
- The pen tool bar stays visible in Edit Pages, but does nothing there.
  It could be hidden while you edit pages.
- Password-protected PDFs still can't be imported (no password prompt
  yet).
