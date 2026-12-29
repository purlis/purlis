# The audit list

One fixed list for judging a surface of the window (#10888, for the map #10887). Every audit and
every prototype uses it, so that two sessions reach comparable scores.

**0 is poor, 3 is the bar.** The bar is the map's first ruling: calm. What needs the person and
what they are working on is visible; the rest is quiet or one step away.

## How to score a surface

1. Work in `app/`. Use the window at rest: scene `busy`, dark, 1440 x 900, Chromium. Say so if
   you used anything else.
2. Take the pictures:
   `npm run window:shoot -- --scene busy --surface <surface>` and the same with `--squint`.
   Take one of the whole window too, without `--surface`.
3. Get the numbers: `npm run window:count -- --scene busy --surface <surface>`. Its `scores` are
   checks 1, 2, 4, 5, 7, 12, 13 and 14. **Copy them; do not adjust them.** If a number is
   wrong, say why beside the score.
4. Score the other eight yourself, in the order below, from the limits written there. Count
   first, then read the score off the table. If you are between two scores, take the lower one.
   For a page of Settings, add `--settings <page>` to **every** command, the Tab walk included.
5. Hand in the table at the end, with the evidence for each score: what you counted, by name.

Surfaces: `window`, `title-bar`, `rail`, `chats`, `tabs`, `pane`, `asks`, `updates`,
`panel-left`, `panel-right`, `status-bar`, `settings`. `left` and `right` are the same places as
`chats` and `asks` when another view is there. The scene chooses the view: `left-explorer` with
`--surface left`, `right-updates` with `--surface updates`. Limits are for one panel. For `window` and `settings` the
script multiplies the limits of checks 1, 2, 4 and 14 by four, since they hold about four panels.

**A surface is only what is inside its element.** Its icons in the bar beside it belong to that
bar, not to it.

## The checks

### Noise

**1. How many things ask for attention at rest?** _Counted: `noise.signals`_, the marks, fills
and words in a strong colour.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| 0 to 3. One amber hand on the one chat that asks | 4 to 7 | 8 to 14 | 15 or more. Every row has a coloured mark, so none stands out |

**2. How many controls are drawn before anyone points at anything?** _Counted: `noise.controls`._

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| 0 to 6. A filter and a New button; a row's own buttons come on hover or focus | 7 to 12 | 13 to 20 | 21 or more. Each row draws its own row of buttons |

**3. Is the same fact said twice?** Take the facts below in turn. For each one, count every place
**inside this surface** that says it about the same thing, in words, a number, an icon or a
colour. Each place after the first is one repeat.

- the name of the surface, or of the page shown
- where you are: the project, the workspace, the level
- the name of a chat, task or file
- the state of one chat (working, needs you, failed)
- how many things wait
- when it happened
- which value is chosen, for one setting

What counts:

- An icon beside the word it stands for is one place, not two. So is a chosen row or card and its
  own fill, mark, outline and words, such as "Chosen here".
- A place says a fact only if it **names** it. A sentence that explains a level ("This machine
  only") does not repeat its name, a badge for who chose does not repeat what is chosen, and
  a tab for a kind ("Workspace") does not repeat the name of one.
- A list you choose from does not repeat the heading of the page it opened, whatever its row says.
- A mark passed up to a parent row is a repeat when the row it came from is drawn too.
- Count a repeat once for a kind of row, not once for each row.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| No repeat | 1. The count is on the filter and in the heading | 2 or 3 | 4 or more |

### Alignment and spacing

**4. Do the words line up?** _Counted: `alignment.strayEdges`_, the left edges only one piece of
text starts at.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| 0 or 1. Heading, filter and rows start on one line | 2 to 4 | 5 to 8 | 9 or more. Each line starts at a place of its own |

**5. Is there one spacing rhythm?** _Counted: how many different `alignment.gaps`._

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| 1 to 3. 4, 8 and 16 px | 4 or 5 | 6 or 7 | 8 or more |

### Hierarchy

**6. Does the most important thing stand out?** First write down the surface's **one thing**, from
this table:

| Surface | Its one thing |
| --- | --- |
| window | the ask that waits on the person |
| title-bar | which workspace is in front |
| rail | which project is in front |
| chats | the first chat that itself waits on the person, not a parent that carries its mark |
| tabs, pane | the chat in front |
| asks | what is asked, in its own words |
| updates | the newest update not read yet |
| any list | the row that is chosen, or the first row when none is |
| settings | the name of the page shown, as its heading |

Then look at the `--squint` picture of this surface. List the three strongest shapes, from the
strongest: what your eye goes to first, whatever makes it strong. Find the one thing in your
list. A shape counts as the one thing only if it is that thing's own row, words or mark. Only the
first place and "not in the list" are sure by eye; say so if second and third were close.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| It is first | Second | Third | Not in the list, or its words are cut so it cannot be read |

**7. Are there few steps of text?** _Counted: how many different `type.steps`_, size and weight
together.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| 1 to 3. Heading, body, small | 4 | 5 or 6 | 7 or more |

### Consistency between surfaces

**8. Is it built like its neighbours?** Compare it with the Memory panel (`panel-right`, scene
`busy`; run `window:count` on it for its sizes) on these six, and count the ones that differ. One
that does not apply does not count: 4, 5 and 6 when the surface has no rows or no numbers, and 2
only for `title-bar`, `rail`, `tabs`, `pane` and `status-bar`, which cannot be closed. For
`settings`, compare the page's own heading, and its nav for 3 to 5.

1. Heading: same size and weight, sentence case, on the left, on one line.
2. Close: an × at the right end of the heading's line.
3. Search or filter: a full-width field directly under the heading.
4. Rows: 30 px high, one line each.
5. The chosen row: the same fill and left mark as in the Repos panel.
6. Numbers and dates: at the right end of the row, small and grey. A group's own row counts as a
   row, a filter chip does not.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| None differs | 1 | 2 | 3 or more |

### What a press does

**9. Can you tell what a press will do?** Take three controls, going by the picture from the top
left, across and then down, and only those wholly on screen:

1. the first row, card or setting **that is not already chosen**
2. the first control that has only an icon, a fold arrow not included; if none, the first control
3. the last control that is not one of those two

Before pressing each, write down what you expect from the picture alone, with no tooltip. Press it
(`--press "<selector>"`, as below), and compare.

A guess is right when the thing that opens, moves or changes is the one you named. "Opens a menu"
is right for ⋯, whatever is in the menu. The core here is invented, so an act may be asked for
and not happen: when `asked` names the act you guessed, the guess is right. It stays right if
something else happens too; write that down.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| Three right | Two. The two-squares icon tiled every chat, not just this one | One | None |

### Feedback

**10. Does the thing you pressed answer?** _Counted: `changedPixels` in what `--press` prints_,
with the pointer moved away again, so the look of being pointed at does not count. Use the same
three presses. Under 20 is no answer. If the answer is only the act the invented core did not do,
the press is left out, and the score is of the presses that are left.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| All answer, and `firstChangeMs` is 100 or less for each | All answer, one or more slower than that | One does not answer | Two or more do not |

A loaded machine is slow: run a slow press three times and take the fastest.

### Motion

**11. Is movement short, and still at rest?** From `--press` read `moving` (each property that
moved, and for how many ms), and from the numbers read `motion.loopsAtRest`. Count each of these once:

- something loops at rest
- something moves for longer than 200 ms
- something other than `opacity`, `transform`, `translate`, `scale` or a colour moves, so other
  things shift

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| None of them | One. A count shrinks for 250 ms | Two | All three |

Nothing moving at all is a 3: check 10 already asks for an answer.

### Reading ease

**12. Can the words be read whole?** _Counted: `reading.cut` as a share of `reading.texts`._

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| Up to 5% cut | Up to 15% | Up to 30% | More. Most chat names end in "…" |

**13. Does it meet WCAG 2.2 AA?** _Counted: places in `wcag`_, as axe finds them.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| None | 1 or 2 | 3 to 5 | 6 or more |

**14. Are targets big enough?** _Counted: `targets.under24px`._

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| None | 1 or 2 | 3 to 6 | 7 or more |

### Keyboard

**15. How far is the content by keyboard?** Run
`npm run window:count -- --scene busy --surface <surface> --keys 60`. It lists the stops inside
this surface, in order. Count the stops **before** the first stop on its content: a row, a card,
the terminal or, in `settings`, the first control of the page itself, not of the list beside it.
**Take one point off, once, if any stop up to there says SHOWS NO FOCUS.** The script finds that by
comparing pictures, so there is nothing to judge.

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| 0 to 2 | 3 or 4 | 5 to 7 | 8 or more, or the content is never reached |

### Copy

**16. Would a new person understand the words?** Take the first ten different pieces of the
window's own text in the surface, from the top left, across and then down by height on screen. A
piece is any drawn words: labels, placeholders, headings, sentences and counts with words. Skip
icons with no words, a piece you already have, and names and text a person or a chat wrote. If
there are fewer than ten, take them all. A piece fails if any of these is true:

- it holds one of these words with no sentence **in this surface** that explains it (another choice beside it explains nothing): persona, forge,
  pool, vault, harness, runner, workspace, level, dispatch, sandbox, "part" or "ctx"
- it is a button that acts, and does not start with a verb. Done, Cancel and a tab, choice, filter
  or link that names what it shows all pass
- a number or a mark stands alone with nothing that says what it counts
- a sentence has more than 25 words
- it is cut

| 3 | 2 | 1 | 0 |
| --- | --- | --- | --- |
| None fails | 1 | 2 or 3 | 4 or more |

## Pressing something

`npm run window:count -- --surface asks --press "text=Deny"` presses it and prints what changed,
how soon, what moved and what the core was asked.
`npm run window:shoot -- --surface asks --press "text=Deny"` takes a picture of the whole window
after it. Both look for the control inside the surface. The value is a Playwright selector:
`[aria-label="New chat"]`, `role=button[name="Deny"]`, `[role=row] >> nth=1`.

## What to hand in

| # | Check | Score | Evidence |
| --- | --- | --- | --- |
| 1 | Signals | | |
| 2 | Controls at rest | | |
| 3 | Said twice | | |
| 4 | Left edges | | |
| 5 | Spacing | | |
| 6 | Hierarchy | | |
| 7 | Text steps | | |
| 8 | Like its neighbours | | |
| 9 | Guessed presses | | |
| 10 | Answers a press | | |
| 11 | Motion | | |
| 12 | Cut words | | |
| 13 | WCAG | | |
| 14 | Small targets | | |
| 15 | Keyboard | | |
| 16 | Copy | | |

Then the total out of 48, and the three lowest checks. **The low checks matter more than the
total**: a surface with one 0 is not at the bar, whatever its total.

## How close two readers were

Two readers scored `chats` and `settings` (page `you.theme`) separately, on 2026-12-29.

| | Judged checks the same | Largest difference | `chats`, of 48 | `settings`, of 48 |
| --- | --- | --- | --- | --- |
| First wording | 14 of 16 | 1 point | 22 and 21 | 31 and 30 |
| Revised wording | 15 of 16 | 1 point | 22 and 22 | 28 and 27 |

The other eight checks are counted by the script, so they are the same for everyone. The last
difference was check 3 on `settings`; the rule that a place must **name** a fact was written
after it, with the other choices the readers still had, and has not been read again. Both readers
were Claude agents, not people. Scores from the two rounds do not compare: the wording and the
script both changed.
