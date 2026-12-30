# PROTOTYPE: notices, asks, busy buttons and tooltips (#10907)

**Second round.** The first is on the switch "Round one" of the striped bar (`notices-one.html`,
its files in `../notices-one/`, unchanged but for the way back).

**Mended after its score** (comment 8198680926): its nine rules and eight small faults. Then a new
look for three parts: **the ask card**, **the busy sign** and **the tooltips**.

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
| 1 The signal | Press "the same in 4 s" or "one runs out in 6 s", and rest the pointer on an answer in Asks: nothing moves under it, and the foot of the list says what came. Leave the list and it puts itself in order. ⌘⇧I goes from a terminal to its ask and back. "A push of 20 s": press Push, then Escape. The two moves of the hand stand above. |
| 2 The Inbox | Three views beside two. Both columns work. |
| 3 The line in a pane | A real xterm at 60 and at 36 columns, and in a pane of 140 px. Pick an ask and a pane, press "arrives now", or "in 3 s, while I type" and type on. The words under the panes say what the line hides. "It stands" puts it at the bottom right. "Two in the pane in front" of stop 1 is the double click on Allow. |
| 4 The ask | Today's own card beside the new one, both measured as they stand. A permission, a login, a question and a merge have today's own Inbox card beside them. Push comes once every CI file has been in view. "A push" picks two presses or three. "The branch moves, other lines" while the changes are open shows what a push does then. |
| 5 Buttons | 100 ms, 1 s, 20 s, and one that is refused, beside today's two ways. |
| 6 Tooltips | Rest on one icon, then go along the row. Three ways of leaving, one under the other. |
| 7 From Settings | A runner that is gone and a save that is blocked, seen from Settings. |
| 8 Every kind | The push card in three versions beside the one before, then sixteen kinds in the version "The ask" picks. |

## The files

- `cards.ts`: every ask as facts; `queue.ts`: the order, what is at work, what failed, what is half
  written, and when the hand moves
- `AskList.tsx`: the list that keeps every place while somebody is in it; the same one in Asks and in
  a pane's card
- `place.ts`: where the keyboard was, and the way back; the place that was just pressed, which takes no
  second press; the Enter that is kept out of a terminal; and the word that says a press did nothing
- `Ask.tsx`, `ask.css`: the calm card, one shape for every kind; `face.ts`: what it says, kind by kind
- `Card.tsx`: the parts every ask is made of, the changes in the main area, and the card before
- `Panes.tsx`: the floating line and where it stands; `Term.tsx`: the xterm
- `Act.tsx`: the busy button; `Hand.tsx`: the signal; `Inbox.tsx`: the list
- `Cut.tsx`: a name cut in its middle, and a chat's first line; `Today.tsx`: the app's own cards
- `Benches.tsx`: what is put side by side

`npm run notices:rules -- [1 … 11]` presses the eleven rules of the score, each a part of its own.
`DIST=<another build's dist>` in front of it presses that one: round one's fails every part.
`node prototype/notices/mend.mjs [1 … 9 small more]` presses the nine rules of the second score, and
`node prototype/notices/attack.mjs [list|pane|last]` every answer of every kind twice. `last` is an
ask with no other after it, so the keyboard goes back to the terminal.
`node prototype/notices/try.mjs [hand|line|mine|places|asks|buttons|tips|calm|mended|axe-<theme>]` presses the
rest; `places` counts what a line hides at the top and at the bottom. `npm run notices:shoot -- <folder> "<name>?stop=asks&card=ci2"` takes pictures.

## The calm card

Four lines, always in this order: the act as purlis knows it; the gravest thing, when there is one;
who asks and its own sentence; the answers. Everything else is behind Details, which opens under the
answers, so none of them moves. What has to be read first stands where its yes will be, so a yes that
cannot be taken back is two presses for every kind.

A page that takes the card over needs `queue.ts` and `place.ts` with it; terminals inside `.n-term`
and the pane in front marked `data-front`, or an Enter is not kept out of them; and
`purlisTipOpen = 800`, `purlisTipClose = 16` on `globalThis`, as `main.tsx` sets them.

## To see the mending

- **Stop:** stop 4, the card "CI push, 20 seconds", or "A push of 20 s" in stop 1. Stop comes after
  10 s. Before 14 s nothing was sent; after it, it was. "After a Stop" makes the forge not answer.
- **Withdrawn:** stop 1, "one is answered elsewhere in 4 s", with the pointer on an answer.
- **The Enter:** stop 3, answer the last ask by a key and press Enter again. The pane's foot says so.
- **New lines:** stop 4, open the changes, "The branch moves, other lines", then Push.

## Not in it

- What a real harness draws while purlis holds a permission, and where a full-screen program
  leaves its cursor: the terminals here show written pages.
- The hand's reminders after 5, 10, 20 and 40 minutes, and staying still while you look at that chat.
- A question that ended a turn opens its line at once here. By the decision it does so only once
  the chat has written more.
- Phone layout: only the card at a phone's width.
