# How the whole window is protected

For [#10914](https://github.com/purlis/purlis/issues/10914), part of [#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29 against `e19e37b86`. First version, before a second session argues against it..

**In short:** open the real window on invented busy data in CI, press everything in it, and measure what a person would see. That would have caught four of tonight's six bugs. Machines stop the window getting worse; only people can say it is good. Retiring Purlis Classic pays for the CI time.

| Layer | Catches | Misses | Fails or reports | Cost |
| --- | --- | --- | --- | --- |
| **1. Types, lint and one press table** | Silent refusals, work started twice, a colour or count that means nothing | Anything about size or place | Fails | Seconds, in `web` |
| **2. The window walk** (new): 8 scenes, every control measured and pressed | Blank window, controls nobody can see, broken words, squashed lines, things that jump | States no scene has; a real core and terminal | Fails | About 8 min a browser, beside longer jobs |
| **3. Held counts**, in the same job | Slow growth of controls, marks and repeats | Grouping, balance, taste | Fails when worse, once a surface is rebuilt | Seconds |
| **4. Scene pictures**, in the same job: 22 | A shared change that spoils a surface nobody opened | A window that was poor from the start | Fails until redrawn and explained | About 15 s of the maintainer's time for each changed request |
| **5. Component stories** (today) | One component's look, keys and contrast | How parts stand together | Reports in practice, see below | A quarter less than today |
| **6. Speed:** counts in CI, times on the benchmark Mac | Needless work; slower switches | Windows, Linux, real harnesses | Counts fail; times file a ticket | None added to a pull request |
| **7. Agents try six tasks**, weekly | Dead ends, unclear words, longer ways round | Most fine flaws, calm, annoyance | Reports only | One session a week, 5 min to read |
| **8. The maintainer's look** | Whether it is calm and feels right | What they are used to | Decides a stable release | 40 min |
| **9. Three to five other people**, twice a year | Whether it is clear to someone else | Long use | Reports | Half a day |

## Two gaps that come before any new check

**`stories` does not stop a merge.** It is not among the ten checks the merge queue waits for. From 22 to 28 December, 30 of its queue runs were red against 294 green, and 16 of those red commits are on `main`. Of the six I opened, three were hangs or browser errors and three failed on what the story asserts. Two of those say a menu lies under a tooltip, which looks like the real bug [#10826](https://github.com/purlis/purlis/issues/10826).

**Nobody is told when speed drops.** The benchmark Mac records one budget row, L2. Its points count as evidence only, because its screen is not the pinned one. I found no code that reads the series and files a ticket.

**Decided:**

- The new checks run in a job named `window` that the required check `web (types, lint, format, test)` reads. They can stop a merge from their first day, with no change to the repository's rules.
- `stories` becomes required once its queue runs are red under 2% of the time for two weeks. At today's 9% it would throw out good merges. Only the maintainer can set that. Until then, `ci-health` files a ticket for each commit that merged with a red `stories`.
- A story that fails on what it asserts is a bug until shown otherwise.

## 1. What tonight's bugs ask for

| Bug | Why nothing saw it | Cheapest check that would have |
| --- | --- | --- |
| Go button 0 px wide (#10926) | No story had a title line that full | **Walk:** every Tab stop shows a box of at least 24 x 24 px after its parents have cut it |
| Labels in single letters (#10937) | The dialog's story does not open it from Settings | **Walk:** open it from there; no word is broken across lines |
| Waiting line squashed to 8 px (#10933) | No story had a pane that short | **Walk:** the same visible-box rule, in a scene with a 140 px pane |
| Blank window (#10932) | No test pressed Tile all with uneven panes | **Walk:** press every control once; no uncaught error, and the work area is never empty |
| Silent refusals (#10931) | `typedError` turns a refusal into an ordinary answer | **Press table and lint** (section 5) |
| Seventeen marks for one ask (#10896) | Each mark is right on its own | **Held count:** the same scene with and without one ask; count what differs |

**Four of the six need the assembled window**, in an awkward state, and none needs a picture.

**A check must be seen to fail.** `window:count` counted 14 clipped controls as visible. So the walk must find six planted flaws on every run: a 0 px button, a clipped one, a covered one, a broken word, a jump and a throw.

An error boundary (#10944) limits the harm. The walk counts a pane that says it failed as a failure.

## 2. The scenes and their pictures

The busy window of #10888, the real `main.tsx` on an invented core, moves into `app/window/`. Playwright's own test runner opens it in the image `stories` pins, with a fixed clock, settled motion and a flat block for each terminal.

**Eight scenes, at 1440 x 900 unless said:**

1. Busy: three uneven panes, 34 chats in view, a filter that hides a waiting one, 30 asks.
2. Calm.
3. One ask.
4. Small: 1024 x 700, one pane 140 px high.
5. Settings, its fullest page.
6. A dialog opened from Settings.
7. First run.
8. Things wrong: a failed chat, an ended sign-in, a failed save.

**Pictures:** all eight in Purlis dark, busy and Settings in light too, and busy in high-contrast dark. That is 11, in Chromium and WebKit: **22 pictures**. A new scene replaces an old one, unless a bug that reached `main` needed it.

**How a change is seen.** The job makes one sheet: before, after, and the counts that moved ("busy: controls 79 to 83"). It is linked from the pull request, where the maintainer already presses Merge.

**What stops blind acceptance:**

- Pictures are drawn only by CI, as today.
- A changed scene fails until the pull request names that scene and says why it changed. Redrawing alone does not pass.
- A change to four or more scenes must name the ticket whose approved prototype it follows.
- Before each stable release the maintainer compares with the **last stable**, not with yesterday. That shows slow creep.

**Limit:** if more than 20 pull requests a week change a scene, there are too many scenes. Last week 44 of 204 merges changed a story picture.

### What goes from the 37,080 story pictures

| Step | Pictures left |
| --- | --- |
| Today: 1,545 stories, 12 cells, 2 browsers | 37,080 |
| Classic's four cells go (#10898) | 24,720 |
| High contrast and compact keep their run, axe and keys, but take no picture | **6,180** |
| The small base-values cell of #10898 | at most 570 more |

**Evidence:** in last week's merges, 26 changed existing pictures, of 459 stories. Dark and light alone would have shown a change in **all 26**. Only 4 stories changed in high contrast or compact alone. Faults fixed before a merge leave no trace here.

**Lost:** faults in those cells that axe, the keys and the one high-contrast scene miss.

## 3. The gates

**Fail from the first day.** Today's failures go on a named list that may only shrink, as the design system's guards already do.

| Gate | Number |
| --- | --- |
| Uncaught error, empty work area or failed pane after any press | 0 |
| Tab stop with less than 24 x 24 px in view, or covered at its centre at rest (links inside text excepted) | 0 |
| Word broken across lines, or a line of text cut in its height | 0 |
| Fixed parts that move when an ask arrives, a chat finishes or a notice comes | 0 px |
| Planted flaws not found | 0 |

**Fail once a surface is rebuilt.** Limits G1 to G8 of [#10899](https://github.com/purlis/purlis/issues/10899) switch on for each surface in the pull request that rebuilds it. Until then they report.

**Held counts: "no worse than this".** Visible controls, marks, coloured marks, the marks one ask adds, tooltips that cover a control, and the length of each ⋯ menu.

- **Stored** in `app/window/held.json`, one line for each scene, surface and count.
- **Fails only when worse,** with no tolerance, since the data is fixed.
- **Moved down** in the pull request that earns it. The nightly run lists lines with slack.
- **Starts** at today's number, as a report. It becomes a gate when its surface is rebuilt. The aims are #10899's: 85 controls, 35 marks, and 4 for one ask.

**Lifting a gate honestly.** The line takes the new number, one sentence of reason, an issue and a review date. The release sheet lists it. A passed date files a ticket, and never fails somebody else's pull request. #10899's "never hidden" list beats a count.

**Flakes** follow ADR 0127: one retry, a ticket, and quarantine after three in seven days. Pictures may be quarantined; the error, visible-box and planted-flaw gates may not.

**Reports only:** a second walk in which the core refuses everything, listing presses that say nothing. It becomes a gate when the list is empty.

## 4. Speed

**Counted in CI, and fails** (`*.cost.test.tsx` in `web`, or the walk where layout is needed):

| Count | Limit |
| --- | --- |
| Terminals restarted on return to a kept tab | 0 |
| Chat rows drawn again on a switch | 2: the old and the new |
| Chat rows in the page, with 231 chats | 60, once the list draws in part; 231 until then |
| Layouts on a switch, one pane and three | At most 94 and 159, and only falling |
| Animated properties other than `transform`, `opacity` and colour | None new; today's are listed |

The layout numbers come from one Chromium session, so CI records them again first.

**Timed on the benchmark Mac, after merge.** Add to L2: L12 (a switch under load), a switch with 231 rows beside one with 34, a workspace, a project, a side panel, and press to first change. The last four are goals, by #10903.

**Who is told:** `ci-health` reads the series daily. A row more than 20% slower on three points in a row files one ticket that names the range of commits, and a regressed L2 or L12 is a line on the release sheet. This needs the Mac's screen in its pinned mode, which only the maintainer can set.

The ratio of 231 rows to 34 is worth more than either time, since it hardly depends on the machine. Its aim is 1.2; it was 1.9 on a loaded Mac.

## 5. What types, lint and one table hold

| Rule | Held by |
| --- | --- |
| Colour only for "needs you" and "went wrong" (G5) | **Type:** a mark takes a meaning, never a colour |
| What a row and a header may hold (G1 to G3) | **Type:** named props, and a tuple of at most two actions |
| A bare number counts what waits (G4) | **Type:** `Count` takes `waiting`; any other number needs its word |
| What shows on hover has a menu row and a palette row, and covers no state (G7) | **Type:** it takes a command's id. **Walk:** nothing covered |
| Help is one sentence of at most 25 words (G8) | **Guard test** over the settings catalogue |
| An act returns its promise | **Type** on act props; **lint** against `void call()` in every `on…` prop |
| Three motion lengths; no `linear()` or `backdrop-filter`; pressed 1.25 : 1 from hover | **Guard tests** over the CSS and each theme |

**The one table** lists every shared part that takes a press. Each part gets 500 ms of work, two presses, a rejection, and an answer of `{status: "error"}`. It must run once, show its mark, say the refusal and keep the focus. A new family missing from the table fails.

The 329 silent handlers are a list that only shrinks, slow ones first.

## 6. The experience itself

### Agents, weekly

**What their opinion of a look is worth: nothing as a verdict.** In the studies #10911 read, models agreed with people on which screen is better about 60% of the time, near chance on ease of use. The best one saw 41% of small visual changes. They finish tasks where people get stuck. An agent therefore never passes or fails a change, and is never asked "is it calm?".

- **Six tasks:** answer the chat that has waited longest; say which chats are done; start a chat in another workspace; stop one running chat; find why a chat failed; let one project reach a new host.
- **What they see:** pictures of the window, and a pointer and keyboard. No code and no page structure.
- **Prompt:** "You have never used this app. Do this: … Before each press, say what you expect. Say when you are unsure. Stop after 25 presses."
- **Model:** the middle tier walks. The top tier tries to refute each finding in the running window. Neither is Fable.
- **Score:** presses above the shortest way, wrong expectations and tasks given up. Middle of three runs.
- **Kept steady:** same data, prompt and model version. When any of them changes, the last stable is walked again and the series restarts there. Two worse weeks in a row are a finding; one is noise.
- **Checked:** five planted flaws in each run. Fewer than three found, and that week's findings are dropped.
- **Output:** at most five findings on one issue. Stop if under half are accepted over four weeks.

It runs as a purlis chat on the maintainer's machine, so CI needs no key. It does cost model use.

### The maintainer, before each stable release

**And at least once a month:** the last stable release was on 10 November.

| Step | Time |
| --- | --- |
| The sheet: eight scenes beside the last stable, lifted gates, speed tickets | 10 min |
| Three tasks in the release build on their own work: a morning's asks; three chats at once; ten minutes by keyboard alone | 20 min |
| Five questions | 5 min |
| Fix or file | 5 min |

**The questions:**

1. In each scene, what did you see first? Was it what needed you?
2. Against the last stable: calmer, the same or noisier?
3. How many times did you hesitate, and where?
4. Did anything feel slow, or not answer?
5. What one thing would you take away?

**Scored over time** in one table in the repository: scenes where the right thing came first (of 8), calmer or noisier, hesitations, slow moments. "Noisier", or two scenes fewer, opens a ticket that is answered before the release. It is one person's record, not a statistic.

### Other people

Three to five who did not build it do the same three tasks aloud, once after the new look and then twice a year. Only this can show the window is clear to someone else. If time is short, drop the agents first.

## 7. What real use can tell us

**Add nothing to Usage data.** #10702 refuses any event that serves none of its three questions. Speed, clicks and hovers serve none.

What is already allowed gives a hint, by version: whether people return, and which features fall out of use after the new look.

**Crash reports**, with their own consent, already carry window errors. A caught pane error must still be sent (#10944).

## 8. What it costs

From last night:

| | Today | After |
| --- | --- | --- |
| Stories, one queue run | about 240 runner minutes, 24 shards | about 180 |
| Stories, one ready pull request (WebKit) | about 145 | about 105 |
| `window`, both browsers | none | about 16 |
| Longest wait on a ready pull request | 29 to 54 min, in the scenario and forge route jobs | the same |
| macOS runners | | none added |

- **Net:** about 45 runner minutes less for each queue run, and about 25 less for each ready pull request that runs stories. At 204 merges a week, some 9,000 in the queue.
- The saving is worked out, not measured: Classic is a third of what is not setup.
- **The 8 minutes are an estimate.** `window` gets a budget of 10 in `ci/job-budgets.toml`. Past it, WebKit's measuring moves to the nightly run and its pictures stay.
- Every press is walked in Chromium on a change, and in WebKit each night.

**The maintainer's time:** about 10 min a week (changed scenes 5, agents' findings 5), and 40 min for a release or a month.

**What none of this sees:** whether purlis is a pleasure after a month; native title bars and real fonts; Windows and Linux as the app draws there.

## 9. The order

**Before the new look is built:**

1. The error boundary (#10944), and the shared press that reads a refusal (#10903).
2. Classic's cells and the high-contrast and compact pictures go. This pays for the rest.
3. The scenes, the planted flaws and the walk, on today's window, with today's failures listed.
4. The press table, the lint rule and the CSS guard.
5. Held counts, as a report: the "before" that the new look is measured by.
6. Speed tickets from the Mac's series, and the 231 to 34 ratio.
7. The maintainer's first 40 minutes, on today's window.

**With each rebuilt surface:** its G limits, its held counts as gates, its types.

**After the new look is approved:** the 22 pictures. Earlier, they would protect the look we are leaving.

**Last:** the agents' weekly tasks, then the first round with other people.

If only one thing is built, build step 3.

## Strongest objection, and what would reverse this

**"The invented window becomes a second app to look after."** True: each new command needs an answer there. The prototype generates the quietest valid answer from the bindings, so only the hand-written data ages.

**Reversed by** the walk being red without a real fault in more than 2% of runs in its first month: it goes back to reporting.

## Not checked

- How long the walk takes, and whether WebKit gives steady pictures of a whole window.
- Whether the scenes run in the pinned Linux image.
