# PROTOTYPE: purlis's Settings (#10906)

Throwaway, never merged. Three real pages of Settings (General, Dispatch, Sandbox) in the whole
window of #10905 (its second round, version D: `frame=lifted`), in two versions beside today's. Labels, help, keys and the list of pages are the
app's own; every value, host, persona and workspace is invented. Everything is held in memory.

## Run it

    cd app && npm ci && npm run settings      # about a minute
    open prototype/dist/settings.html         # or double-click it: it is one file

The striped bar is not the product. It switches Today (⌥1), A (⌥2) and B (⌥3), the page, the theme,
how long a save takes and whether the next one is refused, and each open choice. ⌥0 hides it.
Every switch is in the address too: `settings.html?v=b&page=project.dispatch&theme=light`.

| | A Column | B Sheets and margin |
|---|---|---|
| Help | under the name | in the margin, beside its row |
| Groups | space alone | each a sheet, a line between rows |
| Width | 764, from the start edge | 560, and 256 of margin, centred |
| Control | one column 240 wide | at the row's end, as wide as its words |
| Limits | a table, by level | rows, by limit, exceptions under each |
| Pages | one level at a time | all of them in one list |

## Files

- `data.ts`: the pages, as data. `state.ts`: what is set, saving, refusals, Undo.
- `parts.tsx`: a setting's row. The same markup in A and B: `settings.css` and `places.css` place it.
- `blocks.tsx`: limits, grants, hosts, what a project expects. `Settings.tsx`: the list, the search, a page.
- `main.tsx`: the window round it, the warning in Asks, the striped bar. `versions.ts`: the choices.
- `look.mjs`: pictures, and with `AXE=1` the WCAG 2.2 AA check. `press.mjs`: presses through it all.

Outside this folder: `whole/` lets an ask be about the project and draw its own card, and `more.ts`
gives today's Dispatch page the same limits and grants, which it had no answers for.
