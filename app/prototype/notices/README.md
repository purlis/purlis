# PROTOTYPE: notices, asks, busy buttons and tooltips (#10907)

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
| 1 The signal | Press "An ask arrives". The hop and the blink move side by side, with 1 and with 30. "One with 60 s arrives" moves the hand even while you type. |
| 2 The Inbox | Three views beside two. Both columns work. |
| 3 The line in a pane | A real xterm at 60 and at 36 columns, and in a pane of 140 px. Pick an ask and a pane, press "arrives now", or "in 3 s, while I type" and type on. The words under the panes say what the line hides. |
| 4 The ask | Today's own card beside the new one, both measured as they stand. "A push" picks two presses or three. "The branch moves, other lines" while the changes are open shows what a push does then. |
| 5 Buttons | 100 ms, 1 s, 20 s, and one that is refused, beside today's two ways. |
| 6 Tooltips | Rest on one icon, then go along the row. Three ways of leaving, one under the other. |
| 7 From Settings | A runner that is gone and a save that is blocked, seen from Settings. |

## The files

- `queue.ts`: every ask as facts, the order, and when the hand moves
- `Card.tsx`: one part that draws every kind of ask, and the changes in the main area
- `Panes.tsx`: the floating line and where it stands; `Term.tsx`: the xterm
- `Act.tsx`: the busy button; `Hand.tsx`: the signal; `Inbox.tsx`: the list
- `Benches.tsx`: what is put side by side

`node prototype/notices/try.mjs [hand|line|asks|buttons|tips|axe]` presses the built page as a
person would. `npm run notices:shoot -- <folder> "<name>?stop=asks&card=ci2"` takes pictures.

## Not in it

- What a real harness draws while purlis holds a permission, and where a full-screen program
  leaves its cursor: the terminals here show written pages.
- The hand's reminders after 5, 10, 20 and 40 minutes, and staying still while you look at that chat.
- A question that ended a turn opens its line at once here. By the decision it does so only once
  the chat has written more.
- Phone layout: only the card at a phone's width.
