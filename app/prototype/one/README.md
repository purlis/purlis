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

The files that only drew a double are deleted; git has them (`git log --diff-filter=D -- app/prototype`).

## What was drawn here, for the first time

| Hole | Where | Its one part |
| --- | --- | --- |
| A pane that is no chat | Try, `?opens=file`, `diff`, `note`, `persona`, `table`, and `&beside=1` | `whole/pages.tsx`: one head, no foot |
| A bad day | Try, "The pane in front rests" and the views under it | `whole/rests.tsx`: at the prompt's place; one line for a view |
| Dialogs, an ask with a field, the find bar | Try, "A dialog" | `whole/dialogs.tsx` |
| The way in | Try, `?way=welcome` | `whole/first.tsx`: one step |
| A list with a page | Try, `?opens=saving`, `skills`; Settings, Pools | `whole/listpage.tsx`: the pane's width decides |

Every size, distance, corner and time is a variable in `one/values.css`.

## Its checks

`sh one/checks.sh` runs all of them on a copy of the build, one browser at a time; `sh one/checks.sh round4` one of them.

- `round4`: a yes never answers something else. Slips, double clicks and Enters while the list moves.
- `wcag` and `axe2`: axe at WCAG 2.2 AA in four looks, on the window and on the new surfaces.
- `round1` to `round6`: what each attack found. `round7` to `round10`: the holes above.
- `agree`: answers every ask and compares every place that says who waits.
- `attack-*`, `mend`, `rules`, `try`, `tabs`, `settings-*`: the scripts that came with the parts.

No longer applying: "no name twice within 60 px" (a head always says its name now), the comparison of Settings' search
with today's, and the looks of versions A, B and C of the window.

## For testers

Opened by a script the page stands without its frame, and there ⌘+, ⌘− and ⌘0 do nothing. Open it with `?frame=on` to
change the size of the text by keys or in Settings. In a person's own browser the frame is always there.
