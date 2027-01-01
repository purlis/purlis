# Amendment, 2027-01-01 (#11109): a tree drawn in part may scroll with its view

[A long tree draws only the rows in sight](2026-11-09-a-long-tree-draws-only-the-rows-in-sight.md)
gave the tree family `drawnInPart`, for a tree that is its own scroller. The Chats list is not: its
view scrolls, and holds the head and each group's name over the rows. It drew every row, so 500
chats were 500 rows in the page.

**`drawnInPart="view"` draws such a tree in part too.** It is the same `Virtualizer`, with a small
layout over React Aria's `ListLayout` (`app/src/ui/tree/inView.ts`):

- **Every row has a place from the first draw**, at its measured height or, before that, at the
  least height the stylesheet gives a row. React Aria places only the rows near the sight.
- **The rows in sight stay put** when a row above them is measured taller than it was taken to be:
  the view is scrolled by the difference in the same frame.
- **The rows stand where a whole tree has them**, and a group's name is held under the view's head.
- **→, ←, the Tab stop and a row asked for by its key** (`reach`) are answered from the tree's rows
  as data, since the row may not be in the page.

A tree that is its own scroller (`drawnInPart`) is unchanged.

**The Chats list uses it past 100 rows.** Up to 100 it is drawn whole, as it was: that is most
lists, and every row is then in the page. The count is of every row in the scope, folded and
filtered out ones included, so neither a fold nor the filter changes how the list is drawn. It
changes only while neither the pointer nor the keyboard is in the list.
