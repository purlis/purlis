# What every press, wait and hover answers with

For [#10903](https://github.com/purlis/purlis/issues/10903), part of [#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29. A second session argued against it. This version answers [its comment](https://github.com/purlis/purlis/issues/10903#issuecomment-8173047448).

**In short:** a press shows in the next frame and stays shown until its work ends. A refusal is always said there. A tooltip goes as soon as the pointer leaves, unless the pointer is going onto it. The shared parts do all of this, so a screen cannot forget it.

Marks: **S** study, **G** guideline, **D** a library's or platform's default, **J** our judgement, **B** a budget we already have.

| Event | What the person sees | By when | Who does it | How it is checked |
|---|---|---|---|---|
| Press on a button, row, tab, link or toggle | Its ground changes, at least 1.25 : 1 from hover (J); size and place do not | Next frame, never over 100 ms (G) | Each family, on a pressed token | Contrast test; story per family; time on the benchmark Mac |
| Release, work still running | It stays drawn pressed | Until the mark, or the end (J) | Button family, by an attribute of its own | Press test |
| Work goes on | Turning mark in the icon's place, same width | **150 ms, as today**, until the maintainer has felt 150 and 300 (G: 150 to 300) | Button family, from the promise | Press test |
| A second press meanwhile | Nothing starts twice; the mark shows now | Next frame (J) | Same | Press test: two presses, one run |
| Mark was shown | It stays, if its control stays | At least 300 ms (G) | Same | Press test |
| Work runs long | "Working for N s." in the card or dialog | 2 s (today's, J) | `WorkingFor` | Its test |
| Work runs very long | Which step or how far, and a way out | 10 s (G) | Owner, from the core's phases | Review |
| View or list is read | Nothing, then still placeholder rows or one quiet line | 300 ms (J) | `Pending`, `ReadingRows` | Fake-clock test |
| It is still being read | The line's mark turns; placeholders stay still | 1 s (G) | Same | Same |
| Act fails | Reason beside the control, what was typed kept, the act offered again | Next frame; stays until retried or dismissed (J) | Dialog, Notice, row, or the form | Press test: a rejection, and an answer with `status: "error"` |
| An act can be undone | What was done, and Undo, where the person acted; if that place is gone, one line over the work | Next frame, for 8 s (today's, J), announced | The surface acted on; #10912 owns the line | Story, with Notices closed |
| Act started by a key | The same answers, on the thing it acts on | Same | The command's owner | Press test |
| A drop is refused | The place says why before letting go; then the thing is back where it was | Next frame | Drag layer | Story |
| Typing; scrolling | The letter; the list moves, with no easing | 50 ms (B: L1); next frame | Pane; list | Benchmark Mac; #10940 |
| A terminal says nothing | Nothing over its text; the pane's head shows the chat's state | As the state changes | Pane head | Its tests |
| Pointer rests on a target | Tooltip | 500 ms (D) | Tooltip family | Its tests |
| Keyboard reaches a target | Tooltip | At once (D) | Same | Its tests |
| Pointer leaves, not towards the tooltip | It is gone | Next frame (D: 0 ms) | Same | Its tests, both engines |
| Pointer goes onto the tooltip | It stays, however slowly the pointer moves | No timer (J) | A bridge over the 10 px gap | Its tests, both engines |
| Next target in a strip | Its tooltip | At once, for 500 ms after the last (D) | Same | Its tests |
| Next row in a list | Its tooltip or card | After a 150 ms rest (J) | Same | Run down nine rows: none opens |
| Press, scroll, Escape, or a menu opens | Every tooltip goes | Next frame | Same | Its tests (#10927, #10929) |
| A state changes in place | Colour or a small turn | 100 ms (G) | `quick` | CSS check |
| Popover, menu or dialog arrives; leaves | Short fade; gone | 150 ms (D); at once | `enter` | CSS check |
| Panel, bottom half or rail arrives | Fade and short slide, never its size | 200 ms (G) | `open`, `reveal`, `slide` | CSS check |
| Chat or tab switch | The row or tab lit; then the chat | Next frame; 100 ms (B: L2, L12) | The strip; the pane | Benchmark Mac; counts in CI |
| Workspace switch | Its name lit; then its front chat | Next frame; goal 200 ms (J) | Shell | Same |
| Project switch | The rail's row lit; then its front chat | Next frame; goal 300 ms (J) | Shell | Same |
| Side panel opens | Its head and rows together | Goal 100 ms if already read (J) | Panel family | Same |

## 1. The answer to a press

**Decided: the ground changes on pointer down, in the next frame, with no fade in. Letting go fades over 100 ms.** 100 ms is the ceiling for "immediate" (G). Today neither `button.css` nor the list's stylesheet has a pressed rule, and no theme has a pressed token.

- **Button:** a pressed token at least **1.25 : 1** from hover, with 4.5 : 1 under its words. Hover is only 1.08 : 1 from rest, too faint to answer anything. Never a smaller size (#2800). #10900 picks the colours; a custom theme without the token gets one derived from its hover.
- **Link:** the same ground behind its words, with no added padding.
- **Row and tab:** pressed on pointer down, selected on release, before what it opens is ready.
- **Toggle and switch:** the new value shows on release. The thumb slides for 100 ms. Its settings row shows the mark, and a refused setting goes back with the reason beside it, as today.

**The pressed look holds until the work ends or the mark appears.** Otherwise a click leaves a dead gap before the mark. It needs an attribute of its own: `data-held` also marks the buttons beside it. Return in a form sets it too. Moving off before release starts nothing and holds nothing. A button that opened a menu shows `data-open` instead.

## 2. Who makes a control show that it works

#10789, #10877 and #10920 built most of this, and I keep it. Still missing:

| Gap | Decision |
|---|---|
| A dialog's main button loses its promise when Return can press it (`Dialog.tsx`), and work can start twice | The form and the button share one press: Return, ⌘⏎ and the pointer all go through the button's own work state |
| A notice's fix loses it (`Notice.tsx`, `FixWay`) | It returns what `onPress` returned |
| A menu item closes its menu | The row or thing it acts on shows the work; if there is none, a Notice does |
| **A refusal looks like success.** The bindings' `typedError` turns it into an answer, `{status: "error"}`, so nothing rejects | **First to fix.** The shared press reads the answer and shows the reason. An owner that shows it itself returns a promise of nothing |
| `() => void save()`; 148 `on…` props in the window's `.tsx` files, not all of them slow | Return the promise |
| The core answers first and works later (Try now, Fetch again) | The core reports a phase, and the owner passes it as `pending`. No window rule can guess this |

**What stops new code forgetting, strongest first:**

1. **The shared part.** A screen that returns its promise gets everything.
2. **One press test over a table of every part that takes a press** (button, icon button, status item, card, dialog answers, notice fix, menu item, row). Each is given 500 ms of work, pressed twice, then refused in both ways. It must run once, say the refusal, show its mark, keep the focus and end cleanly. A new family missing from the table fails.
3. **A type and a lint rule.** A prop that hands an act down is typed to return its promise, so `() => void call()` does not compile. Lint refuses `void call()` in every `on…` prop, whatever its name.
4. **A count that may only fall:** the audit's script found 329 handlers that reach the core and neither return a promise nor have a busy flag. Its 49 slow ones come first.

**Long work:** work expected to pass 10 s should not hold a dialog open: once the core accepts it, the dialog closes and the row or Notice carries the progress. At 10 s any dialog can be closed while its work goes on. The button itself stays off, since freeing it could run the act twice. Acts that cannot be undone keep their check in the core.

## 3. Nothing, a mark, a placeholder, or how far

Beyond the table:

- **Placeholder rows** only where the view's shape is known; else one quiet line.
- **Content read again** stays, with no mark until 1 s. **No shimmer.**
- **The 300 ms minimum is for marks only.** Content replaces a placeholder as soon as it is there. The button accepts a press as soon as the work ends. A failure shows at once.

**150 or 300 for a button's mark?** 150 stays. The complaint is missing feedback, and 150 was chosen while nothing else answered the press. I recommend 300, to flash less, only if the maintainer finds the held pressed look strong enough in the prototype.

## 4. How a failed act is said

- **Where:** beside the control that was pressed, as `role="alert"`. In a dialog, above its answers, and the dialog stays open. If that place has gone, a Notice.
- **What:** what failed, why, and the act again (`docs/ui-copy.md`). It never leaves by itself.
- **What is kept:** everything typed, the selection, the scroll position and the focus. A form closes only after the core has accepted it (Add source closes first today). **One exception:** a refused secret is emptied and its box takes the focus, as #10920 does.
- **Nothing is dropped:** a refusal or rejection nobody shows becomes a Notice naming the act. The five lost ones are #10931.
- **Undo** stands with its result where the person acted, for 8 s, waiting while the pointer or the focus is on it. Today Tile all's Undo is drawn only in Notices, which may be closed. If the place is gone, one line lies over the work, takes no focus, and may cover a terminal for those seconds.
- **A result that lands elsewhere** is said where the person acted, with the way to it.
- **Showing a result early** is only for acts that are local, almost never refused and undoable. Push, merge, allow, delete and send wait for the core.

## 5. Tooltips

### The contradiction

**A timer is the wrong tool.** The 300 ms exists only so the pointer can cross a 10 px gap. Everyone waits on every exit, and a person who crosses slowly still loses the tooltip.

**What WCAG 1.4.13 asks**, as the arguing session read it at w3.org: "the pointer can be moved over the additional content without the additional content disappearing". It gives no time. It covers "custom tooltips", and nothing exempts one that repeats a name.

**So a tooltip that only repeats a name gets no exemption.** Letting the pointer through it and closing at once would break Hoverable, and the map holds AA everywhere. The reason to reach a tooltip is not only to press something: a person using a magnifier may have to move the pointer to see all of it.

### Which tooltips hold something to reach

There are four kinds: a **name** (an icon button's), the **whole words** of a cut name, a **reason or detail** (why a button is off, a path), and a chat's **card**. The last two take longer than a glance. I found none that holds a link or a button, but did not read all 106 `<Tooltip>` uses.

**Decided: one behaviour for all four, and a tooltip never holds anything to press or copy.** That belongs in a popover opened by a press.

### The rule

**0 ms, with a bridge.** While a tooltip is up, an invisible strip fills the gap between it and its target, on the facing side only and **no wider than the target**. Leave over the bridge and the tooltip stays, with no time limit. Leave any other way and it goes in the next frame.

- **Bridge or triangle?** The bridge: over 10 px, a triangle would only cover more neighbours.
- **What others do.** Base UI closes at 0 ms and stays hoverable; Floating UI does it by geometry (D).
- **Tried once in Chromium by the arguing session:** 50 ms after a passing pointer, the tooltip was still up in 16 of 21 tries at 300 ms, 9 of 21 at 100 ms, and 2 to 4 of about 23 with a bridge. Every bridge held at 50 to 4,000 px a second; 300 ms lost a slow crossing.
- **WebKit is not tried.** If the tooltip closes there before it hears the pointer, add a delay of one frame.

### Tooltips that cover the next control

54 of 129 do, and along a row the bridge touches the next control too (8 of 9 in the title bar). **So the bridge and this placement ship together.**

- **A tooltip stands across its run, never along it:** below for a row of controls, at the side for a column. `TIPS_BELOW` already does this for the tab strip and pane heads. The shared title bar, button row and toolbar should set it themselves.
- **A press on a tooltip takes it down.**
- **One tooltip at a time**, the innermost target's. Today a mark's and its row's can both show.
- Some cover remains, as of a tab's over the pane below.

### Running down a list

Opening at once is right for a strip of icons. In a list it flashes a tooltip per row. **So a row, a cell and a chat's card wait for a 150 ms rest while warm.** At about 28 px a row, a pointer moving faster than about 190 px a second opens none. The first one still takes 500 ms. #1687 opens the next card at once for a person reading card after card; they now wait 150 ms. One card at a time stays.

### When there is no tooltip

None where the words are already visible and whole, where a mark stands beside words that say it, or on a button with a label, unless the tooltip says why it is off or gives its key. Whether a name is cut is measured as the pointer rests. An icon button keeps its name. **Check:** a whole-window test fails if a tooltip's words equal its target's visible, uncut words.

### Timings for the prototype

| | After leaving | Crossing to the tooltip | Warm row |
|---|---|---|---|
| **A. Recommended** | Next frame | Bridge | 150 ms rest |
| B. Middle | 100 ms | Timer only | 150 ms rest |
| C. Today | 300 ms | Timer only | 500 ms |

B shows whether 0 feels abrupt. It is weak on Hoverable: a pointer slower than 100 px a second misses the tooltip.

## 6. What moves

**Three lengths: 100 for a change in place, 150 for something arriving over the work, 200 for a part of the window arriving.** NN/g and Carbon allow up to 300 (G, D); a tool used all day belongs at the low end (J). The names stay, since themes use them: `quick` 100; `enter` and `swap` 150; `reveal`, `open`, `slide` and `leave` 200. `settle`, `spin`, `breathe` and the one curve stay.

**Never moves:** terminal text, the size of a region, a tab's place, rows folding, counts, hover on rows, and anything that closes. Only `transform`, `opacity` and colour animate. The reply strip's height stays, by the maintainer's ruling (#5214).

**A workspace switch** keeps its slide, at 200 ms, but starts fully opaque so that its words can be read in the first frame.

**Reduced motion:** all durations stay 0, as now. One change: the mark of running work breathes in opacity (`breathe`, 1,600 ms) instead of standing still. WCAG 2.2.2 lets essential motion run past 5 s; that this covers a mark lasting minutes is our reading.

## 7. Speed is part of the answer

Times are press to paint **on the benchmark Mac**, first idle and then with 43 chats streaming (L12's load). Windows and Linux are reported, not judged.

| Act | Owed | Known today | Shown meanwhile |
|---|---|---|---|
| Chat or one-pane tab | 100 ms | 39 to 51 ms, idle | The old chat, then the new one, never blank |
| Tab of three panes | 100 ms | 265 to 312 ms, before #10922 | The old tab |
| Workspace | 200 ms | Not measured there | Its name lit, the old work |
| Project | 300 ms | Not measured there | The rail's row lit, the old project |
| Side panel | 100 ms if read | Not measured there | Nothing, up to 300 ms |

**One change, not two:** the old view stays until the new one can be drawn. At 300 ms, if it cannot, the new frame comes with still placeholders. **Workspace, project and panel times are goals, not gates,** until the Mac has numbers.

**More chats must not make a switch slower.** On a loaded Mac, 231 rows took 1.9 times as long as 34 for the same few elements.

**Handed to #10914:**

- **Fail a change, by count:** terminals started when returning to a tab (0 within what is kept); rows drawn again on a chat switch (the old and the new); rows in the document at 200 chats; layouts per switch, which may only fall (94 to one pane and 159 to three in the busy window).
- **Fail a change, by rule:** the press test; `void call()` in an `on…` prop; the pressed step's contrast; animated properties; durations off the tokens; a tooltip that repeats visible words, or covers the next target of its own strip.
- **Report only:** all milliseconds, on the benchmark Mac after merge; controls covered by tooltips, from 54 down; the count of silent handlers.

## Written rules this reverses

| Rule | Now | Reason |
|---|---|---|
| Tooltip closes after 300 ms (`Tooltip.tsx`) | Next frame, with a bridge | The maintainer's finding; better for slow pointers |
| Tooltips stand at the target's end (R166) | Across the run | They cover the next control |
| Next tooltip, or chat card (#1687), at once | 150 ms rest in lists | Flicker |
| Shell motions of 150 to 260 ms (R150); a switch's thumb at 150 (R63) | 100, 150, 200 | Three steps that can be told apart |
| No Notice is drawn over what a chat wrote (#1647) | The Undo line may, for 8 s | An Undo nobody sees is none |
| A selected tab cross-fades | Lit at once | A fade delays the answer |
| `Pending` shows and turns at once | 300 ms, turns at 1 s | Flashes |
| Under reduced motion a spinner stands still | It breathes | It looks stuck |

## Strongest objection, and what would reverse this

**"Most of this leans on a pressed look nobody has seen drawn."** True. So 150 ms stays, and #10907 comes first.

**Reversed by:** the maintainer preferring B; the bridge failing in WebKit; or 1.25 : 1 still being missed, when the step grows.

## Gaps

- w3.org and the libraries' pages were refused to this session: what is said of them comes from the research and the arguing session.
- This session ran nothing. No pressed look was drawn, no switch was timed, and WebKit would not start for the arguing session.
- No study found for the 1.25 : 1 step, the 300 ms minimum, the 150 ms warm rest, or the workspace and project times.
