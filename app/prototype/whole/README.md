# The whole window, calm

**Prototype (#10905), throwaway: never merged, nothing under `app/src` changed.** One question: what does the whole
window look like with the decisions of #10899, #10902, #10903, #10912 and #10900 applied?

In `app/`, with `node_modules` there (`npm ci`):

```
npm run window
```

It opens the mix (`v=m`): `http://localhost:4788/window.html`. To open the page already built, without building:
`npm run window:built`. The striped bar at the foot is not part of purlis.

| Press          | What it does                                                |
| -------------- | ----------------------------------------------------------- |
| ⌥1 … ⌥6        | The mix, round two (D), Today, A, B, C                      |
| ⌥7 … ⌥9        | What is selected: A, B, C                                   |
| ⌥0             | The striped bar away, and back                              |
| Mix parts      | Any part of one version in another                          |
| An ask arrives | The hand hops, and the pane in front gets its floating line |

In the address: `v` (`m`, `d`, `a`, `b`, `c`; Today is `?look=today`), `scene` (`busy`, `calm`, `one`, `empty`), `theme` (`dark`, `light`,
`dark-high-contrast`, `light-high-contrast`, `custom`), and any part by its key in `versions.ts`, as
`?v=a&buttons=bar&accent=workspace`.

## The mix (m), and its parts

Each part is in files of its own, with few places that call it, so that it can be taken by itself. The switch is a key in the
address and a choice on the bar; the first value is the one recommended.

| Part                      | Files                                  | Called from                             | Switch                                       |
| ------------------------- | -------------------------------------- | --------------------------------------- | -------------------------------------------- |
| Selection, rows, squares  | `pick.css`, `pick.tsx`                 | `Shell.tsx`, `Chats.tsx`                | `pick`, `pitch`, `icons`, `tight`            |
| Icons at both ends        | `ends.tsx`                             | `Shell.tsx`                             | `low`                                        |
| The sign for working      | `calm/Working.tsx`, `calm/working.css` | `calm/Shape.tsx`, `Work.tsx`            | `work`: `ring`; `light`; `line`              |
| Letters in a 16 px square | `calm/letters.css`                     | two attributes in `calm/parts.tsx`      | with `icons=16`                              |
| Tooltips                  | `tips.css`, `tips.ts`                  | `main.tsx`, a delay in `vite.config.ts` |                                              |
| Tabs                      | `Tabs.tsx`, `tabs.css`                 | `Work.tsx`                              | `tabs`: `join`; `inside`; `head`; `as` (D's) |
| Joints                    | `joints.css`                           | `data-joints` in `Shell.tsx`            | `line`: `grey`; `accent`                     |

- **Working.** A ring at the mark. In lists and tabs it breathes, in the front pane's head and a pressed button it turns, all
  on one clock. Idle has no mark; stuck is "!", since "?" reads as a question to you.
- **Letters.** One, 12 px bold; two only where two personas begin with the same one. A letter stands still in every state.
- **Tabs.** The open tab is the top of the frame: one line runs up, round it and on. In a split it holds the marks of its
  panes, and joins the frame whichever pane is in front. Only the open tab has a cross.
- **Joints, in one sentence.** The desk is one ground with no line on it, and one line goes round the work and the tab that
  opened it, the same line that goes round the row you chose. Two panes have a quiet line between them, one ground, and the
  head says which is in front.
- **The line stays grey.** In the workspace's colour a chosen row looks as if the keyboard were on it.

For the tabs, in the address: `panes=1|2|4`, `many=20`, `pages=1` (a file, a note, a diff). Sheets: `sheet=1` every state of
the selection, `sheet=working`, `sheet=signs` the rail's icons.

```
node prototype/whole/prove.mjs      the selection, names, details, the lower part, the rail, the accent
node prototype/whole/working.mjs    the sign: its cost at 16 and 200, in step, still when asked to be
node prototype/whole/tabchecks.mjs  the tabs, in each of the three ways
node prototype/whole/pictures.mjs <folder> 2 "<name>?<query>"
```

`second.mjs`, `press.mjs`, `names.mjs` and `wcag.mjs` run on the mix; `V=d` before them runs them on round two.

## Round two (D)

C with one bar for both, and the five faults of round one mended. Its switches, under Mix parts and in the address:

| Switch  | Values (the first is what D shows)                                                   |
| ------- | ------------------------------------------------------------------------------------ |
| `frame` | `lifted`: panes apart, each with its line; `shared`: one frame, one line between two |
| `work`  | `none`: no block, only the lit mark; `quiet`: a grey block; `lit`: today's white     |
| `count` | `true`: the hand's true number; `nine`: 9+                                           |
| `marks` | `out`: letters whole beside every shape; `in`: round one's                           |

Under 1200 px the pane in front keeps 60 columns, above it every pane keeps 40; a pane with no room is an icon at the
side. Rest on a chat, or reach it by keyboard, for its card. ⌘K has Tile all, Hide the projects, Pin this tab and Clear
finished.

```
node prototype/whole/second.mjs     what only D has, pressed, hovered, by keyboard, at three widths
node prototype/whole/second.mjs mending   what the score asked for, a step for each point
node prototype/whole/names.mjs      how many names in Chats are cut, at 1024, 1280, 1440 and 1920
node prototype/whole/press.mjs d    the steps of round one, on D
node prototype/whole/wcag.mjs       axe at WCAG 2.2 AA, five looks, four states each
node prototype/whole/marks.mjs <folder>   that no letter loses ink to a shape
```

### The last mending

After the score of D. Only D has it; A, B and C are as they were.

- Stop everything stands at the left end of the status bar: one press, no question (ADR 0071). Stopped, it is
  "Stopped · Start again", filled and not red. No chat starts until then.
- After an answer the keyboard is on the next ask, in this scope or the next that has one, then in another project. For
  0.4 s after an answer nothing is answered, so two fast presses answer one ask. After Close or Stop it is in the pane in front.
- A split that would hide a pane is refused, with the reason and the other way.
- A hand's number is what waits under it. Red is only a hand, and "?" or ✕ on a chat's own mark.
- The search's choices push the list down. The left column is 280 px from 1600 wide; a level is 8 px in under 1200.
- ⌘K has Close this pane, and Stop this chat and everything under it (also in the row's ⋯).

`DIST=<folder of another build>` before any script runs it on that build: on round two's, every mending's step fails.

## The versions of round one

|               | A Sheets                           | B Two floors                                          | C Stage                                        |
| ------------- | ---------------------------------- | ----------------------------------------------------- | ---------------------------------------------- |
| Ground        | Rounded sheets on a darker desk    | One flat ground, lines only between panes             | Only the pane in front is a sheet              |
| Rail          | Projects, then a bar of views      | One bar holds both: views on top, projects under them | 36 px; names slide out on hover or focus       |
| Head of Chats | Title, + and ⋯, field under it     | The field is the head                                 | One line; the field takes its place on a press |
| Side column   | One view, full height              | A second view in the lower third                      | One view, full height                          |
| Pane head     | Name                               | Name, and what the chat does                          | Name; none where the tab says it already       |
| Pane buttons  | Front pane always, others on hover | Every pane, always                                    | One set beside the tabs, for the pane in front |

## Keys

⌘K does anything by name. ⌘⇧I opens Asks. ⌘J puts the lower view away and back. F6 and ⇧F6 go from place to place. In a
tree the arrows move and fold, Enter opens, ⇧F10 opens the menu. A terminal takes typing, and Enter makes its chat work
for a moment. A handle moves with the arrows or a drag; two presses put it back.

## Pictures and numbers

```
npm run window:shoot -- --v a --scene busy,calm --theme dark,light
npm run window:count -- --v a --scene busy
node prototype/whole/look.mjs <folder> "name?v=c&theme=light#<css to press>#key:Enter"
```

After a change, build again: `npm run window:shoot -- --v a --rebuild`.

## What it cannot show

It is drawn afresh on the invented world of `world.ts`, not laid over the app's own code, so it says nothing about how hard
it is to build. Its terminals are written pages. The project's overview, opening a project, a file, a note, a brief and Settings are
not drawn; a press on one says so on the foot of the pane in front.
