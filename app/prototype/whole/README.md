# The whole window, calm

**Prototype (#10905), throwaway: never merged, nothing under `app/src` changed.** One question: what does the whole
window look like with the decisions of #10899, #10902, #10903, #10912 and #10900 applied?

In `app/`, with `node_modules` there (`npm ci`):

```
npm run window
```

It opens `http://localhost:4788/window.html?v=d`, round two. To open the page already built, without building:
`npm run window:built`. The striped bar at the foot is not part of purlis.

| Press          | What it does                                                |
| -------------- | ----------------------------------------------------------- |
| ⌥1 … ⌥5        | Round two (D), Today, A, B, C                               |
| ⌥0             | The striped bar away, and back                              |
| Mix parts      | Any part of one version in another                          |
| An ask arrives | The hand hops, and the pane in front gets its floating line |

In the address: `v` (`d`, `a`, `b`, `c`; Today is `?look=today`), `scene` (`busy`, `calm`, `one`, `empty`), `theme` (`dark`, `light`,
`dark-high-contrast`, `light-high-contrast`, `custom`), and any part by its key in `versions.ts`, as
`?v=a&buttons=bar&accent=workspace`.

## Round two (D)

C with one bar for both, and the five faults of round one mended. Its switches, under Mix parts and in the address:

| Switch  | Values (the first is what D shows)                                                    |
| ------- | ------------------------------------------------------------------------------------- |
| `frame` | `lifted`: panes apart, each with its line; `shared`: one frame, one line between two  |
| `work`  | `none`: no block, only the lit mark; `quiet`: a grey block; `lit`: today's white      |
| `count` | `true`: the hand's true number; `nine`: 9+                                            |
| `marks` | `out`: letters whole beside every shape; `in`: round one's                            |

Under 1200 px the pane in front keeps 60 columns, above it every pane keeps 40; a pane with no room is an icon at the
side. Rest on a chat, or reach it by keyboard, for its card. ⌘K has Tile all, Hide the projects, Pin this tab and Clear
finished.

```
node prototype/whole/second.mjs     what only D has, pressed, hovered, by keyboard, at three widths
node prototype/whole/press.mjs d    the steps of round one, on D
node prototype/whole/wcag.mjs       axe at WCAG 2.2 AA, five looks, four states each
node prototype/whole/marks.mjs <folder>   that no letter loses ink to a shape
```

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
