# PROTOTYPE: notices, asks, busy buttons and tooltips (#10907)

**Second round.** The first is on the switch "Round one" of the striped bar (`notices-one.html`,
its files in `../notices-one/`, unchanged but for the way back).

Throwaway, never merged. Drawn inside version D of the whole window (#10905). Everything in it is
made up, and nothing it does leaves the page.

```
cd app
npm run notices          # builds as you look, and opens the page
npm run notices:built    # opens what was built with: npx vite build --config prototype/vite.config.ts
```

The striped bar at the foot is not the product. Its first line picks what to look at, its second
has the switches and acts for that. Every switch is in the address, so a view can be sent on.
**Today's window** shows the app's window as it is now.

| Stop | What to do there |
| --- | --- |
| 1 The signal | Rest the pointer on an answer and press nothing: "An ask arrives" and "One with 60 s arrives" move nothing under it, and the foot of the list says what came. Leave the list and it puts itself in order. ⌘⇧I goes from a terminal to its ask and back. "A push of 20 s": press Push, then Escape. The two moves of the hand stand above. |
| 2 The Inbox | Three views beside two. Both columns work. |
| 3 The line in a pane | A real xterm at 60 and at 36 columns, and in a pane of 140 px. Pick an ask and a pane, press "arrives now", or "in 3 s, while I type" and type on. The words under the panes say what the line hides. "It stands" puts it at the bottom right. "Two in the pane in front" of stop 1 is the double click on Allow. |
| 4 The ask | Today's own card beside the new one, both measured as they stand. A permission, a login, a question and a merge have today's own Inbox card beside them. Push comes once every CI file has been in view. "A push" picks two presses or three. "The branch moves, other lines" while the changes are open shows what a push does then. |
| 5 Buttons | 100 ms, 1 s, 20 s, and one that is refused, beside today's two ways. |
| 6 Tooltips | Rest on one icon, then go along the row. Three ways of leaving, one under the other. |
| 7 From Settings | A runner that is gone and a save that is blocked, seen from Settings. |

## The files

- `cards.ts`: every ask as facts; `queue.ts`: the order, what is at work, what failed, what is half
  written, and when the hand moves
- `AskList.tsx`: the list that keeps every place while somebody is in it; the same one in Asks and in
  a pane's card
- `place.ts`: where the keyboard was, and the way back
- `Card.tsx`: one part that draws every kind of ask, and the changes in the main area
- `Panes.tsx`: the floating line and where it stands; `Term.tsx`: the xterm
- `Act.tsx`: the busy button; `Hand.tsx`: the signal; `Inbox.tsx`: the list
- `Cut.tsx`: a name cut in its middle, and a chat's first line; `Today.tsx`: the app's own cards
- `Benches.tsx`: what is put side by side

`npm run notices:rules -- [1 … 11]` presses the eleven rules of the score, each a part of its own.
`DIST=<another build's dist>` in front of it presses that one: round one's fails every part.
`node prototype/notices/try.mjs [hand|line|mine|places|asks|buttons|tips|axe-<theme>]` presses the
rest; `places` counts what a line hides at the top and at the bottom. `npm run notices:shoot -- <folder> "<name>?stop=asks&card=ci2"` takes pictures.

## Not in it

- What a real harness draws while purlis holds a permission, and where a full-screen program
  leaves its cursor: the terminals here show written pages.
- The hand's reminders after 5, 10, 20 and 40 minutes, and staying still while you look at that chat.
- A question that ended a turn opens its line at once here. By the decision it does so only once
  the chat has written more.
- Phone layout: only the card at a phone's width.
