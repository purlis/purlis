# Which earlier UI rulings stand in the way

Research for [#10889](https://github.com/purlis/purlis/issues/10889), part of the map
[#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `19db81d0b5`.
It decides nothing: it lists what is recorded, what pulls against the map, and what a reversal
would touch.

## Short answer

- **Few rulings block the map outright.** Most recorded rulings since October already move towards
  calm: one view at a time, no bottom state strip, Notices folded by default, a dot instead of a
  number on Notices.
- **Seven rulings conflict with the map's Notes:** plain counts on the activity bar, the bottom
  Panel opening by itself at first launch, the pane head's always-drawn controls, a guide line on
  every tree level, lines kept inside surfaces, "Figma is the source of truth" for the default look,
  and Purlis Classic as a built-in.
- **Two of the four known candidates have already moved.** The full-width notice block became a
  folding band of one-line rows ([#5215](https://github.com/purlis/purlis/issues/5215)). The left
  activity bar left the bottom corner and became a column
  ([#3144](https://github.com/purlis/purlis/issues/3144)).
- **One reversal is already ruled but not built:** a single Repos icon that counts only what needs
  you ([#7997](https://github.com/purlis/purlis/issues/7997)). The window still draws the old
  Changes count.
- **The calm rules would reverse recorded rulings in six places** (R3, R7 twice, R8, R11, R12) and
  narrow them in five more. They are listed [on their own](#rulings-the-calm-rules-would-reverse).
- **Pictures cost the most, not code.** The repo tracks 37,080 story baselines, 12,360 of them
  Purlis Classic's. A change to a shared family redraws its own stories and every story that uses it.

## How to read the table

- **Holds**: nothing in the map's Notes pulls against it.
- **Conflicts**: a Note, read plainly, asks for something else.
- **Unclear**: the Notes can be read both ways, so someone has to rule.
- **Already reversed**: a later ruling replaced it. It is listed so nobody argues with it again.

"The Notes" are the map's: calm wins over dense; colours, IBM Plex and the lavender accent stay;
spacing, rows, buttons, badges, icons, shadows and motion may be redrawn; Purlis Classic is retired
and custom themes keep working; WCAG 2.2 AA, themes as bounded data, one wrapper per primitive and
1:1 prototypes are kept.

Costs are counts from `git grep` and `git ls-files` on that commit. They say how many files name a
thing, not how many would change. "Pictures" are the tracked baselines of the named stories only; a
third of any count goes with Classic. Statements marked **[Inference]** are mine.

## Rulings that conflict with the Notes

| Ruling | Recorded in | Why it was made | Cost to reverse |
| --- | --- | --- | --- |
| **Plain counts on the activity bar**: Changes counts uncommitted files, Todos counts open items | [ADR 0038, 2026-10-10](../adr/0038/2026-10-10-02-each-side-has-an-activity-bar-and-shows-one-view.md), [#1671](https://github.com/purlis/purlis/issues/1671) | The bar is seen while a side is put away, so the count stays in view | **Code:** the `badges` map in `app/src/PlaneView.tsx`. **Tests:** those naming "uncommitted file" or "open todo", mainly `FourRegions.test.tsx`, `RegionFrame.test.tsx`, `regions.e2e.ts`. **Themes:** none. **Pictures:** few, `ActivityItem` has 96 |
| **A full-width bottom Panel in a left and a right half**, with Lower icons on both bars, opened once at first launch, at 30% of the height | [ADR 0038, 2026-10-11](../adr/0038/2026-10-11-03-a-full-width-panel-in-a-half-per-side.md), [#1736](https://github.com/purlis/purlis/issues/1736), kept for every theme by [#2805](https://github.com/purlis/purlis/issues/2805) | The sides were crowded, and reference lists hid what you work on and what needs you. That reason agrees with the Notes; only opening by itself pulls against them | **Default only:** small, the first arrangement in `regions.ts` and its tests. **Removing the Panel:** 33 files name the halves, chiefly `RegionFrame.tsx` (1,322 lines), `regions.ts` (1,729), `narrowPanel.ts`, `regionCycle.ts`. **Tests:** 18 of the 33 are window or unit tests, and 4 are scenarios (`corners`, `regions`, `view-move`, `keyboard-reach`). **Data:** kept layouts need a reading rule, as `bottom` got. **Themes:** none found. The largest layout reversal here |
| **The pane head's split and close buttons are always drawn** | [ADR 0111, 2026-11-05](../adr/0111/2026-11-05-the-head-s-controls-are-always-drawn.md), [#5318](https://github.com/purlis/purlis/issues/5318) | The person asked for it, with screenshots; no further reason is recorded. It reversed [#5221](https://github.com/purlis/purlis/issues/5221), which hid them at rest, and says itself that the head reads busier | **Code:** the pane head and its actions. **Tests:** `PaneActions.test.tsx`, `PaneHead.window.test.tsx`, Tab stops and the controls guard. **Themes:** none. **Pictures:** `PaneHeadNarrow` 72, `PaneBand` 408 |
| **One straight guide line per tree level**, no elbows, in `tree.guide` | [#1672](https://github.com/purlis/purlis/issues/1672), [#1671](https://github.com/purlis/purlis/issues/1671), [ui-primitives.md](../ui-primitives.md) | The Chats tree, Explorer and Files were to share one tree style, on VS Code's model | **Code:** `ui/tree/tree.css` and the phone's list guides in `ui/list/list.css`. **Tests:** three contrast pairs in `theme/check.rs`, `purlis_tests.rs`. **Themes:** the token must stay in the vocabulary for custom themes, so change its drawing, not its name. **Pictures:** `Tree` 168, `ChatsSection` 168, `Explorer` 216, `ExplorerNarrowing` 192 |
| **Separators stay inside surfaces**: settings rows, dialog footers, side-panel groups; one hairline between rows | [#2877](https://github.com/purlis/purlis/issues/2877), [design-system.md](../design-system.md#a-tabs-marks-and-the-lines-between-rows) | They were approved as drawn, while #2804 took lines off controls | **Code:** 27 stylesheets use `border.subtle`. **Tests:** 8 name it. **Themes:** `separator.width` may already be 0, so part of this is a value, not code. **Pictures:** wide, since list, dialog, menu and settings stories all show it |
| **Figma is the source of truth for the default look**; drift only where the platform forces it | [#2788](https://github.com/purlis/purlis/issues/2788), carried out by [#3177](https://github.com/purlis/purlis/issues/3177) | None recorded; the look was drawn there first **[Inference]** | **Code:** none by itself. The cost is the redraw it would otherwise forbid. The map lists Figma as not yet specified |
| **Purlis Classic stays a built-in alternative** | [#2804](https://github.com/purlis/purlis/issues/2804), [#2805](https://github.com/purlis/purlis/issues/2805), [#3034](https://github.com/purlis/purlis/issues/3034) | None found recorded beyond keeping one layout for every theme | Settled in [#10898](https://github.com/purlis/purlis/issues/10898); see there. Not repeated here |

The first row is half reversed already: [#7997](https://github.com/purlis/purlis/issues/7997)
(2026-11-28) ruled one Repos icon that counts only what needs you, in place of Repos and Changes.
`ReposView.tsx` exists with its stories, but nothing in the product mounts it, and `PlaneView.tsx`
still feeds the Changes count. The Todos count has no such ruling.

## Rulings that are unclear against the Notes

| Ruling | Recorded in | Why it was made | What is unclear | Cost to reverse |
| --- | --- | --- | --- | --- |
| **A workspace's colour tints the window**: accent, focus ring, selection | [ADR 0048](../adr/0048-a-project-chooses-among-the-extensions-this-machine-approved.md), [design-system.md](../design-system.md) | You can tell which workspace you are in | "The lavender accent stays" may mean the default only, or everywhere | Tint code in `app/src/theme` and the engine, per-tint contrast tests, and every theme's tint recipe |
| **The frame's measurements**: corner sizes, washes, hover and press steps, no shadows on controls | [#2804](https://github.com/purlis/purlis/issues/2804) | One language for every control | The Notes let spacing and shadows be redrawn; the ruling fixes them | Mostly token values. Changing a family's default also moves custom themes that leave it unset ([ADR 0103](../adr/0103-a-theme-sets-component-parts-through-a-closed-manifest-and-a-state-never-changes-size.md)). Pictures: nearly all |
| **A filled primary button** | [#3177](https://github.com/purlis/purlis/issues/3177) | The washed primary looked too close to Allow | Calm if a view has one, loud if it has several | `Button` 624 pictures, plus the floor that keeps Allow apart from the primary |
| **The left side has two icon columns**: the 52 px project rail and the 44 px activity bar | [ADR 0038, 2026-10-24](../adr/0038/2026-10-24-the-left-bar-is-a-column-beside-the-rail.md), [ADR 0054, 2026-10-23](../adr/0054/2026-10-23-the-projects-move-to-the-rail-and-the-strip-goes.md) | The row of tabs that shipped first was judged ugly, and the column was the approved drawing | Two columns are steady but always there. The rail can already hide itself | `RegionFrame.tsx`, `ActivityBar.tsx`, `ui/rail`; `Rail` 168 pictures, `corners.e2e.ts` |
| **A pane has a head and a foot** | [ADR 0111](../adr/0111-a-chats-pane-has-a-head-and-a-foot.md) | One line held too much and read as noise | The foot's facts (context, cache, harness) are quiet but always shown | Pane layout, terminal fit, `PaneFoot` 144 and `ChatFoot` 240 pictures |
| **The pane notice band is as wide as the pane** and an open message grows it | [#5215](https://github.com/purlis/purlis/issues/5215), [#4754](https://github.com/purlis/purlis/issues/4754), [ui-primitives.md](../ui-primitives.md) | A Notice must never cover the terminal | Folded, it is one line or none. Expanded, it takes room from the terminal | `Notice.tsx`; 12 test files and 7 e2e files name pane notices; `PaneBand` 408, `Notice` 216 pictures. A consent keeps its full edge ([ADR 0097](../adr/0097-a-theme-is-bounded-data-and-may-set-every-token.md) §6) |
| **A decision is answered on its row, with its options in view** | [ADR 0121, 2026-11-09](../adr/0121/2026-11-09-decisions-are-answered-on-their-row.md) | The request had gone unseen | It serves "what needs you is visible", and makes rows heavy | `Inbox.tsx`; `InboxDecision` 288 pictures |
| **Section labels are small strong capitals** | [design-system.md](../design-system.md#the-section-label-one-spelling) | Five spellings became one | Whether capitals still suit a calmer look | One class in `primitives/text.css`, a type guard, and pictures wherever a group has a header |
| **Some panels animate their size**: the reply strip's height, the rail's width | [design-system.md](../design-system.md#motion-is-data-too) (ruling on #5214), [#2915](https://github.com/purlis/purlis/issues/2915) | Motion shows where something went | The speed research ([#10891](https://github.com/purlis/purlis/issues/10891)) proposes moving only transform and opacity | Local CSS and its tests |

## Rulings that hold

| Ruling | Recorded in | Why it was made |
| --- | --- | --- |
| Each side shows one view at a time, from an activity bar | [ADR 0038, 2026-10-10](../adr/0038/2026-10-10-02-each-side-has-an-activity-bar-and-shows-one-view.md) | Stacked panels were noisy |
| Explorer lists no workspaces; the status line draws no region toggles | [workspaces](../adr/0038/2026-10-13-explorer-lists-no-workspaces.md), [toggles](../adr/0038/2026-10-13-the-status-line-draws-no-region-toggles.md) | Both repeated what was already on screen |
| Settings covers the window and is never a tab | [ADR 0137](../adr/0137-settings-is-shown-over-the-window-never-as-a-tab.md) | As a tab it repeated in every project, crowded the work tabs, and hid what a change applied to |
| Tabs keep their order; a tab says which chat it is and whether it needs you | [ADR 0039](../adr/0039-tabs-keep-their-order-and-the-overflow-sorts-by-activity.md), [2026-11-06](../adr/0039/2026-11-06-a-tab-s-name-has-room.md) | Names had no room |
| A chat has one state, drawn the same everywhere | [ADR 0104, 2026-11-05](../adr/0104/2026-11-05-the-chat-mark-family.md) | A tab and its row disagreed |
| Chat rows are one line, with the rest in a card | [#1671](https://github.com/purlis/purlis/issues/1671) | Rows were hard to scan |
| Asks, Updates and Notices are three views; nothing is listed twice | [ADR 0119](../adr/0119-the-inbox-is-the-persons-own-in-three-views-on-the-right-bar.md), [ADR 0121](../adr/0121-attention-what-waits-on-you-reaches-you-and-nothing-else-interrupts.md) | One list mixed three questions |
| The ✋ counts the project in front, and is the one thing that moves to call you | [ADR 0121, 2026-11-12](../adr/0121/2026-11-12-asks-scopes-chat-workspace-project.md) | Alarm fatigue |
| A Notice has a way out and stands until its cause is fixed | [ADR 0037, 2026-10-05](../adr/0037/2026-10-05-the-notice.md) | Standing lines had no remedy |
| A refusal is said once | [ADR 0104, 2026-10-30](../adr/0104/2026-10-30-one-signal-per-refusal.md) | Errors were announced twice |
| Four text tiers, each held to its contrast floor | [#2803](https://github.com/purlis/purlis/issues/2803), [ADR 0098, 2026-10-21](../adr/0098/2026-10-21-a-text-tier-never-draws-under-its-floor.md) | Figma's quiet text fell under 4.5:1. This limits how far dimming can go |
| A theme is bounded data; the parts manifest only grows; a state never changes size | [ADR 0097](../adr/0097-a-theme-is-bounded-data-and-may-set-every-token.md), [ADR 0103](../adr/0103-a-theme-sets-component-parts-through-a-closed-manifest-and-a-state-never-changes-size.md) | Safety, and custom themes keep working |
| One wrapper per React Aria primitive | [ADR 0104](../adr/0104-the-window-is-built-from-component-families-on-react-aria-each-primitive-wrapped-once.md) | Controls were drawn by hand |
| An extension's panel is declared data, never markup | [ADR 0043](../adr/0043-a-panel-is-a-declared-contribution-and-a-chart-is-not-a-row.md) | Extensions must not draw over consent |
| Panes make room during a drag; the pane grip is quiet until hover | [ADR 0113](../adr/0113-panes-make-room-while-a-drag-holds-a-preview-not-a-change.md), [ADR 0104, 2026-11-06](../adr/0104/2026-11-06-the-grip-family.md) | A coloured box did not show the result |
| Pins are this machine's, not the project's | [ADR 0040](../adr/0040-a-pin-is-an-arrangement-so-it-is-machine-state.md) | A clone would carry one person's order |

Harness glyphs ([#2866](https://github.com/purlis/purlis/issues/2866)) hold as "drawn by purlis";
their drawing is open, since the Notes allow new icons.

## Already reversed, so not in the way

| Old ruling | Replaced by |
| --- | --- |
| Themes own colour and motion only ([ADR 0094](../adr/0094-themes-own-colour-and-motion-and-core-owns-geometry.md)) | [ADR 0097](../adr/0097-a-theme-is-bounded-data-and-may-set-every-token.md) |
| A bottom region for state ([ADR 0038](../adr/0038-the-window-is-four-regions-and-what-has-no-region-is-named.md)) | The Changes view, then the bottom Panel |
| Left activity bar as tabs across the side ([#2805](https://github.com/purlis/purlis/issues/2805) point 3) | A column beside the rail, [#3144](https://github.com/purlis/purlis/issues/3144) |
| Pressing the open view does nothing ([#2917](https://github.com/purlis/purlis/issues/2917), R121) | It [puts the side away](../adr/0038/2026-10-26-a-press-of-the-left-bar-s-open-view-puts-the-side-away.md) |
| Pane notices as full blocks, two at most ([#3142](https://github.com/purlis/purlis/issues/3142)) | Folded by default behind a bell, no cap ([#4754](https://github.com/purlis/purlis/issues/4754)), then one-line rows ([#5215](https://github.com/purlis/purlis/issues/5215)) |
| Pane controls hidden at rest ([#5221](https://github.com/purlis/purlis/issues/5221)) | Always drawn, [#5318](https://github.com/purlis/purlis/issues/5318) |
| The ✋ counts every project (ADR 0121, decision 4) | [The project in front](../adr/0121/2026-11-12-asks-scopes-chat-workspace-project.md) |

## Rulings the calm rules would reverse

The rules are R1 to R14 in `docs/research/world-class-ui-calm.md` on the branch
[`calm-desktop-tools-research-local-10910-67fd794c`](https://github.com/purlis/purlis/blob/calm-desktop-tools-research-local-10910-67fd794c/docs/research/world-class-ui-calm.md).
They are candidates. Costs are in the tables above unless given here.

**Would reverse**

| Rule | Ruling it reverses | Note |
| --- | --- | --- |
| **R3** A number means "this many wait for you" | Changes and Todos counts on the activity bar ([ADR 0038, 2026-10-10](../adr/0038/2026-10-10-02-each-side-has-an-activity-bar-and-shows-one-view.md)) | Changes is already ruled out by [#7997](https://github.com/purlis/purlis/issues/7997), not built. Todos is not. Repos' "behind" count goes too |
| **R7** Actions show on hover, focus and in the focused panel | Pane controls always drawn ([#5318](https://github.com/purlis/purlis/issues/5318)) | This returns to #5221, which was reversed within a day at the person's request. R7's "in the focused panel" is the difference |
| **R7** At most two actions | Five actions on a waiting chat's row ([ADR 0121, 2026-11-25](../adr/0121/2026-11-25-a-hibernated-chat-is-a-state-and-hibernate-is-a-row-action.md)), and a decision's options on its row ([2026-11-09](../adr/0121/2026-11-09-decisions-are-answered-on-their-row.md)) | The second was made because a request went unseen, so it needs an exception or a new answer |
| **R8** Two levels everywhere | Trees draw up to four levels ([ui-primitives.md](../ui-primitives.md)) | R8 excepts the file tree only |
| **R11** Space, then ground, then a line last | A guide on every tree level ([#1672](https://github.com/purlis/purlis/issues/1672)); separators inside surfaces ([#2877](https://github.com/purlis/purlis/issues/2877)) | If R8 holds, the guides matter mostly in the file tree **[Inference]** |
| **R12** One shape for every panel header | A view's pane has no title of its own ([#3147](https://github.com/purlis/purlis/issues/3147)) | Only if R12 covers panes as well as side panels; it does not say. Extension panels would need the shape in their declared data (ADR 0043) |

**Would narrow**

| Rule | Ruling it narrows |
| --- | --- |
| **R3** | The bell's unread count ([ADR 0119](../adr/0119-the-inbox-is-the-persons-own-in-three-views-on-the-right-bar.md)) becomes a dot |
| **R3** | Counts on groups in Personas ([#3483](https://github.com/purlis/purlis/issues/3483)) and on collapsed groups ([#2799](https://github.com/purlis/purlis/issues/2799)) |
| **R4** | A new ask shows a count, a New pip and an accent bar together (ADR 0121) |
| **R6** | A decision's row carries more than a name, a mark and one fact |
| **R13** | "Kept in ‹file› · Edit as TOML" on each settings page ([#2799](https://github.com/purlis/purlis/issues/2799)), if that counts as something to fold |

The calm file also names the open-chats half of the count pill
([design-system.md](../design-system.md#a-tabs-marks-and-the-lines-between-rows)). That costs almost
nothing: no product code draws `CountPill` any more, only its own test does.

**Already supported by a ruling:** R2 (activity bars), R4 (ADR 0121), R5 (a Notice stands until
fixed), R6 (one-line chat rows), R10 (finished chats fold), and R7's ⋯ on hover and focus
([#4585](https://github.com/purlis/purlis/issues/4585)). **No ruling found either way:** R1, R9 and
R14, and R13's "opens on what people change".

## Costs that apply to any reversal

- **Pictures.** 37,080 baselines: 8,400 in `ui`, 4,440 in Settings, 2,880 in pool setup, 1,992 for
  the phone, 408 in the editor, the rest in window stories. Only a pull request's `stories` run may
  draw them ([component-stories.md](../component-stories.md)). Retiring Classic first would remove a
  third of every later redraw **[Inference]**.
- **Custom themes.** A token or part cannot be removed, because the manifest only grows. A family's
  default is what a theme gets when it says nothing, so changing one moves those themes too.
- **Records.** Each reversal needs a dated ADR amendment file, and the matching text in
  `design-system.md` or `ui-primitives.md`.
- **Prototype first.** A design change is prototyped and then built 1:1
  ([building-ui.md](../building-ui.md)).

## What I could not find, and what is stale

- **No recorded reason** for "Figma is the source of truth" beyond the map note in #2788, nor for the
  Todos count being plain rather than absent.
- **No ruling** on a default density, on a limit to how many views a bar may hold, or on when a
  finished chat leaves the list for good.
- **Not read in full:** the smaller amendments of ADR 0043, 0097 and 0103, and the comments of
  #1688, #1832, #4760, #5339 and #5341. A ruling recorded only there may be missing.
- **Rulings made only in a chat** and never written down cannot be found from here.
- **Not measured:** no build or test was run, so costs are counts, not tried changes.
- **Stale text:** `design-system.md` still describes workspace and project strips with count pills,
  and a cap of two pane notices. ADR 0121 still says "proposed", though its tickets are closed.
