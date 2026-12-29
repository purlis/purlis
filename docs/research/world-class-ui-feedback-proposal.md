# Proposal: what every press, wait and hover answers with

For [#10903](https://github.com/purlis/purlis/issues/10903), part of [#10887](https://github.com/purlis/purlis/issues/10887). Written 2026-12-29. **A proposal: a second session argues against it before anything is recorded.**

**In short:** a press shows in the next frame and stays shown until its work ends. Waits under 300 ms show nothing more. A tooltip goes as soon as the pointer leaves, unless the pointer is going onto it. The shared parts do all of this, so a screen cannot forget it.

Marks: **S** study, **G** guideline, **D** a library's or platform's default, **J** our judgement, **B** a budget we already have.

| Event | What the person sees | By when | Who does it | How it is checked |
|---|---|---|---|---|
| Press on a button, row, tab or toggle | Its ground changes; size and place do not | Next frame, never over 100 ms (G) | Each family's `data-pressed` style | Story per family; time on the benchmark Mac |
| Release, work still running | It stays drawn pressed | Until the mark, or the end (J) | Button family | Press test |
| Work goes on | Turning mark in the icon's place, same width | 300 ms (J, inside G 150 to 300) | Button family, from the promise | Press test |
| A second press meanwhile | Nothing starts twice; the mark shows now | Next frame (J) | Same | Press test: two presses, one run |
| Mark was shown | It stays, if its control stays | At least 300 ms (G) | Same | Press test |
| Work runs long | "Working for N s." in the card or dialog | 2 s (today's, J) | `WorkingFor` | Its test |
| Work runs very long | Which step or how far, and a way out | 10 s (G) | Owner, from the core's phases | Review |
| View or list is read | Nothing, then still placeholder rows or one quiet line | 300 ms (J) | `Pending`, `ReadingRows` | Fake-clock test |
| It is still being read | The line's mark turns; placeholders stay still | 1 s (G) | Same | Same |
| Act fails | Reason beside the control, what was typed kept, the act offered again | Next frame; stays until retried or dismissed (J) | Dialog, Notice, row, or the form | Press test with a refusal |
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
| Workspace switch | Its name lit; then its front chat | Next frame; 200 ms (J) | Shell | Same |
| Project switch | The rail's row lit; then its front chat | Next frame; 300 ms (J) | Shell | Same |
| Side panel opens | Its head; then its rows | Next frame; 100 ms if already read (J) | Panel family | Same |

## 1. The answer to a press

**Decided: the ground changes on pointer down, in the next frame, with no fade in. Letting go fades over 100 ms.** 100 ms is the ceiling for "immediate" (G). Today `data-pressed` is styled for cards, the Explorer's head and a few other places, but neither `button.css` nor the list's stylesheet has a rule for it. So a hovered button looks the same before and during a press.

- **Button:** one step darker or lighter ground, never a smaller size (#2800).
- **Row and tab:** the pressed ground on pointer down, and the selected look on release, before what it opens is ready. Today a tab fades over 150 ms.
- **Toggle and switch:** the new value shows on release. The thumb slides for 100 ms. A refused setting goes back, with the reason beside it, as today.

**The pressed look holds until the work ends or the mark appears.** Otherwise a click leaves a dead gap before the mark. This hold is what makes 300 ms safe.

## 2. Who makes a control show that it works

#10789, #10877 and #10920 built most of this, and I keep it. Still missing:

| Gap | Decision |
|---|---|
| A dialog's main button loses its promise when Return can press it (`Dialog.tsx`), and work can start twice | The form and the button share one press: Return, ⌘⏎ and the pointer all go through the button's own work state |
| A notice's fix loses it (`Notice.tsx`, `FixWay`) | It returns what `onPress` returned |
| A menu item closes its menu | The row or thing it acts on shows the work; if there is none, a Notice does |
| `() => void save()`; about 60 such lines in the window's `.tsx` files | Return the promise. Lint refuses `void call()` as the whole body of a press handler |
| The core answers first and works later (Try now, Fetch again) | The core reports a phase, and the owner passes it as `pending`. No window rule can guess this |

**What stops new code forgetting, strongest first:**

1. **The shared part.** A screen that returns its promise gets everything.
2. **One press test over a table of every part that takes a press** (button, icon button, status item, card, dialog answers, notice fix, menu item, row). Each is given 500 ms of work, pressed twice, then refused. It must run once, show its mark, keep the focus and end cleanly. A new family missing from the table fails.
3. **Lint** for `void call()` as above. It is syntax only: our ESLint setup has no type information.
4. **A count that may only fall:** the audit's script found 329 handlers that reach the core and neither return a promise nor have a busy flag. The 49 slow ones it lists come first.

**A type alone cannot do it:** TypeScript accepts a function that returns a promise where `() => void` is asked for.

**Long work:** work expected to pass 10 s should not hold a dialog open: once the core accepts it, the dialog closes and the row or Notice carries the progress. Acts that cannot be undone keep their double-press check in the core.

## 3. Nothing, a mark, a placeholder, or how far

The times are in the table. Beyond it:

- **Under 300 ms** the old content stays, if there is any.
- **Placeholder rows** only where the view's shape is known; else one quiet line.
- **From 10 s**, if neither step nor share is known: the elapsed time and a way out.
- **Content read again** stays, with no mark until 1 s. **No shimmer.**
- **The 300 ms minimum holds only the picture.** The button accepts a press as soon as the work ends. A failure shows at once. A dialog that succeeded closes at once.

**Why 300 and not today's 150?** Between them lies work that would flash a mark. 150 ms was chosen while nothing else answered the press. **Order matters: 150 stays until the held pressed look ships.** The complaint is missing feedback, so the two must never land the other way round.

## 4. How a failed act is said

- **Where:** beside the control that was pressed, as `role="alert"`. In a dialog, above its answers, and the dialog stays open. If that place has gone, a Notice.
- **What:** what failed, why, and the act again (`docs/ui-copy.md`). It never leaves by itself.
- **What is kept:** everything typed, the selection, the scroll position and the focus. A form closes only after the core has accepted it (Add source closes first today). **One exception:** a refused secret is emptied and its box takes the focus, as #10920 does.
- **Nothing is dropped:** a rejection nobody catches reaches the window's error handler today. It should become a Notice naming the act. The five lost refusals are #10931.
- **Showing a result early** is only for acts that are local, almost never refused and undoable. Push, merge, allow, delete and send wait for the core.

## 5. Tooltips

### The contradiction

**Both sides are right, because a timer is the wrong tool.** The 300 ms exists only so the pointer can cross a 10 px gap. It makes everyone wait on every exit, and it still fails a person who crosses slowly.

**What WCAG 1.4.13 asks. This wording is from memory:** w3.org was refused to this session, so the arguing session should check it.

- **Dismissible** without moving the pointer or focus, unless it reports an input error or covers nothing.
- **Hoverable:** if hover opened it, "the pointer can be moved over the additional content without the additional content disappearing".
- **Persistent** until the hover or focus is removed, the person dismisses it, or it is no longer valid.
- **Exception:** content the browser draws, such as a native `title`. Not ours.

**So a tooltip that only repeats a name gets no exemption.** Letting the pointer through it and closing at once would break Hoverable, and the map holds AA everywhere. The reason to reach a tooltip is not only to press something: a person using a magnifier may have to move the pointer to see all of it. The criterion gives no time, though. It asks that the way across exists.

### Which tooltips hold something to reach

There are four kinds: a **name** (an icon button's), the **whole words** of a cut name, a **reason or detail** (why a button is off, a path), and a chat's **card**. The last two, and some cut names, take longer than a glance. None was found to hold a link or a button, though I did not read all 106 `<Tooltip>` uses.

**Decided: one behaviour for all four, and a tooltip never holds anything to press or copy.** That belongs in a popover opened by a press.

### The rule

**0 ms, with a bridge.** While a tooltip is up, an invisible strip fills the gap between it and its target, on the facing side only. Leave over the bridge and the tooltip stays, with no time limit. Leave any other way and it goes in the next frame.

- **Bridge or triangle?** The bridge, for our 10 px gap. A triangle helps a pointer that travels far, as to a submenu. Here it would cover neighbouring targets, which is the complaint.
- **What others do.** Base UI's default is 0 ms (D, from the research). From memory, Base UI and Radix keep a hoverable tooltip open by geometry, not by a timer, and both offer a switch to turn that off. This needs checking.
- **React Aria needs care.** In the installed code a close delay of 0 closes on leaving the target, before the tooltip hears the pointer arrive. A delay of one frame should be enough, because leaving and arriving come from the same pointer move. That is reasoning, not a test: the prototype must prove it in WebKit.

### Tooltips that cover the next control

54 of 129 do. Speed does not fix this: the pointer may land on the tooltip itself.

- **A tooltip stands across its run, never along it:** below for a row of controls, at the side for a column. `TIPS_BELOW` already does this for the tab strip and pane heads. The shared title bar, button row and toolbar should set it themselves.
- **A press on a tooltip takes it down.**
- **One tooltip at a time**, the innermost target's. Today a mark's and its row's can both show.
- Some cover remains, such as a tab's tooltip over the pane below.

### Running down a list

Opening at once is right for a strip of icons. In a list it flashes a tooltip per row. **So a row, a cell and a chat's card wait for a 150 ms rest while warm.** At about 28 px a row, a pointer moving faster than about 190 px a second opens none. The first one still takes 500 ms.

### When there is no tooltip

- The words are already visible and whole.
- A button has a visible label, unless the tooltip says why it is off or gives its key.
- A mark beside words that already say it.
- A name that is not cut, measured when the pointer rests.

An icon button keeps its name. **Check:** a whole-window test fails if a tooltip's words equal its target's visible, uncut words.

### Timings for the prototype

| | After leaving | Crossing to the tooltip | Warm row |
|---|---|---|---|
| **A. Recommended** | Next frame | Bridge | 150 ms rest |
| B. Middle | 100 ms | Timer only | 150 ms rest |
| C. Today | 300 ms | Timer only | 500 ms |

B shows whether 0 feels abrupt. A pointer slower than 100 px a second would miss the tooltip, so B is weak on Hoverable.

## 6. What moves

**Three lengths: 100 for a change in place, 150 for something arriving over the work, 200 for a part of the window arriving.** NN/g and Carbon allow up to 300 for arrivals (G, D); a tool used all day belongs at the low end (J). The names stay, since themes use them: `quick` 100; `enter` and `swap` 150; `reveal`, `open`, `slide` and `leave` 200. `settle`, `spin`, `breathe` and the one curve stay.

**Never moves:** terminal text, the size of a region, a tab's place, rows folding, counts, hover on rows, and anything that closes. No list reorders under the pointer. Only `transform`, `opacity` and colour animate. The reply strip's height is an exception the maintainer ruled on (#5214), so I leave it.

**A workspace switch** keeps its slide, at 200 ms, but starts fully opaque so that its words can be read in the first frame.

**Reduced motion:** all durations stay 0, as now. One change: the mark of running work breathes in opacity (`breathe`, 1,600 ms) instead of standing still, because a still spinner looks the same as a stuck one. Short fades do not return: a second path for almost no gain. Whether a long-running breathing mark needs a way to stop it (WCAG 2.2.2) is not checked.

## 7. Speed is part of the answer

Times are press to paint **on the benchmark Mac**, first idle and then with 43 chats streaming (L12's load). Windows and Linux are reported, not judged.

| Act | Owed | Known today | Shown meanwhile |
|---|---|---|---|
| Chat or one-pane tab | 100 ms | 39 to 51 ms, idle | The old chat, then the new one, never blank |
| Tab of three panes | 100 ms | 265 to 312 ms, before #10922 | Every pane's head and place at once |
| Workspace | 200 ms | Not measured there | Its name lit, the old work until the new can be drawn |
| Project | 300 ms | Not measured there | The rail's row lit, then the frame |
| Side panel | 100 ms if read | Not measured there | Its head |

Past its time, an act shows the new place's frame, and past 300 ms still placeholders. Replace the 200 and 300 when the Mac has numbers.

**More chats must not make a switch slower.** On a loaded Mac, 231 rows took 1.9 times as long as 34 for the same few elements.

**Handed to #10914:**

- **Fail a change, by count:** terminals started when returning to a tab (0 within what is kept); rows drawn again on a chat switch (the old and the new); rows in the document at 200 chats; layouts per switch, which may only fall (94 to one pane and 159 to three in the busy window).
- **Fail a change, by rule:** the press test; `void call()` in a press handler; animated properties; durations off the tokens; a tooltip that repeats visible words, or covers the next target of its own strip.
- **Report only:** all milliseconds, on the benchmark Mac after merge; controls covered by tooltips, from 54 down; the count of silent handlers.

## Written rules this reverses

| Rule | Now | Reason |
|---|---|---|
| Mark after 150 ms (`docs/ui-primitives.md`) | 300 ms, after the held pressed look | Fewer flashes; the press is already answered |
| Tooltip closes after 300 ms (`Tooltip.tsx`) | Next frame, with a bridge | The maintainer's finding; better for slow pointers |
| Tooltips stand at the target's end (R166) | Across the run | They cover the next control |
| Next tooltip, or chat card (#1687), at once | 150 ms rest in lists | Flicker |
| Shell motions of 150 to 260 ms (R150) | 100, 150, 200 | Three steps that can be told apart |
| A selected tab cross-fades | Lit at once | A fade delays the answer |
| `Pending` shows and turns at once | 300 ms, turns at 1 s | Flashes |
| Under reduced motion a spinner stands still | It breathes | It looks stuck |

## Strongest objections I see

1. **"300 ms makes a complaint about missing feedback worse."** True if the pressed look is too quiet. Then return to 150.
2. **"The bridge catches a pointer that is only passing."** Leaving over the facing edge keeps the tooltip while the pointer is on it. If that is common, shrink the bridge to the middle of the edge.
3. **"The hold can lie":** a promise that never settles leaves a button pressed. The mark and elapsed time show it, but nothing ends it.

**What would reverse this:** the maintainer prefers B; people press twice before 300 ms; or the bridge fails in WebKit.

## Gaps

- **Refused here:** w3.org and the documentation of Base UI, Radix, Floating UI and React Aria. The WCAG wording and the libraries' geometry are from memory.
- Nothing was run or seen. "Today" comes from the code, the audit and the research.
- No study found for the 300 ms minimum, the 150 ms warm rest, or the workspace and project times.
