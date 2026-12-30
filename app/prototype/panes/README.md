# Panes without a chat, and panes on a bad day

PROTOTYPE (#10909), throwaway: never merged. A page of its own, `panes.html`, in the one page's frame. It imports the other prototypes' parts and changes none of them. All names are invented.

- Build: `prototype/panes/build.sh`, which writes `prototype/dist/panes.html`, one file that opens by double click.
- Look: `node prototype/panes/look.mjs [--theme light] [--w 1366] four ended …`. The names are in `Bar.tsx` (`SEE`), and the address knows them too: `panes.html?see=four&theme=light&bar=off`. `LIVE=1` lays `panes.css` as it is now over the built page.
- Press: `node prototype/panes/check.mjs`. axe: `node prototype/panes/wcag.mjs [theme]`.

## A. A pane that holds no chat

- **Tab.** A chat begins with a filled square, its letters and its sign. A thing begins with a bare drawing in one line and never has a sign. No colour is needed. What is not saved has a dot where the cross stands; the pointer or the keyboard brings the cross back.
- **Head.** One head for every pane: its lead, its name over one fact, at most one act, and the pane's buttons. The fact says what the thing is and what is true of it: "Not saved, src/basket", "Vault in 1Password, 5 secrets", "You are driving, the agent is paused". The act is there only while there is something to do: Save, Done, Compare, Open as chat, Cancel move.
- **No foot.** "No sandbox" is part of the fact. What you just did takes the fact's place for 8 s, with Undo beside it.
- **What it holds** begins where a chat's first words stand, never in the middle of the pane.

Open question, on the bench: a persona's tab begins with A, a drawing of a person (recommended), or B, its square without a sign. The app has B today, and a persona's tab then looks like an idle chat's.

## B. A pane on a bad day

**Where a chat cannot take your words, its prompt's place says what happened, what became of the work, and the one next step; its last screen stays above, and its head has the state.** A chat that can still take your words says everything in its head, such as "Working, moves to build-box at its next pause".

Why this rule: the prompt is where a person looks to go on, and it is the one place that means nothing while nobody reads it. So nothing has to lie over the text, no band is needed, and the ten cases differ in their words alone.

- **A box only where you can press.** Where purlis goes on by itself, the words stand plain and come after 300 ms. Eight chats that come back are then eight quiet lines.
- **The warning's sign in the line in three cases only:** a turn was lost, a conversation is gone, a key changed.
- **No trust in a pane.** A changed key has "Check pool", which opens the pool's page with the key to compare.
- **The keyboard stays.** Nothing takes it; Tab goes from the last screen to the answer; typing on a hibernated chat wakes it and is kept.
- **1.5 s.** An answer that was drawn or moved less than 1.5 s ago takes no press, by pointer or key, and says why (`useSettled` in `Rest.tsx`).
- **No word moves** as a chat comes to rest or goes on: the last screen has the terminal's own place and rows.
- **Something broke:** the same line, for a pane, a tab's split or the window.

Second lines in Chats (`Rows.ts`): 52 px, only while there is something to say. Drawn: browsers under a chat, a restart said, a task limit with its way to the setting, and a restart that failed. Not drawn: "asks its request" and closed chats found by a search.

## Files, and where the joined page calls them

| File | What | Place of call |
| --- | --- | --- |
| `Frame.tsx` | `Work`: tabs, panes, `Box` (the one head) | `Slot.main`, in place of `<Work />` in `one/main.tsx`'s `Main` |
| `Strip.tsx` | `Strip`, `Lead`, `close` | from `Frame.tsx` |
| `Rest.tsx` | `Resting`, `Line`, `Kept`, `Broke`, `useSettled` | from `Box`; `Broke what="window"` round `<Shell />` |
| `Pages.tsx` | the file, persona, vault, browser and empty pane | from `Box` |
| `Rows.ts` | `useSecondLines` | once, in `App` |
| `world.ts` | the cases and their words (`CASES`), the scenes | scenes from the bar's Try |
| `panes.css` | after `one.css` | `one/main.tsx` |

## Lines of others that would change

- `whole/Tabs.tsx`, `Joined`: `Lead` and `PAGES` know three written pages; they would take `Lead` from `Strip.tsx`. A split's tab shows marks where decided.md says "+2". The strip here has no dragging, so `useDrag` stays theirs.
- `whole/Tabs.tsx`, `useTabs`: `head: "full"` always, as decided. This page gives `Pane` the choice `tabs: "as"` to get it.
- `notices/Panes.tsx`, `Pane`: its foot could go, with "No sandbox" and `Result` in the head as in `Box`. Until then a chat's pane has a foot and a thing's has none.
- `whole/store.ts`, `closeTab` and `closePane`: they say "Its chats go on" for a thing too.
- `whole/Shell.tsx`, `useKeys`: F6 goes to a terminal or a text first. The app lands on the pane's own controls, and `main.tsx` here moves it there.
- `notices/place.ts`: `SETTLE` is 1000 and the rule is now 1.5 s. It could use `useSettled`.
- `whole/fold.ts`: a pane under 40 columns folds away. Here the least is 316 px, to show a pane of 320.
- `calm/parts.tsx`, `Node`: a field `second`, in place of what `Rows.ts` lays into the row.
- `whole/Shell.tsx`, the title bar: a window with no workspace still names one.

## Not checked

WebKit does not start here, so all of this was seen in headless Chromium alone. No screen reader was used. Whether the app has a last screen to show after a launch, and for a runner that is gone, is assumed. The kept screen is drawn as text, not by xterm.
