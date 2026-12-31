# A list of numbers goes on past a line break, naming its numbers and joining no words, 2026-12-21

Amends [ADR 0132](../0132-a-pane-link-a-program-broke-at-the-panes-edge-is-read-on-only-where-it-plainly-goes-on.md)
for #10155 (milestone M73, Links in a pane). The steward's choice.

A pane links every number of a list (`chats 125, 719, 582`, `PRs 7949 and 7969`), each one a
candidate of its own whose kind comes from the list's word. A harness that wraps its own words
(Claude Code among them) breaks such a list at a blank: `chats 125, 719,` ends one row short of the
edge and `582` opens the next. No row reaches the edge, so item 1's rules never join them, and a
row that opens with `, ` reads as an item of its own. Read so, 582 would be a number with no word.

**The decision.** A line goes on with a list from the line before it where both hold:

- the line before, past its last list's last number, holds nothing but a separator (`,`, `and`,
  `, and`, `or`, `&`, `/`), or it ends on the number and this line opens with a separator;
- this line, past the blanks it opens with, starts with that number or separator. Its numbers are
  read as the list's (`chat 582`, `#7949`, `!7949`) up to the first thing that is no separator
  and no number.

This reads across any line break the program wrote on the normal screen, without item 1's rules
(the edge, the indent, an item's marker), because it joins no words. Each number is drawn over its
own cells, on its own row, and is handed to the core as any other candidate, not marked joined.
The cost of reading wider is a kind given to a number the program did not mean in the list: `PRs
12 and` then `3 tests pass` makes 3 a pull request's number. A chat's number no chat had stays
quiet, so the cost falls on issue and request numbers, which open the forge's page, and on a line
that opens with a number after a list that ends open.

It is never read on the alternate screen, never into a numbered list's item (`1. ` or `12) `
opening the row), never where the line before was cut, and never more than 24 rows back. A list
read so goes on again into the line after it.

**Item 2 still holds for a number cut by the edge.** `chats 125, 7` at the edge and `19, 582`
below join no digits: `chat 7` is the edge's number, and the list ends there, as `#12` at the
edge never takes the digits below it.
