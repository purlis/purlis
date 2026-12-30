# One prototype (#10909), throwaway: never merged

The window's mix (#10905), the asks (#10907) and Settings C (#10906) as one page with one invented
project. Open `app/prototype/ready/one.html` by a double click. Build it with `sh one/build.sh`.

The striped bar holds the open questions, what is decided with the way to each, and things to try.
Which build it is stands at its end.

## What was double, and which one stayed

| Thing | Was drawn by | Stayed |
| --- | --- | --- |
| The asks: list, card, hand | window, asks | asks (`notices/`) |
| Who waits: a chat's state, counts, the pane's line | window by the chat, asks by the ask | the asks; a chat's state follows them |
| The panes and their terminals | window (`Work.tsx`), asks (`Panes.tsx`, `Term.tsx`) | asks |
| The sign for "working" | window (`calm/Working.tsx`), asks (a ring in `notices.css`) | window |
| Busy for at least a second | window, asks, and my own wait in the queue | asks: only the sign stays, the answer does not wait |
| Tooltip times | window, asks, under two names | window |
| The ask card | asks, before and calm | the calm one; the old one behind `look=last` |
| Two asks of Settings (hosts, what a project expects) | Settings' own list, asks | asks, answered in either place |
| Settings | round one's three, round two's | round two, C |
| Doctor, Not saved, Notices as words in the status bar | the bar, and the bell and the hand | the bell and the hand |
| Themes | the window's looks, Settings' Theme page | one: the page sets the window |

## Files no longer reached

They go when the two chats that still work on them are finished: `whole/main.tsx`, `Sheet.tsx`,
`SwitchBar.tsx`, `WorkingSheet.tsx`; `notices/main.tsx`, `Today.tsx`, `Benches.tsx`; `rows/`; `core.ts`,
`more.ts`, `window.ts`, `answers.plugin.ts`; `calm/bar.ts`, `ChatMark.tsx`, `swap.plugin.ts`, `window.css`.

## Its checks

- `node one/agree.mjs`: answers every ask and compares every place that says who waits.
- `node one/round1.mjs`: what the first attack found.
- `sh one/scripts.sh`: the scripts that came with the parts, one after another.
- `node one/wcag.mjs`: axe at WCAG 2.2 AA in four looks.

No longer applying: `whole/press.mjs` (versions A, B and C of the window), and in Settings the comparison
with today's search, which this page does not carry.
