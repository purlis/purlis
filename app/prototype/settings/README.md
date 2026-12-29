# PROTOTYPE: purlis's Settings (#10906)

Throwaway, never merged. **Round two is version C, and shows first**: General, Dispatch, Sandbox and
Pools, in the whole window of #10905 (its second round, version D: `frame=lifted`). Round one's A and B
(General, Dispatch, Sandbox) are beside it as they were, and so is today's. Labels, help, keys and the list of pages are the
app's own; every value, host, persona and workspace is invented. Everything is held in memory.

## Run it

    cd app && npm ci && npm run settings      # about a minute
    open prototype/dist/settings.html         # or double-click it: it is one file

The striped bar is not the product. It switches C (⌥1), Today (⌥2), A (⌥3) and B (⌥4), the page, the theme,
how long a save takes and whether the next one is refused, and each open choice. ⌥0 hides it.
Every switch is in the address too: `settings.html?v=b&page=project.dispatch&theme=light`.

| | C Round two | A Column | B Sheets and margin |
|---|---|---|---|
| Help | under the name | under the name | in the margin, beside its row |
| Groups | each a sheet, a thin line between rows | space alone | each a sheet, a line between rows |
| Width | 640, centred | 764, from the start edge | 560, and 256 of margin, centred |
| Control | one column 240 wide | one column 240 wide | at the row's end, as wide as its words |
| Limits | rows, for whom the picker names | a table, by level | rows, by limit, exceptions under each |
| Pages | one level at a time | one level at a time | all of them in one list |

C's one rule: a group is one sheet; a row is a name with its help under it, and one control in the
column; what is not one control goes under the name, across the sheet; a sheet never holds a sheet.

## Files

- `data.ts`: the pages, as data. `state.ts`: what is set, saving, refusals, Undo.
- `parts.tsx`: a setting's row. The same markup in A and B: `settings.css` and `places.css` place it.
- `blocks.tsx`: limits, grants, hosts, what a project expects. `Settings.tsx`: the list, the search, a page.
- `main.tsx`: the window round it, the warning in Asks, the striped bar. `versions.ts`: the choices.
- `two/`: round two. `rows.tsx` is its row, `pages.tsx` every page as a list of sheets and rows (which the
  search reads too), `limits.tsx`, `pools.tsx`, `find.ts` the search, `Round.tsx` the page round them.
- `mend.mjs [a|b|c]`: each mending of round one's score, failing on A and B and holding on C.
  `wcag.mjs <folder>`: axe over C's pages in every theme. `measure.mjs`: name to control, and height.
- `look.mjs`: pictures, and with `AXE=1` the WCAG 2.2 AA check. `press.mjs`: presses through it all.

Outside this folder: `whole/` lets an ask be about the project and draw its own card, and `more.ts`
gives today's Dispatch page the same limits and grants, which it had no answers for.
