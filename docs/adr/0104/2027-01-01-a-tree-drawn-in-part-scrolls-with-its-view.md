# Amendment, 2027-01-01 (#11109): a tree drawn in part may scroll with its view

[A long tree draws only the rows in sight](2026-11-09-a-long-tree-draws-only-the-rows-in-sight.md)
gave the tree family `drawnInPart`, for a tree that is its own scroller. The Chats list is not: its
view scrolls, and holds the head and each group's name over the rows. It drew every row, so 500
chats were 500 rows in the page.

**`drawnInPart="view"` draws such a tree in part too.** It is the same `Virtualizer`, with a small
layout over React Aria's `ListLayout` (`app/src/ui/tree/inView.ts`):

- **It is one tree for every length.** Up to `wholeUpTo` rows, every row is in the page; past it,
  the rows in sight and a few beside them. A list that grows or shrinks over it only has rows come
  into the page or leave it. Two trees, one drawn whole and one in part, were tried first: each
  crossing drew the list anew, and its place, its focus and its open reports went with the old one.
- **Every row has a place from the first draw**, at its measured height or, before that, at the
  least height the stylesheet gives a row. React Aria places only the rows near the sight.
- **The rows in sight stay put** when a row above them is measured taller than it was taken to be:
  the view is scrolled by the difference in the same frame.
- **The rows stand and are painted where a whole tree has them**, and a group's name is held under
  the view's head. `tree.css` takes three things of React Aria's off for that: the rows' widths in
  whole pixels, their containment, and the pointer being off while the view scrolls.
- **→, ←, the Tab stop and a row asked for by its key** (`reach`) are answered from the tree's rows
  as data, since the row may not be in the page.

A tree that is its own scroller (`drawnInPart`) is unchanged.

**The Chats list uses it, with every row in the page up to 100.** That is most lists: a search of the
page finds each chat, and a screen reader reads the list through.
